//! Cloudflare Workers AI as an optional second opinion on top of the keyword rules.
//!
//! * Decision models (`@cf/cloudflare/clef*`) answer typed questions with per-option probabilities.
//! * Chat models (everything else) are prompted for a small JSON answer.
//!
//! The rules always run first; the AI is consulted according to `Mode`, within a daily Neuron budget and a
//! per-minute call cap, and its answer is merged by `classifier::merge`. Credentials live in memory only
//! (environment / `.env` at startup, or `POST /api/ai/config`) and are never serialized or logged.

use crate::classifier::{self, MergeKind, RulesOutcome};
use crate::model::{ClassifiedEmail, IncomingEmail};
use chrono::{DateTime, Duration as ChronoDuration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, RwLock},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

pub const DEFAULT_MODEL: &str = "@cf/cloudflare/clef-flash";
const DEFAULT_BASE_URL: &str = "https://api.cloudflare.com/client/v4";
const MAX_CALLS_PER_MINUTE: usize = 20;
const MAX_CONCURRENT_CALLS: usize = 3;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const STATE_LIMIT_CHARS: usize = 1500;
/// The model that writes the AI report. A large chat model writes much better prose than the small decision models.
pub const DEFAULT_REPORT_MODEL: &str = "@cf/meta/llama-3.3-70b-instruct-fp8-fast";
/// A report is one long answer from a large model, so it gets more time than a classification call.
const REPORT_TIMEOUT: Duration = Duration::from_secs(60);
const REPORT_MAX_TOKENS: u32 = 900;
/// Conservative Neuron rates (per million tokens) for models that are not in the catalog.
const UNKNOWN_RATES: (f64, f64) = (30_000.0, 200_000.0);

const LANES: [&str; 4] = ["complaints", "payments", "receipts", "other"];
const SENTIMENTS: [&str; 3] = ["negative", "neutral", "positive"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Off,
    Fallback,
    Always,
}

impl Mode {
    fn parse(value: &str) -> Option<Self> {
        match value.trim().to_lowercase().as_str() {
            "off" => Some(Mode::Off),
            "fallback" => Some(Mode::Fallback),
            "always" => Some(Mode::Always),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Decision,
    Chat,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub neurons_per_m_input: f64,
    pub neurons_per_m_output: f64,
    pub note: &'static str,
}

/// Free-tier friendly models. Neuron rates are from Cloudflare's published pricing page.
pub static CATALOG: &[ModelInfo] = &[
    ModelInfo {
        id: "@cf/cloudflare/clef-flash",
        label: "Clef Flash",
        kind: Kind::Decision,
        neurons_per_m_input: 3455.0,
        neurons_per_m_output: 0.0,
        note: "Cheapest · fits the free tier",
    },
    ModelInfo {
        id: "@cf/cloudflare/clef",
        label: "Clef",
        kind: Kind::Decision,
        neurons_per_m_input: 21818.0,
        neurons_per_m_output: 0.0,
        note: "27B · most accurate",
    },
    ModelInfo {
        id: "@cf/cloudflare/clef-omni",
        label: "Clef Omni",
        kind: Kind::Decision,
        neurons_per_m_input: 13636.0,
        neurons_per_m_output: 0.0,
        note: "30B mixture of experts · text, images and audio",
    },
    ModelInfo {
        id: "@cf/meta/llama-3.1-8b-instruct-fp8-fast",
        label: "Llama 3.1 8B (fast)",
        kind: Kind::Chat,
        neurons_per_m_input: 4119.0,
        neurons_per_m_output: 34868.0,
        note: "General chat model · JSON through the prompt",
    },
    ModelInfo {
        id: "@cf/meta/llama-3.2-3b-instruct",
        label: "Llama 3.2 3B",
        kind: Kind::Chat,
        neurons_per_m_input: 4625.0,
        neurons_per_m_output: 30475.0,
        note: "Small and cheap chat model",
    },
    ModelInfo {
        id: "@cf/meta/llama-3.3-70b-instruct-fp8-fast",
        label: "Llama 3.3 70B (fast)",
        kind: Kind::Chat,
        neurons_per_m_input: 26668.0,
        neurons_per_m_output: 204805.0,
        note: "Best writing · too costly for classifying every email",
    },
    ModelInfo {
        id: "@cf/meta/llama-4-scout-17b-16e-instruct",
        label: "Llama 4 Scout 17B",
        kind: Kind::Chat,
        neurons_per_m_input: 24545.0,
        neurons_per_m_output: 77273.0,
        note: "Good writing · cheaper than the 70B",
    },
];

fn model_info(id: &str) -> Option<&'static ModelInfo> {
    CATALOG.iter().find(|m| m.id == id)
}

fn kind_of(model: &str) -> Kind {
    if model.contains("clef") { Kind::Decision } else { Kind::Chat }
}

fn rates(model: &str) -> (f64, f64) {
    model_info(model).map_or(UNKNOWN_RATES, |m| (m.neurons_per_m_input, m.neurons_per_m_output))
}

fn neurons(model: &str, input_tokens: u64, output_tokens: u64) -> f64 {
    let (input_rate, output_rate) = rates(model);
    input_tokens as f64 * input_rate / 1e6 + output_tokens as f64 * output_rate / 1e6
}

/// "clef" -> "@cf/cloudflare/clef"; catalog ids and any other `@cf/...` id pass through.
fn normalize_model(value: &str) -> Option<String> {
    let value = value.trim();
    let id = match value {
        "clef" | "clef-flash" | "clef-omni" => format!("@cf/cloudflare/{value}"),
        _ => value.to_string(),
    };
    let known = model_info(&id).is_some();
    let plausible = id.starts_with("@cf/")
        && !id.contains("..")
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '/' | '.' | '_' | '-'));
    (known || plausible).then_some(id)
}

/// The decision API wants the short name ("clef-flash") in the body.
fn short_name(model: &str) -> &str {
    model.rsplit('/').next().unwrap_or(model)
}

fn mask_account(id: &str) -> String {
    let chars: Vec<char> = id.chars().collect();
    match chars.len() {
        0 => String::new(),
        1..=6 => "••••".to_string(),
        n => format!("{}…{}", chars[..4].iter().collect::<String>(), chars[n - 2..].iter().collect::<String>()),
    }
}

#[derive(Clone)]
struct AiConfig {
    account_id: String,
    token: String,
    model: String,
    mode: Mode,
    min_confidence: f64,
    daily_budget: u64,
    base_url: String,
    report_model: String,
}

// Hand-written so the token can never end up in a log line or a panic message.
impl std::fmt::Debug for AiConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiConfig")
            .field("account_id", &mask_account(&self.account_id))
            .field("token", &if self.token.is_empty() { "unset" } else { "<redacted>" })
            .field("model", &self.model)
            .field("mode", &self.mode)
            .field("min_confidence", &self.min_confidence)
            .field("daily_budget", &self.daily_budget)
            .field("report_model", &self.report_model)
            .finish()
    }
}

impl AiConfig {
    fn configured(&self) -> bool {
        !self.account_id.is_empty() && !self.token.is_empty()
    }

    fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Self {
        // CF_* wins; CLOUDFLARE_* are the names wrangler and Cloudflare's own examples use.
        let account_id = get("CF_ACCOUNT_ID").or_else(|| get("CLOUDFLARE_ACCOUNT_ID")).unwrap_or_default();
        let token = get("CF_API_TOKEN").or_else(|| get("CLOUDFLARE_API_TOKEN")).unwrap_or_default();
        Self {
            model: get("CF_MODEL")
                .and_then(|m| normalize_model(&m))
                .unwrap_or_else(|| DEFAULT_MODEL.to_string()),
            // Credentials alone never switch the AI on: the demo inboxes generate mail all day, and the free
            // Neuron allowance is shared with everything else on the account. Turn it on with AI_MODE or in the app.
            mode: get("AI_MODE").and_then(|m| Mode::parse(&m)).unwrap_or(Mode::Off),
            min_confidence: get("AI_MIN_CONFIDENCE")
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| (0.0..=1.0).contains(v))
                .unwrap_or(0.55),
            daily_budget: get("AI_DAILY_NEURON_BUDGET")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(9000),
            report_model: get("CF_REPORT_MODEL")
                .and_then(|m| normalize_model(&m))
                .filter(|m| kind_of(m) == Kind::Chat)
                .unwrap_or_else(|| DEFAULT_REPORT_MODEL.to_string()),
            base_url: get("CF_API_BASE").unwrap_or_else(|| DEFAULT_BASE_URL.to_string()),
            account_id,
            token,
        }
    }
}

/// `KEY=VALUE` lines, `#` comments, optional quotes. Real environment variables win over the file.
fn read_dotenv(path: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(text) = std::fs::read_to_string(path) else {
        return map;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
            .unwrap_or(value);
        map.insert(key.trim().to_string(), value.to_string());
    }
    map
}

#[derive(Default)]
struct Usage {
    calls: u64,
    ok: u64,
    errors: u64,
    skipped_budget: u64,
    skipped_rate_limit: u64,
    accepted: u64,
    confirmed: u64,
    overridden: u64,
    low_confidence: u64,
    input_tokens: u64,
    output_tokens: u64,
    neurons_today: f64,
    day: Option<NaiveDate>,
    last_latency_ms: Option<u64>,
    last_error: Option<String>,
    last_ok_at: Option<DateTime<Utc>>,
}

impl Usage {
    /// Neuron allowances reset at 00:00 UTC.
    fn roll_day(&mut self) {
        let today = Utc::now().date_naive();
        if self.day != Some(today) {
            self.day = Some(today);
            self.neurons_today = 0.0;
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageView {
    calls: u64,
    ok: u64,
    errors: u64,
    skipped_budget: u64,
    skipped_rate_limit: u64,
    accepted: u64,
    confirmed: u64,
    overridden: u64,
    low_confidence: u64,
    input_tokens: u64,
    output_tokens: u64,
    neurons_today: f64,
    daily_budget: u64,
    resets_at: String,
    last_latency_ms: Option<u64>,
    last_error: Option<String>,
    last_ok_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStatus {
    pub configured: bool,
    pub mode: Mode,
    pub model: String,
    report_model: String,
    report_model_label: String,
    model_label: String,
    kind: Kind,
    min_confidence: f64,
    account_id: String,
    token_set: bool,
    catalog: &'static [ModelInfo],
    usage: UsageView,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigUpdate {
    account_id: Option<String>,
    api_token: Option<String>,
    model: Option<String>,
    report_model: Option<String>,
    mode: Option<String>,
    min_confidence: Option<f64>,
    daily_budget: Option<u64>,
    clear_token: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSample {
    subject: String,
    lane: String,
    category: String,
    probability: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResult {
    ok: bool,
    latency_ms: u64,
    model: String,
    error: Option<String>,
    sample: Option<TestSample>,
}

/// What the AI answered, already validated against the allowed lanes, topics and sentiments.
#[derive(Clone, Debug)]
pub struct Verdict {
    pub lane: String,
    pub topic: String,
    pub sentiment: String,
    /// Probability that the customer is escalating or needs immediate action.
    pub urgent: f64,
    /// Probability of the chosen lane/topic (minimum of the two; lane only for `other`).
    pub confidence: f64,
    pub model: String,
    pub latency_ms: u64,
}

pub enum AiOutcome {
    /// The AI was not asked (off, unconfigured, or the rules were confident enough).
    None,
    Verdict(Verdict),
    Skipped(String),
    Failed(String),
}

/// Why the report could not be written.
#[derive(Debug)]
pub enum WriteError {
    NotConfigured,
    /// Budget or per-minute limit: nothing was sent.
    Skipped(String),
    Failed(String),
}

/// A text written by the report model, with what it cost.
#[derive(Debug)]
pub struct Written {
    pub text: String,
    pub model: String,
    pub model_label: String,
    pub latency_ms: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub neurons: f64,
}

#[derive(Debug)]
struct Parsed {
    lane: String,
    topic: String,
    sentiment: String,
    urgent: f64,
    confidence: f64,
    input_tokens: u64,
    output_tokens: u64,
}

pub struct AiService {
    client: reqwest::Client,
    cfg: RwLock<AiConfig>,
    usage: Mutex<Usage>,
    window: Mutex<VecDeque<Instant>>,
    permits: Semaphore,
}

impl AiService {
    pub fn from_env() -> Self {
        let file = read_dotenv(".env");
        let cfg = AiConfig::from_lookup(|key| {
            std::env::var(key)
                .ok()
                .or_else(|| file.get(key).cloned())
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        });
        Self::new(cfg)
    }

    /// No credentials, mode off: never touches the network. For tests that only need an `AiService` to exist.
    #[cfg(test)]
    pub fn offline() -> Self {
        Self::new(AiConfig::from_lookup(|_| None))
    }

    /// Connected to `base_url` with a test token, mode off. For tests of code that sits on top of the service.
    #[cfg(test)]
    pub fn connected_to(base_url: String) -> Self {
        let mut cfg = AiConfig::from_lookup(|_| None);
        cfg.account_id = "acct123".to_string();
        cfg.token = "test-token".to_string();
        cfg.base_url = base_url;
        Self::new(cfg)
    }

    fn new(cfg: AiConfig) -> Self {
        let client = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("HTTP client");
        Self {
            client,
            cfg: RwLock::new(cfg),
            usage: Mutex::new(Usage::default()),
            window: Mutex::new(VecDeque::new()),
            permits: Semaphore::new(MAX_CONCURRENT_CALLS),
        }
    }

    fn config(&self) -> AiConfig {
        self.cfg.read().unwrap().clone()
    }

    pub fn min_confidence(&self) -> f64 {
        self.cfg.read().unwrap().min_confidence
    }

    pub fn summary(&self) -> AiSummary {
        let cfg = self.config();
        AiSummary {
            configured: cfg.configured(),
            mode: cfg.mode,
            model_label: model_info(&cfg.model).map_or_else(|| cfg.model.clone(), |m| m.label.to_string()),
        }
    }

    pub fn status(&self) -> AiStatus {
        let cfg = self.config();
        let mut usage = self.usage.lock().unwrap();
        usage.roll_day();
        let resets_at = (Utc::now().date_naive() + ChronoDuration::days(1))
            .and_hms_opt(0, 0, 0)
            .expect("midnight")
            .and_utc()
            .to_rfc3339();
        let info = model_info(&cfg.model);
        AiStatus {
            configured: cfg.configured(),
            mode: cfg.mode,
            kind: kind_of(&cfg.model),
            model_label: info.map_or_else(|| cfg.model.clone(), |m| m.label.to_string()),
            report_model_label: model_info(&cfg.report_model).map_or_else(|| cfg.report_model.clone(), |m| m.label.to_string()),
            report_model: cfg.report_model.clone(),
            min_confidence: cfg.min_confidence,
            account_id: mask_account(&cfg.account_id),
            token_set: !cfg.token.is_empty(),
            catalog: CATALOG,
            usage: UsageView {
                calls: usage.calls,
                ok: usage.ok,
                errors: usage.errors,
                skipped_budget: usage.skipped_budget,
                skipped_rate_limit: usage.skipped_rate_limit,
                accepted: usage.accepted,
                confirmed: usage.confirmed,
                overridden: usage.overridden,
                low_confidence: usage.low_confidence,
                input_tokens: usage.input_tokens,
                output_tokens: usage.output_tokens,
                neurons_today: usage.neurons_today,
                daily_budget: cfg.daily_budget,
                resets_at,
                last_latency_ms: usage.last_latency_ms,
                last_error: usage.last_error.clone(),
                last_ok_at: usage.last_ok_at.map(|t| t.to_rfc3339()),
            },
            model: cfg.model,
        }
    }

    pub fn update(&self, req: ConfigUpdate) -> Result<AiStatus, String> {
        let mut next = self.config();

        if let Some(account) = req.account_id.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
            if !account.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err("The account ID may only contain letters, digits, '-' and '_'.".to_string());
            }
            next.account_id = account.to_string();
        }
        if req.clear_token == Some(true) {
            next.token.clear();
        } else if let Some(token) = req.api_token.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            if token.chars().any(|c| c.is_whitespace() || c.is_control()) {
                return Err("The API token must not contain spaces or line breaks.".to_string());
            }
            next.token = token.to_string();
        }
        if let Some(model) = req.model {
            next.model = normalize_model(&model)
                .ok_or_else(|| "Unknown model: use a catalog model, clef / clef-flash / clef-omni, or an @cf/... model id.".to_string())?;
        }
        if let Some(model) = req.report_model {
            next.report_model = normalize_model(&model)
                .filter(|id| kind_of(id) == Kind::Chat)
                .ok_or_else(|| "The report writer must be a chat model such as Llama 3.3 70B; Clef models only choose between options and cannot write.".to_string())?;
        }
        if let Some(mode) = req.mode {
            next.mode = Mode::parse(&mode).ok_or_else(|| "The mode must be off, fallback or always.".to_string())?;
        }
        if let Some(min) = req.min_confidence {
            if !(0.0..=1.0).contains(&min) {
                return Err("The minimum confidence must be between 0 and 1.".to_string());
            }
            next.min_confidence = min;
        }
        if let Some(budget) = req.daily_budget {
            if !(100..=10_000).contains(&budget) {
                return Err("The daily Neuron budget must be between 100 and 10,000.".to_string());
            }
            next.daily_budget = budget;
        }

        // A stale error from the old credentials or model would only confuse the usage panel.
        let identity_changed = {
            let current = self.cfg.read().unwrap();
            current.account_id != next.account_id
                || current.token != next.token
                || current.model != next.model
                || current.report_model != next.report_model
        };
        *self.cfg.write().unwrap() = next;
        if identity_changed {
            self.usage.lock().unwrap().last_error = None;
        }
        Ok(self.status())
    }

    /// Decide whether to ask the AI about this email and, if so, ask it.
    pub async fn consult(&self, email: &IncomingEmail, rules: &RulesOutcome) -> AiOutcome {
        let cfg = self.config();
        if !cfg.configured() {
            return AiOutcome::None;
        }
        let wanted = match cfg.mode {
            Mode::Off => false,
            Mode::Always => true,
            Mode::Fallback => rules.email_type == "other" || rules.review,
        };
        if !wanted {
            return AiOutcome::None;
        }
        if let Some(note) = self.gate(&cfg) {
            return AiOutcome::Skipped(note);
        }
        let Ok(_permit) = self.permits.acquire().await else {
            return AiOutcome::Failed("the AI queue is closed".to_string());
        };
        match self.run(&cfg, &email.subject, &email.body, true).await {
            Ok(verdict) => AiOutcome::Verdict(verdict),
            Err(message) => AiOutcome::Failed(message),
        }
    }

    /// Budget and per-minute limits. Returns the skip note when the call must not happen.
    fn gate(&self, cfg: &AiConfig) -> Option<String> {
        {
            let mut usage = self.usage.lock().unwrap();
            usage.roll_day();
            if usage.neurons_today >= cfg.daily_budget as f64 {
                usage.skipped_budget += 1;
                return Some("AI skipped: daily Neuron budget reached".to_string());
            }
        }
        let mut window = self.window.lock().unwrap();
        let now = Instant::now();
        while window.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(60)) {
            window.pop_front();
        }
        if window.len() >= MAX_CALLS_PER_MINUTE {
            self.usage.lock().unwrap().skipped_rate_limit += 1;
            return Some(format!("AI skipped: rate limit reached ({MAX_CALLS_PER_MINUTE} calls per minute)"));
        }
        window.push_back(now);
        None
    }

    pub fn record_merge(&self, kind: MergeKind) {
        let mut usage = self.usage.lock().unwrap();
        match kind {
            MergeKind::Confirmed => {
                usage.accepted += 1;
                usage.confirmed += 1;
            }
            MergeKind::Overridden => {
                usage.accepted += 1;
                usage.overridden += 1;
            }
            MergeKind::Unsure => usage.low_confidence += 1,
            MergeKind::NotAsked | MergeKind::Skipped | MergeKind::Failed => {}
        }
    }

    /// Classify a fixed sample with the current settings (the "Test connection" button).
    pub async fn test(&self) -> TestResult {
        let cfg = self.config();
        let fail = |error: &str| TestResult {
            ok: false,
            latency_ms: 0,
            model: cfg.model.clone(),
            error: Some(error.to_string()),
            sample: None,
        };
        if !cfg.configured() {
            return fail("Cloudflare credentials are not set");
        }
        {
            let mut usage = self.usage.lock().unwrap();
            usage.roll_day();
            if usage.neurons_today >= cfg.daily_budget as f64 {
                return fail("The daily Neuron budget is used up");
            }
        }
        let subject = "Charged twice for order ORD-1";
        let body = "I was charged twice, please reverse the duplicate charge.";
        let Ok(_permit) = self.permits.acquire().await else {
            return fail("the AI queue is closed");
        };
        match self.run(&cfg, subject, body, false).await {
            Ok(verdict) => TestResult {
                ok: true,
                latency_ms: verdict.latency_ms,
                model: cfg.model.clone(),
                error: None,
                sample: Some(TestSample {
                    subject: subject.to_string(),
                    category: classifier::category_entry(&verdict.lane, &verdict.topic)
                        .map_or_else(|| verdict.topic.clone(), |(_, label, ..)| label.to_string()),
                    lane: verdict.lane,
                    probability: verdict.confidence,
                }),
            },
            Err(error) => fail(&error),
        }
    }

    /// Write a longer text (the AI report) with the report model. It counts against the same Neuron budget and
    /// per-minute limit as classification. Callers send aggregate numbers only, never email text.
    pub async fn write(&self, system: &str, user: &str) -> Result<Written, WriteError> {
        let cfg = self.config();
        if !cfg.configured() {
            return Err(WriteError::NotConfigured);
        }
        if let Some(note) = self.gate(&cfg) {
            return Err(WriteError::Skipped(note));
        }
        let Ok(_permit) = self.permits.acquire().await else {
            return Err(WriteError::Failed("the AI queue is closed".to_string()));
        };
        let model = cfg.report_model.clone();
        let request = json!({
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user },
            ],
            "max_tokens": REPORT_MAX_TOKENS,
            "temperature": 0.3,
        });

        let (json, latency_ms) = match self.call(&cfg, &model, &request, Some(REPORT_TIMEOUT)).await {
            Ok(ok) => ok,
            Err(message) => {
                self.record_call(&model, true, Err(&message), 0, 0, 0);
                return Err(WriteError::Failed(message));
            }
        };
        let result = unwrap_result(json);
        let reported = usage_tokens(&result, [("prompt_tokens", "completion_tokens"), ("input_tokens", "output_tokens")]);
        match chat_text(&result) {
            Ok(text) => {
                // Cloudflare normally reports token usage. If it does not, estimate at 4 characters per token so the budget still moves.
                let (input, output) =
                    reported.unwrap_or_else(|| (((system.len() + user.len()) / 4) as u64, (text.len() / 4) as u64));
                self.record_call(&model, true, Ok(()), latency_ms, input, output);
                Ok(Written {
                    neurons: neurons(&model, input, output),
                    model_label: model_info(&model).map_or_else(|| model.clone(), |m| m.label.to_string()),
                    model,
                    text,
                    latency_ms,
                    input_tokens: input,
                    output_tokens: output,
                })
            }
            Err(message) => {
                let (input, output) = reported.unwrap_or((0, 0));
                self.record_call(&model, true, Err(&message), latency_ms, input, output);
                Err(WriteError::Failed(message))
            }
        }
    }

    async fn run(&self, cfg: &AiConfig, subject: &str, body: &str, count_call: bool) -> Result<Verdict, String> {
        let kind = kind_of(&cfg.model);
        let request = match kind {
            Kind::Decision => decision_body(&cfg.model, subject, body),
            Kind::Chat => chat_body(subject, body),
        };

        let (json, latency_ms) = match self.call(cfg, &cfg.model, &request, None).await {
            Ok(ok) => ok,
            Err(message) => {
                self.record_call(&cfg.model, count_call, Err(&message), 0, 0, 0);
                return Err(message);
            }
        };
        let result = unwrap_result(json);
        let parsed = match kind {
            Kind::Decision => parse_decision(&result),
            Kind::Chat => parse_chat(&result),
        };
        match parsed {
            Ok(p) => {
                self.record_call(&cfg.model, count_call, Ok(()), latency_ms, p.input_tokens, p.output_tokens);
                Ok(Verdict {
                    lane: p.lane,
                    topic: p.topic,
                    sentiment: p.sentiment,
                    urgent: p.urgent,
                    confidence: p.confidence,
                    model: cfg.model.clone(),
                    latency_ms,
                })
            }
            Err(message) => {
                // The call was made (and billed) even though the answer was unusable.
                self.record_call(&cfg.model, count_call, Err(&message), latency_ms, 0, 0);
                Err(message)
            }
        }
    }

    fn record_call(&self, model: &str, count_call: bool, outcome: Result<(), &str>, latency_ms: u64, input: u64, output: u64) {
        let mut usage = self.usage.lock().unwrap();
        usage.roll_day();
        if count_call {
            usage.calls += 1;
        }
        usage.input_tokens += input;
        usage.output_tokens += output;
        usage.neurons_today += neurons(model, input, output);
        if latency_ms > 0 {
            usage.last_latency_ms = Some(latency_ms);
        }
        match outcome {
            Ok(()) => {
                if count_call {
                    usage.ok += 1;
                }
                usage.last_ok_at = Some(Utc::now());
                usage.last_error = None;
            }
            Err(message) => {
                if count_call {
                    usage.errors += 1;
                }
                usage.last_error = Some(message.to_string());
            }
        }
    }

    async fn call(&self, cfg: &AiConfig, model: &str, body: &Value, timeout: Option<Duration>) -> Result<(Value, u64), String> {
        let url = format!(
            "{}/accounts/{}/ai/run/{}",
            cfg.base_url.trim_end_matches('/'),
            cfg.account_id,
            model
        );
        let started = Instant::now();
        let mut request = self.client.post(&url).bearer_auth(&cfg.token).json(body);
        if let Some(timeout) = timeout {
            request = request.timeout(timeout);
        }
        let response = request.send().await.map_err(describe_transport_error)?;
        let status = response.status();
        let text = response.text().await.map_err(describe_transport_error)?;
        let latency_ms = started.elapsed().as_millis() as u64;
        let json: Value = serde_json::from_str(&text)
            .map_err(|_| format!("unexpected response (HTTP {})", status.as_u16()))?;
        if !status.is_success() || json.get("success") == Some(&Value::Bool(false)) {
            return Err(describe_api_error(&json, status.as_u16()));
        }
        Ok((json, latency_ms))
    }
}

/// Rules first, then (maybe) the AI, then merge. This is the single entry point for classifying live mail.
pub async fn classify_email(ai: &AiService, raw: IncomingEmail) -> ClassifiedEmail {
    let rules = classifier::analyze(&raw);
    let outcome = ai.consult(&raw, &rules).await;
    let decision = classifier::merge(&rules, &outcome, ai.min_confidence());
    ai.record_merge(decision.kind);
    classifier::build(raw, &rules, decision)
}

fn describe_transport_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "timed out".to_string()
    } else if error.is_connect() {
        "could not reach Cloudflare".to_string()
    } else {
        format!("network error: {}", error.without_url())
    }
}

fn describe_api_error(json: &Value, status: u16) -> String {
    let first = json.get("errors").and_then(Value::as_array).and_then(|e| e.first());
    match first {
        Some(error) => {
            let message = error.get("message").and_then(Value::as_str).unwrap_or("unknown error");
            match error.get("code").and_then(Value::as_i64) {
                Some(code) => format!("{message} ({code})"),
                None => message.to_string(),
            }
        }
        None => format!("HTTP {status}"),
    }
}

/// REST responses are wrapped in `{"result": ...}`; accept the bare shape as well.
fn unwrap_result(json: Value) -> Value {
    match json.get("result") {
        Some(result) if result.is_object() => result.clone(),
        _ => json,
    }
}

fn truncate_chars(text: String, limit: usize) -> String {
    if text.chars().count() <= limit {
        text
    } else {
        text.chars().take(limit).collect()
    }
}

fn email_state(subject: &str, body: &str) -> String {
    truncate_chars(format!("Subject: {subject}\n\n{body}"), STATE_LIMIT_CHARS)
}

fn topic_question(lane: &str) -> Option<&'static str> {
    match lane {
        "complaints" => Some("complaint_topic"),
        "payments" => Some("payment_topic"),
        "receipts" => Some("receipt_topic"),
        _ => None,
    }
}

fn lane_descriptions() -> [(&'static str, &'static str); 4] {
    [
        ("complaints", "The customer reports a problem with an order, delivery, product, account or service and wants it fixed."),
        ("payments", "The email is about money movement: a payment, a charge, a refund status, a chargeback or a transaction."),
        ("receipts", "The customer asks for or wants to correct a document: an invoice, a GST invoice, a receipt or proof of payment."),
        ("other", "Anything else: thanks, general or product questions, store hours, spam."),
    ]
}

fn criteria(lane: &str) -> Value {
    let mut map = Map::new();
    for category in classifier::lane_categories(lane) {
        map.insert(category.key.to_string(), Value::String(category.hint.to_string()));
    }
    Value::Object(map)
}

fn decision_body(model: &str, subject: &str, body: &str) -> Value {
    let lane_criteria: Map<String, Value> = lane_descriptions()
        .iter()
        .map(|(lane, text)| (lane.to_string(), Value::String(text.to_string())))
        .collect();
    json!({
        "model": short_name(model),
        "state": email_state(subject, body),
        "questions": {
            "lane": {
                "type": "choice",
                "instructions": "Which kind of customer email is this?",
                "criteria": lane_criteria,
            },
            "complaint_topic": {
                "type": "choice",
                "instructions": "If this is a complaint, what is it about?",
                "criteria": criteria("complaints"),
            },
            "payment_topic": {
                "type": "choice",
                "instructions": "If this is about a payment, what is it about?",
                "criteria": criteria("payments"),
            },
            "receipt_topic": {
                "type": "choice",
                "instructions": "If this is about a document, what is it about?",
                "criteria": criteria("receipts"),
            },
            "sentiment": {
                "type": "choice",
                "instructions": "What is the customer's tone?",
                "criteria": {
                    "negative": "Upset, frustrated or complaining",
                    "neutral": "Matter-of-fact",
                    "positive": "Happy or grateful",
                },
            },
            "urgent": {
                "type": "noul",
                "instructions": "Does the customer threaten a chargeback, legal action, a consumer court case or fraud, or demand immediate action?",
            },
        },
    })
}

fn chat_prompt() -> String {
    let mut prompt = String::from(
        "You triage customer emails for an online store. Reply with ONLY a JSON object, no other text.\n\nLanes:\n",
    );
    for (lane, text) in lane_descriptions() {
        prompt.push_str(&format!("- {lane}: {text}\n"));
    }
    prompt.push_str("\nTopics per lane (use the key):\n");
    for lane in ["complaints", "payments", "receipts"] {
        prompt.push_str(&format!("{lane}:\n"));
        for category in classifier::lane_categories(lane) {
            prompt.push_str(&format!("  - {}: {}\n", category.key, category.hint));
        }
    }
    prompt.push_str(
        "For lane \"other\" use topic \"unclassified\".\n\nJSON shape: {\"lane\": \"...\", \"topic\": \"...\", \"sentiment\": \"negative|neutral|positive\", \"urgent\": true|false, \"confidence\": 0.0-1.0}\n\"urgent\" is true if the customer threatens a chargeback, legal action or fraud, or demands immediate action.",
    );
    prompt
}

fn chat_body(subject: &str, body: &str) -> Value {
    json!({
        "messages": [
            { "role": "system", "content": chat_prompt() },
            { "role": "user", "content": email_state(subject, body) },
        ],
        "max_tokens": 120,
        "temperature": 0,
    })
}

fn unit(value: Option<f64>) -> f64 {
    value.filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0)
}

/// One `choice` answer: the option and its probability, validated against the allowed options.
fn choice_answer(answers: &Map<String, Value>, id: &str, allowed: &[&str]) -> Result<(String, f64), String> {
    let answer = answers.get(id).ok_or_else(|| format!("the answer for '{id}' is missing"))?;
    let choice = answer
        .get("choice")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("the answer for '{id}' has no choice"))?;
    if !allowed.contains(&choice) {
        return Err(format!("unexpected option '{choice}' for '{id}'"));
    }
    let probability = answer
        .get("probabilities")
        .and_then(|p| p.get(choice))
        .and_then(Value::as_f64)
        .or_else(|| answer.get("confidence").and_then(Value::as_f64));
    Ok((choice.to_string(), unit(probability)))
}

fn usage_tokens(result: &Value, pairs: [(&str, &str); 2]) -> Option<(u64, u64)> {
    let usage = result.get("usage")?;
    pairs.iter().find_map(|(input, output)| {
        Some((usage.get(*input)?.as_u64()?, usage.get(*output).and_then(Value::as_u64).unwrap_or(0)))
    })
}

fn parse_decision(result: &Value) -> Result<Parsed, String> {
    let answers = result
        .get("answers")
        .and_then(Value::as_object)
        .ok_or_else(|| "the response had no answers".to_string())?;

    let (lane, lane_p) = choice_answer(answers, "lane", &LANES)?;
    let (topic, confidence) = match topic_question(&lane) {
        None => ("unclassified".to_string(), lane_p),
        Some(question) => {
            let categories = classifier::lane_categories(&lane);
            let allowed: Vec<&str> = categories.iter().map(|c| c.key).collect();
            let (topic, topic_p) = choice_answer(answers, question, &allowed)?;
            (topic, lane_p.min(topic_p))
        }
    };
    let sentiment = choice_answer(answers, "sentiment", &SENTIMENTS)
        .map(|(value, _)| value)
        .unwrap_or_else(|_| "neutral".to_string());
    let urgent = unit(answers.get("urgent").and_then(|a| a.get("noul")).and_then(Value::as_f64));
    let (input_tokens, output_tokens) =
        usage_tokens(result, [("input_tokens", "output_tokens"), ("prompt_tokens", "completion_tokens")]).unwrap_or((0, 0));

    Ok(Parsed { lane, topic, sentiment, urgent, confidence, input_tokens, output_tokens })
}

/// The first `{` to the last `}` of a model reply, tolerating ``` fences and chatter around it.
fn extract_json(text: &str) -> Result<Value, String> {
    let start = text.find('{').ok_or_else(|| "the model did not return JSON".to_string())?;
    let end = text.rfind('}').ok_or_else(|| "the model did not return JSON".to_string())?;
    if end < start {
        return Err("the model did not return JSON".to_string());
    }
    serde_json::from_str(&text[start..=end]).map_err(|_| "the model returned malformed JSON".to_string())
}

/// The text of a chat model's reply, whichever shape Cloudflare returned it in.
fn chat_text(result: &Value) -> Result<String, String> {
    let reply = result
        .get("response")
        .and_then(Value::as_str)
        .or_else(|| result.pointer("/choices/0/message/content").and_then(Value::as_str))
        .ok_or_else(|| "the response had no text".to_string())?
        .trim();
    if reply.is_empty() {
        return Err("the response had no text".to_string());
    }
    Ok(reply.to_string())
}

fn parse_chat(result: &Value) -> Result<Parsed, String> {
    let reply = result
        .get("response")
        .cloned()
        .or_else(|| result.pointer("/choices/0/message/content").cloned())
        .ok_or_else(|| "the response had no text".to_string())?;
    let answer = match reply {
        Value::Object(_) => reply,
        Value::String(text) => extract_json(&text)?,
        _ => return Err("the response had no text".to_string()),
    };

    let lane = answer.get("lane").and_then(Value::as_str).unwrap_or_default().to_lowercase();
    if !LANES.contains(&lane.as_str()) {
        return Err(format!("unexpected lane '{lane}'"));
    }
    let topic = if lane == "other" {
        "unclassified".to_string()
    } else {
        let topic = answer.get("topic").and_then(Value::as_str).unwrap_or_default().to_lowercase();
        if classifier::category_entry(&lane, &topic).is_none() {
            return Err(format!("unexpected topic '{topic}' for {lane}"));
        }
        topic
    };
    let sentiment = answer
        .get("sentiment")
        .and_then(Value::as_str)
        .map(str::to_lowercase)
        .filter(|s| SENTIMENTS.contains(&s.as_str()))
        .unwrap_or_else(|| "neutral".to_string());
    let urgent = match answer.get("urgent") {
        Some(Value::Bool(true)) => 1.0,
        Some(Value::Number(n)) => unit(n.as_f64()),
        _ => 0.0,
    };
    let confidence = answer.get("confidence").and_then(Value::as_f64).map_or(0.5, |c| unit(Some(c)));
    let (input_tokens, output_tokens) =
        usage_tokens(result, [("prompt_tokens", "completion_tokens"), ("input_tokens", "output_tokens")]).unwrap_or((0, 0));

    Ok(Parsed { lane, topic, sentiment, urgent, confidence, input_tokens, output_tokens })
}


/// What the advisor needs to know about the AI: is it connected, and is it switched on?
#[derive(Clone, Debug)]
pub struct AiSummary {
    pub configured: bool,
    pub mode: Mode,
    pub model_label: String,
}

impl AiSummary {
    pub fn active(&self) -> bool {
        self.configured && self.mode != Mode::Off
    }

    pub fn mode_label(&self) -> &'static str {
        match self.mode {
            Mode::Off => "off",
            Mode::Fallback => "when unsure",
            Mode::Always => "every email",
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, extract::Path, http::{HeaderMap, StatusCode}, routing::post};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    const TOKEN: &str = "secret-token-123";

    fn email(subject: &str, body: &str) -> IncomingEmail {
        let mut e = crate::data::generate_email(crate::data::default_profile());
        e.subject = subject.to_string();
        e.body = body.to_string();
        e.context.refund_status = "none".to_string();
        e
    }

    fn config(base_url: String, mode: Mode, model: &str) -> AiConfig {
        AiConfig {
            account_id: "acct123".to_string(),
            token: TOKEN.to_string(),
            model: model.to_string(),
            mode,
            min_confidence: 0.55,
            daily_budget: 9000,
            base_url,
            report_model: DEFAULT_REPORT_MODEL.to_string(),
        }
    }

    fn choice(chosen: &str, options: &[&str], p: f64) -> Value {
        let rest = (1.0 - p) / (options.len().max(2) - 1) as f64;
        let probabilities: Map<String, Value> = options
            .iter()
            .map(|o| (o.to_string(), json!(if *o == chosen { p } else { rest })))
            .collect();
        json!({ "type": "choice", "choice": chosen, "probabilities": probabilities, "confidence": 0.8 })
    }

    fn decision_answers(lane: &str, topic: &str, p: f64) -> Value {
        let lanes = ["complaints", "payments", "receipts", "other"];
        let mut answers = json!({
            "lane": choice(lane, &lanes, p),
            "sentiment": choice("negative", &SENTIMENTS, 0.9),
            "urgent": { "type": "noul", "noul": 0.1 },
        });
        if let Some(question) = topic_question(lane) {
            let categories = classifier::lane_categories(lane);
            let keys: Vec<&str> = categories.iter().map(|c| c.key).collect();
            answers[question] = choice(topic, &keys, p);
        }
        json!({ "model": "clef-flash", "answers": answers, "usage": { "input_tokens": 600, "output_tokens": 0 } })
    }

    /// A local stand-in for Cloudflare: checks the bearer token, counts calls, answers with `reply`.
    async fn mock(reply: impl Fn(&Value) -> (u16, Value) + Send + Sync + 'static) -> (String, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let reply = Arc::new(reply);
        let app = Router::new().route(
            "/client/v4/accounts/{account}/ai/run/{*model}",
            post(move |Path((_account, _model)): Path<(String, String)>, headers: HeaderMap, Json(body): Json<Value>| {
                let counter = counter.clone();
                let reply = reply.clone();
                async move {
                    counter.fetch_add(1, Ordering::SeqCst);
                    let authorized = headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .is_some_and(|v| v == format!("Bearer {TOKEN}"));
                    if !authorized {
                        return (
                            StatusCode::UNAUTHORIZED,
                            Json(json!({ "result": null, "success": false, "errors": [{ "code": 10000, "message": "Authentication error" }], "messages": [] })),
                        );
                    }
                    let (status, payload) = reply(&body);
                    (StatusCode::from_u16(status).unwrap(), Json(payload))
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (format!("http://{addr}/client/v4"), calls)
    }

    #[test]
    fn decision_response_parses_wrapped_and_bare() {
        let bare = decision_answers("payments", "double_charge", 0.9);
        let wrapped = json!({ "result": bare.clone(), "success": true, "errors": [], "messages": [] });
        for body in [bare, wrapped] {
            let parsed = parse_decision(&unwrap_result(body)).unwrap();
            assert_eq!((parsed.lane.as_str(), parsed.topic.as_str()), ("payments", "double_charge"));
            assert!((parsed.confidence - 0.9).abs() < 1e-9);
            assert_eq!(parsed.sentiment, "negative");
            assert_eq!((parsed.input_tokens, parsed.output_tokens), (600, 0));
        }
    }

    #[test]
    fn decision_confidence_is_the_weaker_of_lane_and_topic_and_other_uses_lane_only() {
        let mut body = decision_answers("complaints", "damaged", 0.9);
        let categories = classifier::lane_categories("complaints");
        let keys: Vec<&str> = categories.iter().map(|c| c.key).collect();
        body["answers"]["complaint_topic"] = choice("damaged", &keys, 0.6);
        assert!((parse_decision(&body).unwrap().confidence - 0.6).abs() < 1e-9);

        let other = parse_decision(&decision_answers("other", "unclassified", 0.8)).unwrap();
        assert_eq!((other.lane.as_str(), other.topic.as_str()), ("other", "unclassified"));
        assert!((other.confidence - 0.8).abs() < 1e-9);
    }

    #[test]
    fn decision_answers_outside_the_allowed_options_are_rejected() {
        let mut body = decision_answers("complaints", "damaged", 0.9);
        body["answers"]["lane"]["choice"] = json!("spam");
        assert!(parse_decision(&body).unwrap_err().contains("unexpected option 'spam'"));
        let mut body = decision_answers("complaints", "damaged", 0.9);
        body["answers"]["complaint_topic"]["choice"] = json!("telepathy");
        assert!(parse_decision(&body).is_err());
        assert!(parse_decision(&json!({ "nothing": true })).is_err());
    }

    #[test]
    fn chat_responses_parse_plain_fenced_and_openai_shapes() {
        let plain = json!({ "response": "{\"lane\":\"payments\",\"topic\":\"failed\",\"sentiment\":\"negative\",\"urgent\":false,\"confidence\":0.82}", "usage": { "prompt_tokens": 400, "completion_tokens": 30 } });
        let p = parse_chat(&plain).unwrap();
        assert_eq!((p.lane.as_str(), p.topic.as_str(), p.input_tokens, p.output_tokens), ("payments", "failed", 400, 30));
        assert!((p.confidence - 0.82).abs() < 1e-9);

        let fenced = json!({ "response": "Sure!\n```json\n{\"lane\":\"complaints\",\"topic\":\"delivery\",\"sentiment\":\"negative\",\"urgent\":true,\"confidence\":0.7}\n```" });
        let p = parse_chat(&fenced).unwrap();
        assert_eq!((p.lane.as_str(), p.urgent), ("complaints", 1.0));

        let openai = json!({ "choices": [{ "message": { "content": "{\"lane\":\"other\",\"topic\":\"whatever\",\"sentiment\":\"positive\",\"confidence\":0.9}" } }] });
        let p = parse_chat(&openai).unwrap();
        assert_eq!((p.lane.as_str(), p.topic.as_str(), p.sentiment.as_str()), ("other", "unclassified", "positive"));

        let object = json!({ "response": { "lane": "receipts", "topic": "duplicate", "sentiment": "neutral", "confidence": 0.66 } });
        assert_eq!(parse_chat(&object).unwrap().topic, "duplicate");

        assert!(parse_chat(&json!({ "response": "I cannot help with that." })).is_err());
        assert!(parse_chat(&json!({ "response": "{\"lane\":\"complaints\",\"topic\":\"made_up\"}" })).is_err());
    }

    #[test]
    fn request_criteria_come_from_the_rule_tables() {
        let body = decision_body("@cf/cloudflare/clef-flash", "Hi", "Hello");
        assert_eq!(body["model"], "clef-flash");
        for (lane, question) in [("complaints", "complaint_topic"), ("payments", "payment_topic"), ("receipts", "receipt_topic")] {
            let sent: Vec<String> = body["questions"][question]["criteria"].as_object().unwrap().keys().cloned().collect();
            let mut expected: Vec<String> = classifier::lane_categories(lane).iter().map(|c| c.key.to_string()).collect();
            let mut sent = sent;
            sent.sort();
            expected.sort();
            assert_eq!(sent, expected, "{lane}");
        }
        assert!(chat_prompt().contains("account: Cannot log in"));
        let long = "x".repeat(5000);
        assert_eq!(decision_body("clef", "s", &long)["state"].as_str().unwrap().chars().count(), STATE_LIMIT_CHARS);
    }

    #[test]
    fn config_updates_are_validated_and_secrets_stay_hidden() {
        let ai = AiService::new(config("http://unused".to_string(), Mode::Off, DEFAULT_MODEL));
        assert!(ai.update(ConfigUpdate { mode: Some("sometimes".into()), ..Default::default() }).is_err());
        assert!(ai.update(ConfigUpdate { min_confidence: Some(1.5), ..Default::default() }).is_err());
        assert!(ai.update(ConfigUpdate { daily_budget: Some(50), ..Default::default() }).is_err());
        assert!(ai.update(ConfigUpdate { model: Some("gpt-5".into()), ..Default::default() }).is_err());
        assert!(ai.update(ConfigUpdate { account_id: Some("../evil".into()), ..Default::default() }).is_err());
        assert!(ai.update(ConfigUpdate { api_token: Some("two words".into()), ..Default::default() }).is_err());

        let status = ai
            .update(ConfigUpdate { model: Some("clef".into()), mode: Some("always".into()), ..Default::default() })
            .unwrap();
        assert_eq!(status.model, "@cf/cloudflare/clef");
        assert_eq!(status.mode, Mode::Always);
        // An empty token keeps the saved one; clearing removes it.
        assert!(ai.update(ConfigUpdate { api_token: Some(String::new()), ..Default::default() }).unwrap().token_set);
        assert!(!ai.update(ConfigUpdate { clear_token: Some(true), ..Default::default() }).unwrap().token_set);

        let json = serde_json::to_string(&ai.status()).unwrap();
        assert!(!json.contains(TOKEN));
        assert!(!format!("{:?}", ai.config()).contains(TOKEN));
        assert_eq!(mask_account("0123456789abcdef"), "0123…ef");
        assert_eq!(mask_account("abc"), "••••");
    }

    #[tokio::test]
    async fn daily_budget_and_rate_limit_skip_without_calling_cloudflare() {
        let (base, calls) = mock(|_| (200, decision_answers("other", "unclassified", 0.9))).await;
        let ai = AiService::new(config(base, Mode::Fallback, DEFAULT_MODEL));
        let other = email("Thanks", "Thank you so much, love it.");
        let rules = classifier::analyze(&other);
        assert_eq!(rules.email_type, "other");

        {
            let mut usage = ai.usage.lock().unwrap();
            usage.day = Some(Utc::now().date_naive());
            usage.neurons_today = 9000.0;
        }
        let AiOutcome::Skipped(note) = ai.consult(&other, &rules).await else { panic!("expected a skip") };
        assert!(note.contains("daily Neuron budget"));
        assert_eq!(ai.status().usage.skipped_budget, 1);

        ai.usage.lock().unwrap().neurons_today = 0.0;
        {
            let mut window = ai.window.lock().unwrap();
            for _ in 0..MAX_CALLS_PER_MINUTE {
                window.push_back(Instant::now());
            }
        }
        let AiOutcome::Skipped(note) = ai.consult(&other, &rules).await else { panic!("expected a skip") };
        assert!(note.contains("rate limit"));
        assert_eq!(calls.load(Ordering::SeqCst), 0, "nothing may reach Cloudflare when skipped");
    }

    #[tokio::test]
    async fn fallback_asks_only_when_unsure_and_always_asks_every_time() {
        let (base, calls) = mock(|_| (200, decision_answers("complaints", "damaged", 0.95))).await;
        let confident = email("Damaged", "My order arrived damaged and the product is broken. Please send a replacement.");
        assert!(!classifier::analyze(&confident).review, "premise: the rules are confident");

        let ai = AiService::new(config(base.clone(), Mode::Fallback, DEFAULT_MODEL));
        let c = classify_email(&ai, confident.clone()).await;
        assert_eq!((c.classified_by.as_str(), calls.load(Ordering::SeqCst)), ("rules", 0));

        let ai = AiService::new(config(base, Mode::Always, DEFAULT_MODEL));
        let c = classify_email(&ai, confident).await;
        assert_eq!((c.classified_by.as_str(), calls.load(Ordering::SeqCst)), ("rules+ai", 1));
        assert_eq!(c.ai_model.as_deref(), Some(DEFAULT_MODEL));
    }

    #[tokio::test]
    async fn end_to_end_ai_promotes_an_unclassifiable_email_and_tracks_usage() {
        let (base, _) = mock(|_| (200, json!({ "result": decision_answers("payments", "double_charge", 0.9), "success": true, "errors": [], "messages": [] }))).await;
        let ai = AiService::new(config(base, Mode::Fallback, DEFAULT_MODEL));
        let raw = email("Help", "Hi, the amount left my account twice for the same order, please sort it out.");
        assert_eq!(classifier::analyze(&raw).email_type, "other");

        let c = classify_email(&ai, raw).await;
        assert_eq!((c.classified_by.as_str(), c.email_type.as_str(), c.category.as_str()), ("ai", "payments", "double_charge"));
        assert_eq!(c.severity, "high");

        let usage = ai.status().usage;
        assert_eq!((usage.calls, usage.ok, usage.errors, usage.overridden, usage.accepted), (1, 1, 0, 1, 1));
        assert_eq!(usage.input_tokens, 600);
        // 600 tokens at Clef Flash's 3455 Neurons per million.
        assert!((usage.neurons_today - 600.0 * 3455.0 / 1e6).abs() < 1e-9);
        assert!(usage.last_error.is_none() && usage.last_ok_at.is_some() && usage.last_latency_ms.is_some());
    }

    #[tokio::test]
    async fn authentication_failure_keeps_the_rules_result_and_surfaces_the_error() {
        let (base, _) = mock(|_| (200, decision_answers("other", "unclassified", 0.9))).await;
        let mut cfg = config(base, Mode::Fallback, DEFAULT_MODEL);
        cfg.token = "wrong-token".to_string();
        let ai = AiService::new(cfg);

        let c = classify_email(&ai, email("Thanks", "Thank you so much, love it.")).await;
        assert_eq!((c.classified_by.as_str(), c.email_type.as_str()), ("rules", "other"));
        assert_eq!(c.ai_note.as_deref(), Some("Cloudflare error: Authentication error (10000) — kept the rules result"));

        let status = ai.status();
        assert_eq!((status.usage.calls, status.usage.ok, status.usage.errors), (1, 0, 1));
        assert_eq!(status.usage.last_error.as_deref(), Some("Authentication error (10000)"));
        assert!(!serde_json::to_string(&status).unwrap().contains("wrong-token"));

        let test = ai.test().await;
        assert!(!test.ok);
        assert!(test.error.unwrap().contains("Authentication error"));
        assert_eq!(ai.status().usage.calls, 1, "the connection test is not a classification call");
    }

    #[tokio::test]
    async fn server_errors_and_garbage_are_errors_not_classifications() {
        let (base, _) = mock(|_| (503, json!({ "success": false, "errors": [{ "code": 3040, "message": "Capacity temporarily exceeded" }], "result": null }))).await;
        let ai = AiService::new(config(base, Mode::Fallback, DEFAULT_MODEL));
        let c = classify_email(&ai, email("Thanks", "Thank you so much, love it.")).await;
        assert_eq!(c.classified_by, "rules");
        assert!(c.ai_note.unwrap().contains("Capacity temporarily exceeded (3040)"));

        let (base, _) = mock(|_| (200, json!({ "result": { "answers": { "lane": { "type": "choice", "choice": "spam" } } }, "success": true }))).await;
        let ai = AiService::new(config(base, Mode::Fallback, DEFAULT_MODEL));
        let c = classify_email(&ai, email("Thanks", "Thank you so much, love it.")).await;
        assert_eq!(c.classified_by, "rules");
        assert!(c.ai_note.unwrap().contains("unexpected option 'spam'"));

        let ai = AiService::new(config("http://127.0.0.1:9/client/v4".to_string(), Mode::Fallback, DEFAULT_MODEL));
        let c = classify_email(&ai, email("Thanks", "Thank you so much, love it.")).await;
        assert!(c.ai_note.unwrap().contains("could not reach Cloudflare"));
    }

    #[tokio::test]
    async fn chat_models_work_through_the_same_pipeline() {
        let (base, _) = mock(|body| {
            assert!(body["messages"].is_array(), "chat models get messages, not questions");
            (200, json!({ "result": { "response": "{\"lane\":\"payments\",\"topic\":\"failed\",\"sentiment\":\"negative\",\"urgent\":false,\"confidence\":0.85}", "usage": { "prompt_tokens": 500, "completion_tokens": 30 } }, "success": true }))
        })
        .await;
        let ai = AiService::new(config(base, Mode::Always, "@cf/meta/llama-3.1-8b-instruct-fp8-fast"));
        let c = classify_email(&ai, email("Help", "Hi, the amount left my account twice for the same order, please sort it out.")).await;
        assert_eq!((c.classified_by.as_str(), c.category.as_str()), ("ai", "failed"));
        let usage = ai.status().usage;
        assert_eq!((usage.input_tokens, usage.output_tokens), (500, 30));
        assert!((usage.neurons_today - (500.0 * 4119.0 + 30.0 * 34868.0) / 1e6).abs() < 1e-9);
    }

    #[tokio::test]
    async fn connection_test_reports_a_sample() {
        let (base, _) = mock(|_| (200, decision_answers("payments", "double_charge", 0.93))).await;
        let ai = AiService::new(config(base, Mode::Off, DEFAULT_MODEL));
        let result = ai.test().await;
        assert!(result.ok, "{:?}", result.error);
        let sample = result.sample.unwrap();
        assert_eq!((sample.lane.as_str(), sample.category.as_str()), ("payments", "Duplicate charge"));
        assert!((sample.probability - 0.93).abs() < 1e-9);

        let unconfigured = AiService::new(AiConfig { token: String::new(), ..config("http://unused".to_string(), Mode::Off, DEFAULT_MODEL) });
        assert_eq!(unconfigured.test().await.error.as_deref(), Some("Cloudflare credentials are not set"));
    }

    #[test]
    fn credentials_alone_never_turn_the_ai_on() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_string())
        };
        let none = AiConfig::from_lookup(env(&[]));
        assert_eq!((none.mode, none.model.as_str(), none.daily_budget), (Mode::Off, DEFAULT_MODEL, 9000));
        let full = AiConfig::from_lookup(env(&[("CF_ACCOUNT_ID", "a1"), ("CF_API_TOKEN", "t1"), ("CF_MODEL", "clef")]));
        assert!(full.configured());
        assert_eq!((full.mode, full.model.as_str()), (Mode::Off, "@cf/cloudflare/clef"));
        let on = AiConfig::from_lookup(env(&[("CF_ACCOUNT_ID", "a1"), ("CF_API_TOKEN", "t1"), ("AI_MODE", "fallback")]));
        assert_eq!(on.mode, Mode::Fallback);

        // The standard Cloudflare variable names work too, and CF_* takes precedence when both are set.
        let std_names = AiConfig::from_lookup(env(&[("CLOUDFLARE_ACCOUNT_ID", "acct-std"), ("CLOUDFLARE_API_TOKEN", "tok-std")]));
        assert_eq!((std_names.account_id.as_str(), std_names.token.as_str(), std_names.mode), ("acct-std", "tok-std", Mode::Off));
        let both = AiConfig::from_lookup(env(&[("CF_ACCOUNT_ID", "acct-cf"), ("CLOUDFLARE_ACCOUNT_ID", "acct-std"), ("CF_API_TOKEN", "tok-cf"), ("CLOUDFLARE_API_TOKEN", "tok-std")]));
        assert!(AiService::new(std_names).summary().configured);
        assert_eq!((both.account_id.as_str(), both.token.as_str()), ("acct-cf", "tok-cf"));
    }

    fn report_reply(text: &str) -> Value {
        json!({ "result": { "response": text, "usage": { "prompt_tokens": 2000, "completion_tokens": 700 } }, "success": true, "errors": [], "messages": [] })
    }

    #[tokio::test]
    async fn the_report_model_writes_with_its_own_rates_whatever_the_classification_mode() {
        let (base, calls) = mock(|body| {
            assert_eq!(body["messages"][0]["role"], "system");
            assert_eq!(body["messages"][0]["content"], "write well");
            assert_eq!(body["messages"][1]["content"], "the facts");
            assert_eq!(body["max_tokens"], 900);
            (200, report_reply("  ## Bottom line\nAll fine.  "))
        })
        .await;
        // Classification is off and uses Clef Flash; the report still goes to the report model.
        let ai = AiService::new(config(base, Mode::Off, DEFAULT_MODEL));
        let written = ai.write("write well", "the facts").await.expect("written");

        assert_eq!(written.text, "## Bottom line\nAll fine.");
        assert_eq!((written.model.as_str(), written.model_label.as_str()), (DEFAULT_REPORT_MODEL, "Llama 3.3 70B (fast)"));
        assert_eq!((written.input_tokens, written.output_tokens), (2000, 700));
        // 2000 input tokens at 26,668 and 700 output tokens at 204,805 Neurons per million.
        let expected = (2000.0 * 26668.0 + 700.0 * 204805.0) / 1e6;
        assert!((written.neurons - expected).abs() < 1e-6, "{}", written.neurons);

        let usage = ai.status().usage;
        assert_eq!((usage.calls, usage.ok, usage.errors, usage.input_tokens, usage.output_tokens), (1, 1, 0, 2000, 700));
        assert!((usage.neurons_today - expected).abs() < 1e-6, "the report spends from the same daily budget");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_report_that_cannot_be_written_says_why_and_never_looks_like_success() {
        let unconfigured = AiService::new(AiConfig { token: String::new(), ..config("http://unused".to_string(), Mode::Off, DEFAULT_MODEL) });
        assert!(matches!(unconfigured.write("s", "u").await, Err(WriteError::NotConfigured)));

        let (base, calls) = mock(|_| (200, report_reply("text"))).await;
        let ai = AiService::new(config(base, Mode::Off, DEFAULT_MODEL));
        {
            let mut usage = ai.usage.lock().unwrap();
            usage.day = Some(Utc::now().date_naive());
            usage.neurons_today = 9000.0;
        }
        let Err(WriteError::Skipped(note)) = ai.write("s", "u").await else { panic!("expected a skip") };
        assert!(note.contains("daily Neuron budget"));
        assert_eq!(calls.load(Ordering::SeqCst), 0, "nothing may reach Cloudflare when the budget is used up");

        let (base, _) = mock(|_| (503, json!({ "success": false, "errors": [{ "code": 3040, "message": "Capacity temporarily exceeded" }], "result": null }))).await;
        let ai = AiService::new(config(base, Mode::Off, DEFAULT_MODEL));
        let Err(WriteError::Failed(message)) = ai.write("s", "u").await else { panic!("expected a failure") };
        assert!(message.contains("Capacity temporarily exceeded (3040)"));
        let usage = ai.status().usage;
        assert_eq!((usage.calls, usage.ok, usage.errors), (1, 0, 1));

        let (base, _) = mock(|_| (200, report_reply("   "))).await;
        let ai = AiService::new(config(base, Mode::Off, DEFAULT_MODEL));
        let Err(WriteError::Failed(message)) = ai.write("s", "u").await else { panic!("an empty answer is a failure") };
        assert_eq!(message, "the response had no text");
        assert_eq!(ai.status().usage.errors, 1);
    }

    #[tokio::test]
    async fn openai_style_replies_work_and_missing_usage_is_estimated_so_the_budget_still_moves() {
        let text = "x".repeat(400);
        let reply = text.clone();
        let (base, _) = mock(move |_| (200, json!({ "result": { "choices": [{ "message": { "content": reply } }] }, "success": true }))).await;
        let ai = AiService::new(config(base, Mode::Off, DEFAULT_MODEL));
        let written = ai.write(&"s".repeat(40), &"u".repeat(360)).await.expect("written");
        assert_eq!(written.text, text);
        // No usage block: (40 + 360) / 4 input tokens and 400 / 4 output tokens.
        assert_eq!((written.input_tokens, written.output_tokens), (100, 100));
        assert!(ai.status().usage.neurons_today > 0.0);
    }

    #[test]
    fn the_report_writer_is_a_chat_model_chosen_separately_from_the_classifier() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_string())
        };
        assert_eq!(AiConfig::from_lookup(env(&[])).report_model, DEFAULT_REPORT_MODEL);
        // A decision model cannot write, so it is ignored.
        assert_eq!(AiConfig::from_lookup(env(&[("CF_REPORT_MODEL", "clef-flash")])).report_model, DEFAULT_REPORT_MODEL);
        const SCOUT: &str = "@cf/meta/llama-4-scout-17b-16e-instruct";
        assert_eq!(AiConfig::from_lookup(env(&[("CF_REPORT_MODEL", SCOUT)])).report_model, SCOUT);

        let ai = AiService::offline();
        let error = ai.update(ConfigUpdate { report_model: Some("clef".to_string()), ..Default::default() }).unwrap_err();
        assert!(error.contains("chat model"));
        let status = ai.update(ConfigUpdate { report_model: Some(SCOUT.to_string()), ..Default::default() }).unwrap();
        assert_eq!((status.report_model.as_str(), status.report_model_label.as_str()), (SCOUT, "Llama 4 Scout 17B"));
        assert_eq!(status.model, DEFAULT_MODEL, "the classifier is untouched");

        // Catalog rates come from Cloudflare's pricing page.
        let (input, output) = rates(DEFAULT_REPORT_MODEL);
        assert_eq!((input, output), (26668.0, 204805.0));
    }
}

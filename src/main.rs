mod advisor;
mod ai;
mod classifier;
mod data;
mod message;
mod model;
mod report_ai;

use ai::{AiService, ConfigUpdate};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{delete, get, post},
};
use chrono::{Duration as ChronoDuration, Utc};
use futures_core::Stream;
use model::{
    ClassifiedEmail, CompanyInfo, ControlRequest, NewEmailPayload, Simulation, SimulationEvent,
    Snapshot, Stats,
};
use serde::{Deserialize, Serialize};
use std::{convert::Infallible, path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    net::TcpListener,
    sync::{Mutex, broadcast},
    time::sleep,
};
use tokio_stream::{StreamExt, wrappers::BroadcastStream};
use tower_http::services::ServeDir;

const MAX_EMAILS: usize = 300;
const MAX_COMPANIES: usize = 12;

#[derive(Clone, Debug)]
struct OutEvent {
    event: String,
    data: String,
}

/// One company's inbox: its own emails, its own numbers, its own simulated traffic.
struct Company {
    id: String,
    name: String,
    profile: &'static data::Profile,
    emails: Vec<ClassifiedEmail>,
    stats: Stats,
    simulation: Simulation,
}

impl Company {
    fn info(&self) -> CompanyInfo {
        CompanyInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            profile: self.profile.key.to_string(),
            industry: self.profile.industry.to_string(),
        }
    }

    fn summary(&self) -> CompanySummary {
        CompanySummary {
            info: self.info(),
            requests: self.stats.total,
            high_priority: self.stats.high_severity,
            needs_review: self.stats.needs_review,
            running: self.simulation.running,
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            company: self.info(),
            emails: self.emails.clone(),
            stats: self.stats.clone(),
            simulation: self.simulation.clone(),
        }
    }

    /// Replace the inbox with `count` rules-classified emails spread over the last couple of hours.
    fn seed(&mut self, count: usize) {
        let now = Utc::now();
        let mut list = Vec::with_capacity(count);
        for i in 0..count {
            let mut raw = data::generate_email(self.profile);
            let offset = ((count - i) as i64) * 90 + (rand::random::<u64>() % 60) as i64;
            raw.received_at = (now - ChronoDuration::seconds(offset)).to_rfc3339();
            list.push(classifier::classify(raw));
        }
        list.sort_by(|a, b| b.received_at.cmp(&a.received_at));
        self.emails = list;
        self.stats = compute_stats(&self.emails);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CompanySummary {
    #[serde(flatten)]
    info: CompanyInfo,
    requests: u64,
    high_priority: u64,
    needs_review: u64,
    running: bool,
}

struct AppState {
    companies: Vec<Company>,
}

impl AppState {
    fn find(&self, id: &str) -> Option<&Company> {
        self.companies.iter().find(|c| c.id == id)
    }

    fn find_mut(&mut self, id: &str) -> Option<&mut Company> {
        self.companies.iter_mut().find(|c| c.id == id)
    }

    fn unique_id(&self, name: &str) -> String {
        let mut base: String = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        while base.contains("--") {
            base = base.replace("--", "-");
        }
        let base = base.trim_matches('-');
        let base = if base.is_empty() { "company" } else { base };
        let mut id = base.to_string();
        let mut n = 2;
        while self.find(&id).is_some() {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }
}

type SharedState = Arc<Mutex<AppState>>;

#[derive(Clone)]
struct Ctx {
    state: SharedState,
    tx: broadcast::Sender<OutEvent>,
    ai: Arc<AiService>,
}

type ApiError = (StatusCode, Json<serde_json::Value>);

fn api_error(status: StatusCode, message: &str) -> ApiError {
    (status, Json(serde_json::json!({ "error": message })))
}

fn no_such_company() -> ApiError {
    api_error(StatusCode::NOT_FOUND, "No such company.")
}

fn compute_stats(emails: &[ClassifiedEmail]) -> Stats {
    let mut stats = Stats::default();
    let mut confidence_sum = 0.0;

    for email in emails {
        stats.total += 1;
        match email.email_type.as_str() {
            "complaints" => stats.by_type.complaints += 1,
            "payments" => stats.by_type.payments += 1,
            "receipts" => stats.by_type.receipts += 1,
            "other" => stats.by_type.other += 1,
            _ => {}
        }
        if email.severity == "high" {
            stats.high_severity += 1;
        }
        if email.refund_status != "none" && email.refund_status != "n/a" {
            stats.refunds += 1;
        }
        if email.review {
            stats.needs_review += 1;
        }
        if email.classified_by != "rules" {
            stats.ai_classified += 1;
        }
        confidence_sum += email.confidence;
    }

    stats.complaints = stats.by_type.complaints;
    stats.payments = stats.by_type.payments;
    stats.receipts = stats.by_type.receipts;
    stats.other = stats.by_type.other;
    if stats.total > 0 {
        stats.avg_confidence = ((confidence_sum / stats.total as f64) * 100.0).round() as u32;
    }
    stats
}

fn send_event(tx: &broadcast::Sender<OutEvent>, event: &str, payload: impl Serialize) {
    if let Ok(data) = serde_json::to_string(&payload) {
        let _ = tx.send(OutEvent {
            event: event.to_string(),
            data,
        });
    }
}

/// Classify one email (rules, then maybe the AI) and add it to the company's inbox.
/// If the company was deleted while the AI was thinking, the email is dropped.
async fn ingest(ctx: &Ctx, company_id: &str, raw: model::IncomingEmail) {
    let classified = ai::classify_email(&ctx.ai, raw).await;
    store_email(ctx, company_id, classified).await;
}

async fn store_email(ctx: &Ctx, company_id: &str, classified: ClassifiedEmail) -> Option<ClassifiedEmail> {
    let payload = {
        let mut state = ctx.state.lock().await;
        let company = state.find_mut(company_id)?;
        company.emails.insert(0, classified.clone());
        company.emails.truncate(MAX_EMAILS);
        company.stats = compute_stats(&company.emails);
        NewEmailPayload {
            company_id: company.id.clone(),
            email: classified.clone(),
            stats: company.stats.clone(),
        }
    };
    send_event(&ctx.tx, "email:new", payload);
    Some(classified)
}

/// One task per email so a slow AI call never delays the others.
fn spawn_ingest(ctx: &Ctx, company_id: &str, profile: &'static data::Profile) {
    let (ctx, id) = (ctx.clone(), company_id.to_string());
    tokio::spawn(async move {
        ingest(&ctx, &id, data::generate_email(profile)).await;
    });
}

async fn run_simulator(ctx: Ctx, company_id: String) {
    loop {
        let snapshot = {
            let state = ctx.state.lock().await;
            state
                .find(&company_id)
                .map(|c| (c.simulation.running, c.simulation.speed, c.profile))
        };
        // The company was deleted: stop its traffic.
        let Some((running, speed, profile)) = snapshot else {
            return;
        };

        if !running {
            sleep(Duration::from_millis(300)).await;
            continue;
        }

        let jitter = 0.75 + rand::random::<f64>() * 0.5;
        let wait_ms = ((2600.0 / speed.max(0.1)) * jitter).max(450.0) as u64;
        sleep(Duration::from_millis(wait_ms)).await;

        let still_running = {
            let state = ctx.state.lock().await;
            state.find(&company_id).map(|c| c.simulation.running)
        };
        if still_running == Some(true) {
            spawn_ingest(&ctx, &company_id, profile);
        }
    }
}

async fn add_company(
    ctx: &Ctx,
    name: &str,
    profile: &'static data::Profile,
    seed: usize,
) -> CompanySummary {
    let summary = {
        let mut state = ctx.state.lock().await;
        let mut company = Company {
            id: state.unique_id(name),
            name: name.to_string(),
            profile,
            emails: Vec::new(),
            stats: Stats::default(),
            simulation: Simulation { running: true, speed: 1.0 },
        };
        company.seed(seed);
        let summary = company.summary();
        state.companies.push(company);
        summary
    };
    tokio::spawn(run_simulator(ctx.clone(), summary.info.id.clone()));
    send_event(&ctx.tx, "company:added", &summary);
    summary
}

async fn list_companies(State(ctx): State<Ctx>) -> Json<Vec<CompanySummary>> {
    let state = ctx.state.lock().await;
    Json(state.companies.iter().map(Company::summary).collect())
}

#[derive(Serialize)]
struct ProfileInfo {
    key: &'static str,
    industry: &'static str,
}

async fn list_profiles() -> Json<Vec<ProfileInfo>> {
    Json(
        data::PROFILES
            .iter()
            .map(|p| ProfileInfo { key: p.key, industry: p.industry })
            .collect(),
    )
}

#[derive(Deserialize)]
struct NewCompany {
    name: String,
    profile: String,
}

async fn create_company(
    State(ctx): State<Ctx>,
    Json(req): Json<NewCompany>,
) -> Result<(StatusCode, Json<CompanySummary>), ApiError> {
    let name = req.name.trim();
    if !(2..=40).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        return Err(api_error(StatusCode::BAD_REQUEST, "The company name must be 2 to 40 characters."));
    }
    let Some(profile) = data::profile(&req.profile) else {
        return Err(api_error(StatusCode::BAD_REQUEST, "Unknown industry profile."));
    };
    {
        let state = ctx.state.lock().await;
        if state.companies.len() >= MAX_COMPANIES {
            return Err(api_error(StatusCode::CONFLICT, "That is the maximum number of companies."));
        }
        if state.companies.iter().any(|c| c.name.eq_ignore_ascii_case(name)) {
            return Err(api_error(StatusCode::CONFLICT, "A company with that name already exists."));
        }
    }
    let summary = add_company(&ctx, name, profile, 60).await;
    Ok((StatusCode::CREATED, Json(summary)))
}

async fn remove_company(
    State(ctx): State<Ctx>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    {
        let mut state = ctx.state.lock().await;
        if state.find(&id).is_none() {
            return Err(no_such_company());
        }
        if state.companies.len() == 1 {
            return Err(api_error(StatusCode::CONFLICT, "The last company cannot be removed."));
        }
        state.companies.retain(|c| c.id != id);
    }
    send_event(&ctx.tx, "company:removed", serde_json::json!({ "id": id }));
    Ok(StatusCode::NO_CONTENT)
}

async fn get_state(
    State(ctx): State<Ctx>,
    Path(id): Path<String>,
) -> Result<Json<Snapshot>, ApiError> {
    let state = ctx.state.lock().await;
    state.find(&id).map(|c| Json(c.snapshot())).ok_or_else(no_such_company)
}

async fn sse_handler(
    State(ctx): State<Ctx>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = ctx.tx.subscribe();
    let stream = BroadcastStream::new(rx).map(|item| match item {
        Ok(ev) => Ok(Event::default().event(ev.event).data(ev.data)),
        Err(_) => Ok(Event::default().comment("stream-lagged")),
    });

    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(12))
            .text("keep-alive"),
    )
}

async fn control(
    State(ctx): State<Ctx>,
    Path(id): Path<String>,
    Json(req): Json<ControlRequest>,
) -> Result<Json<Simulation>, ApiError> {
    let profile = {
        let state = ctx.state.lock().await;
        state.find(&id).ok_or_else(no_such_company)?.profile
    };

    match req.action.as_str() {
        "reset" => {
            let snapshot = {
                let mut state = ctx.state.lock().await;
                let company = state.find_mut(&id).ok_or_else(no_such_company)?;
                company.seed(12);
                company.snapshot()
            };
            send_event(&ctx.tx, "reset", snapshot);
        }
        "burst" => {
            let (ctx, id) = (ctx.clone(), id.clone());
            tokio::spawn(async move {
                for i in 0..5 {
                    if i > 0 {
                        sleep(Duration::from_millis(220)).await;
                    }
                    spawn_ingest(&ctx, &id, profile);
                }
            });
        }
        "pause" | "resume" | "speed" => {
            let mut state = ctx.state.lock().await;
            let company = state.find_mut(&id).ok_or_else(no_such_company)?;
            match req.action.as_str() {
                "pause" => company.simulation.running = false,
                "resume" => company.simulation.running = true,
                "speed" => {
                    if let Some(speed) = req.speed {
                        company.simulation.speed = speed.clamp(0.5, 8.0);
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }

    let sim = {
        let state = ctx.state.lock().await;
        state.find(&id).ok_or_else(no_such_company)?.simulation.clone()
    };
    send_event(
        &ctx.tx,
        "simulation",
        SimulationEvent { company_id: id, running: sim.running, speed: sim.speed },
    );
    Ok(Json(sim))
}

/// Metrics of every other company that has enough data, for the "compared with others" table.
fn peer_metrics(state: &AppState, except: &str) -> Vec<advisor::Metrics> {
    state
        .companies
        .iter()
        .filter(|c| c.id != except && c.emails.len() >= advisor::MIN_SAMPLE)
        .map(|c| advisor::Metrics::of(&c.emails))
        .collect()
}

fn advice_for(state: &AppState, company: &Company, ai: &ai::AiSummary) -> advisor::Advice {
    advisor::advise(&company.info(), &company.emails, ai, &peer_metrics(state, &company.id))
}

async fn get_advice(
    State(ctx): State<Ctx>,
    Path(id): Path<String>,
) -> Result<Json<advisor::Advice>, ApiError> {
    let ai = ctx.ai.summary();
    let state = ctx.state.lock().await;
    let company = state.find(&id).ok_or_else(no_such_company)?;
    Ok(Json(advice_for(&state, company, &ai)))
}

async fn get_report(
    State(ctx): State<Ctx>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let ai = ctx.ai.summary();
    let markdown = {
        let state = ctx.state.lock().await;
        let company = state.find(&id).ok_or_else(no_such_company)?;
        advisor::render_markdown(&advice_for(&state, company, &ai))
    };
    Ok((
        [
            (header::CONTENT_TYPE, "text/markdown; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{id}-report.md\"")),
        ],
        markdown,
    )
        .into_response())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AiReport {
    company: CompanyInfo,
    written_at: String,
    /// The model's text on its own, for the page.
    narrative: String,
    /// The download: the labelled briefing, then the facts it was written from.
    markdown: String,
    model: String,
    model_label: String,
    latency_ms: u64,
    input_tokens: u64,
    output_tokens: u64,
    neurons: f64,
    /// Numbers in the narrative that cannot be found in the facts, for a person to check.
    unverified_numbers: Vec<String>,
}

/// The rule-based report rewritten as a short briefing by the report model (Llama 3.3 70B by default).
/// Only the report's aggregate figures are sent to Cloudflare: no email subject, body, name or address.
async fn post_ai_report(
    State(ctx): State<Ctx>,
    Path(id): Path<String>,
) -> Result<Json<AiReport>, ApiError> {
    let summary = ctx.ai.summary();
    let (company, facts, ready) = {
        let state = ctx.state.lock().await;
        let company = state.find(&id).ok_or_else(no_such_company)?;
        let advice = advice_for(&state, company, &summary);
        (advice.company.clone(), advisor::render_markdown(&advice), advice.ready)
    };
    if !ready {
        return Err(api_error(
            StatusCode::CONFLICT,
            &format!("Not enough data yet: the briefing needs at least {} requests.", advisor::MIN_SAMPLE),
        ));
    }
    let written = ctx
        .ai
        .write(report_ai::SYSTEM_PROMPT, &report_ai::user_prompt(&facts))
        .await
        .map_err(|error| match error {
            ai::WriteError::NotConfigured => api_error(
                StatusCode::CONFLICT,
                "Connect Cloudflare first: add your account id and API token under Rules & AI.",
            ),
            ai::WriteError::Skipped(note) => api_error(StatusCode::TOO_MANY_REQUESTS, &note),
            ai::WriteError::Failed(message) => {
                api_error(StatusCode::BAD_GATEWAY, &format!("The AI could not write the report: {message}."))
            }
        })?;

    let unverified_numbers = report_ai::unverified_numbers(&written.text, &facts);
    let written_at = Utc::now().format("%Y-%m-%d %H:%M UTC").to_string();
    let markdown =
        report_ai::compose(&company.name, &written.model_label, &written_at, &written.text, &unverified_numbers, &facts);
    Ok(Json(AiReport {
        company,
        written_at,
        narrative: written.text,
        markdown,
        model: written.model,
        model_label: written.model_label,
        latency_ms: written.latency_ms,
        input_tokens: written.input_tokens,
        output_tokens: written.output_tokens,
        neurons: written.neurons,
        unverified_numbers,
    }))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MessageResult {
    /// False for a preview: it was routed and explained but not put in the inbox.
    added: bool,
    company: CompanyInfo,
    email: ClassifiedEmail,
    explanation: message::Explanation,
}

/// A message typed into the app: routed like any other email, then explained.
async fn post_message(
    State(ctx): State<Ctx>,
    Path(id): Path<String>,
    Json(req): Json<message::MessageRequest>,
) -> Result<Json<MessageResult>, ApiError> {
    let company = {
        let state = ctx.state.lock().await;
        state.find(&id).ok_or_else(no_such_company)?.info()
    };
    let incoming = message::to_incoming(&req).map_err(|reason| api_error(StatusCode::BAD_REQUEST, &reason))?;
    let email = ai::classify_email(&ctx.ai, incoming).await;
    let added = !req.preview;
    if added && store_email(&ctx, &id, email.clone()).await.is_none() {
        // The company was removed while the AI was thinking.
        return Err(no_such_company());
    }
    let explanation = message::explain(&email);
    Ok(Json(MessageResult { added, company, email, explanation }))
}

#[derive(Serialize)]
struct TopSuggestion {
    id: String,
    title: String,
    priority: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OverviewRow {
    company: CompanySummary,
    ready: bool,
    summary: advisor::Summary,
    top_suggestions: Vec<TopSuggestion>,
}

async fn get_overview(State(ctx): State<Ctx>) -> Json<Vec<OverviewRow>> {
    let ai = ctx.ai.summary();
    let state = ctx.state.lock().await;
    Json(
        state
            .companies
            .iter()
            .map(|company| {
                let advice = advice_for(&state, company, &ai);
                OverviewRow {
                    company: company.summary(),
                    ready: advice.ready,
                    summary: advice.summary,
                    top_suggestions: advice
                        .suggestions
                        .iter()
                        .take(3)
                        .map(|s| TopSuggestion { id: s.id.clone(), title: s.title.clone(), priority: s.priority })
                        .collect(),
                }
            })
            .collect(),
    )
}

async fn get_ai(State(ctx): State<Ctx>) -> Json<ai::AiStatus> {
    Json(ctx.ai.status())
}

async fn set_ai(
    State(ctx): State<Ctx>,
    Json(req): Json<ConfigUpdate>,
) -> Result<Json<ai::AiStatus>, ApiError> {
    ctx.ai
        .update(req)
        .map(Json)
        .map_err(|error| api_error(StatusCode::BAD_REQUEST, &error))
}

async fn test_ai(State(ctx): State<Ctx>) -> Json<ai::TestResult> {
    Json(ctx.ai.test().await)
}

async fn get_rules() -> Json<classifier::RulesInfo> {
    Json(classifier::rules_info())
}

#[tokio::main]
async fn main() {
    let ai = Arc::new(AiService::from_env());
    {
        let status = ai.status();
        println!(
            "Cloudflare Workers AI: {} · model {} · mode {:?}",
            if status.configured { "credentials set" } else { "not configured (rules only)" },
            status.model,
            status.mode
        );
    }

    let (tx, _rx) = broadcast::channel::<OutEvent>(1024);
    let ctx = Ctx {
        state: Arc::new(Mutex::new(AppState { companies: Vec::new() })),
        tx,
        ai,
    };

    for (name, profile) in [
        ("Acme Commerce", "ecommerce"),
        ("FreshBasket", "grocery"),
        ("PayNest", "fintech"),
        ("Lumen Learning", "saas"),
    ] {
        let profile = data::profile(profile).expect("built-in profile");
        add_company(&ctx, name, profile, 80).await;
    }

    let public_dir = find_public_dir(
        |key| std::env::var(key).ok(),
        std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from)),
        std::env::current_dir().ok(),
    );

    let app = Router::new()
        .route("/api/companies", get(list_companies).post(create_company))
        .route("/api/profiles", get(list_profiles))
        .route("/api/companies/{id}", delete(remove_company))
        .route("/api/companies/{id}/state", get(get_state))
        .route("/api/companies/{id}/control", post(control))
        .route("/api/companies/{id}/advice", get(get_advice))
        .route("/api/companies/{id}/report.md", get(get_report))
        .route("/api/companies/{id}/report/ai", post(post_ai_report))
        .route("/api/companies/{id}/messages", post(post_message))
        .route("/api/overview", get(get_overview))
        .route("/api/events", get(sse_handler))
        .route("/api/ai", get(get_ai))
        .route("/api/ai/config", post(set_ai))
        .route("/api/ai/test", post(test_ai))
        .route("/api/rules", get(get_rules))
        .fallback_service(ServeDir::new(public_dir))
        .with_state(ctx);

    let port = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(4000);

    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let listener = match TcpListener::bind((host.as_str(), port)).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("Cannot listen on {host}:{port}: {error}. Is another copy already running? Set PORT=<number> to use another port.");
            std::process::exit(1);
        }
    };
    println!("Inbox Triage running at http://localhost:{port} (bound to {host})");
    if let Err(error) = axum::serve(listener, app).await {
        eprintln!("The server stopped: {error}");
        std::process::exit(1);
    }
}

/// Where the web page files are. `PUBLIC_DIR` wins; then a `public` folder next to the program, then one in the
/// current folder (so a downloaded package runs from anywhere); finally the source tree the program was built from,
/// which is what `cargo run` uses.
fn find_public_dir(env: impl Fn(&str) -> Option<String>, exe_dir: Option<PathBuf>, cwd: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = env("PUBLIC_DIR").filter(|d| !d.trim().is_empty()) {
        return PathBuf::from(dir);
    }
    [exe_dir, cwd]
        .into_iter()
        .flatten()
        .map(|base| base.join("public"))
        .find(|dir| dir.join("index.html").is_file())
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("public"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with(names: &[&str]) -> AppState {
        let mut state = AppState { companies: Vec::new() };
        for name in names {
            let id = state.unique_id(name);
            state.companies.push(Company {
                id,
                name: name.to_string(),
                profile: data::default_profile(),
                emails: Vec::new(),
                stats: Stats::default(),
                simulation: Simulation { running: true, speed: 1.0 },
            });
        }
        state
    }

    #[test]
    fn company_ids_are_url_safe_and_unique() {
        let state = state_with(&["Acme Commerce", "Acme  Commerce!", "Fresh/Basket", "!!!"]);
        let ids: Vec<&str> = state.companies.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["acme-commerce", "acme-commerce-2", "fresh-basket", "company"]);
    }

    #[test]
    fn seeding_fills_the_inbox_with_that_companys_kind_of_mail() {
        let mut company = state_with(&["Grocer"]).companies.remove(0);
        company.profile = data::profile("grocery").unwrap();
        company.seed(120);
        assert_eq!(company.emails.len(), 120);
        assert_eq!(company.stats.total, 120);
        assert!(company.emails.windows(2).all(|w| w[0].received_at >= w[1].received_at), "newest first");
        assert!(company.stats.complaints > company.stats.payments, "{:?}", company.stats);
    }

    #[test]
    fn peers_only_include_other_companies_with_enough_data() {
        let mut state = state_with(&["A", "B", "C"]);
        for company in &mut state.companies[..2] {
            company.seed(advisor::MIN_SAMPLE);
        }
        // C has no mail: it is not a peer, and A's only peer is B.
        assert_eq!(peer_metrics(&state, "a").len(), 1);
        assert_eq!(peer_metrics(&state, "c").len(), 2);
    }

    #[test]
    fn the_web_folder_is_found_next_to_the_program_or_in_the_current_folder() {
        let root = std::env::temp_dir().join(format!("inbox-triage-public-{}", std::process::id()));
        let (exe, cwd) = (root.join("exe"), root.join("cwd"));
        for base in [&exe, &cwd] {
            std::fs::create_dir_all(base.join("public")).unwrap();
            std::fs::write(base.join("public").join("index.html"), "<html></html>").unwrap();
        }
        let none = |_: &str| None;

        // Next to the program wins over the current folder.
        assert_eq!(find_public_dir(none, Some(exe.clone()), Some(cwd.clone())), exe.join("public"));
        // No `public` next to the program: the current folder is used.
        assert_eq!(find_public_dir(none, Some(root.join("missing")), Some(cwd.clone())), cwd.join("public"));
        // PUBLIC_DIR beats both; an empty value is ignored.
        let custom = |key: &str| (key == "PUBLIC_DIR").then(|| "somewhere/else".to_string());
        assert_eq!(find_public_dir(custom, Some(exe.clone()), Some(cwd.clone())), PathBuf::from("somewhere/else"));
        let empty = |key: &str| (key == "PUBLIC_DIR").then(|| "  ".to_string());
        assert_eq!(find_public_dir(empty, Some(exe.clone()), None), exe.join("public"));
        // Nothing found: the source tree, so `cargo run` keeps working.
        assert!(find_public_dir(none, None, None).join("index.html").is_file());

        std::fs::remove_dir_all(&root).unwrap();
    }

    fn ctx_with(names: &[&str]) -> Ctx {
        let (tx, _rx) = broadcast::channel::<OutEvent>(16);
        Ctx {
            state: Arc::new(Mutex::new(state_with(names))),
            tx,
            ai: Arc::new(AiService::offline()),
        }
    }

    fn typed(message: &str, preview: bool) -> Json<message::MessageRequest> {
        Json(message::MessageRequest { message: message.to_string(), preview, ..Default::default() })
    }

    #[tokio::test]
    async fn a_typed_message_is_routed_stored_and_announced() {
        let ctx = ctx_with(&["Acme", "Other Co"]);
        let mut events = ctx.tx.subscribe();
        let Json(result) = post_message(State(ctx.clone()), Path("acme".into()), typed("I was charged twice for ORD-100200, please refund immediately.", false))
            .await
            .expect("accepted");

        assert!(result.added);
        assert_eq!((result.email.email_type.as_str(), result.email.category.as_str()), ("payments", "double_charge"));
        assert_eq!(result.explanation.headline, "Payments › Duplicate charge");
        assert_eq!(result.company.id, "acme");

        let state = ctx.state.lock().await;
        let acme = state.find("acme").unwrap();
        assert_eq!((acme.emails.len(), acme.emails[0].id.as_str()), (1, result.email.id.as_str()));
        assert_eq!((acme.stats.total, acme.stats.payments), (1, 1));
        assert!(state.find("other-co").unwrap().emails.is_empty(), "another company's inbox is untouched");

        let event = events.try_recv().expect("an email:new event");
        assert_eq!(event.event, "email:new");
        let payload: serde_json::Value = serde_json::from_str(&event.data).unwrap();
        assert_eq!(payload["companyId"], "acme");
        assert_eq!(payload["email"]["id"], result.email.id.as_str());
    }

    #[tokio::test]
    async fn a_preview_explains_without_touching_the_inbox() {
        let ctx = ctx_with(&["Acme"]);
        let mut events = ctx.tx.subscribe();
        let Json(result) = post_message(State(ctx.clone()), Path("acme".into()), typed("Please send the GST invoice for ORD-555555.", true))
            .await
            .expect("accepted");
        assert!(!result.added);
        assert_eq!(result.email.email_type, "receipts");
        assert!(ctx.state.lock().await.find("acme").unwrap().emails.is_empty());
        assert!(events.try_recv().is_err(), "no event for a preview");
    }

    #[tokio::test]
    async fn bad_messages_and_unknown_companies_are_rejected() {
        let ctx = ctx_with(&["Acme"]);
        let (status, Json(body)) = post_message(State(ctx.clone()), Path("acme".into()), typed("  ", false)).await.unwrap_err();
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body["error"].as_str().unwrap().starts_with("Type a message"));
        let (status, _) = post_message(State(ctx.clone()), Path("nope".into()), typed("Where is my order?", false)).await.unwrap_err();
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(ctx.state.lock().await.find("acme").unwrap().emails.is_empty());
    }

    #[tokio::test]
    async fn the_ai_report_needs_enough_data_and_a_connected_ai() {
        let ctx = ctx_with(&["Acme"]);
        let (status, _) = post_ai_report(State(ctx.clone()), Path("nope".into())).await.unwrap_err();
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (status, Json(body)) = post_ai_report(State(ctx.clone()), Path("acme".into())).await.unwrap_err();
        assert_eq!(status, StatusCode::CONFLICT);
        assert!(body["error"].as_str().unwrap().contains("at least 20 requests"));

        ctx.state.lock().await.companies[0].seed(30);
        let (status, Json(body)) = post_ai_report(State(ctx.clone()), Path("acme".into())).await.unwrap_err();
        assert_eq!(status, StatusCode::CONFLICT);
        assert!(body["error"].as_str().unwrap().starts_with("Connect Cloudflare first"));
    }

    #[tokio::test]
    async fn the_ai_report_sends_only_figures_and_flags_numbers_it_cannot_find() {
        use axum::routing::post as post_route;
        use std::sync::Mutex as StdMutex;

        let sent = Arc::new(StdMutex::new(Vec::<serde_json::Value>::new()));
        let recorder = sent.clone();
        let app = Router::new().route(
            "/client/v4/accounts/{account}/ai/run/{*model}",
            post_route(move |Json(body): Json<serde_json::Value>| {
                let recorder = recorder.clone();
                async move {
                    recorder.lock().unwrap().push(body);
                    Json(serde_json::json!({
                        "success": true,
                        "result": {
                            "response": "## Bottom line\nRefunds are 8123% of mail. Fix it.",
                            "usage": { "prompt_tokens": 2000, "completion_tokens": 700 }
                        }
                    }))
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/client/v4", listener.local_addr().unwrap());
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let mut ctx = ctx_with(&["Acme"]);
        ctx.ai = Arc::new(AiService::connected_to(base));
        {
            let mut state = ctx.state.lock().await;
            state.companies[0].seed(30);
            // A subject that must never leave the machine.
            state.companies[0].emails[0].subject = "Private subject ZZ-SECRET-SUBJECT".to_string();
            state.companies[0].emails[0].body = "Private body ZZ-SECRET-BODY".to_string();
        }

        let Json(report) = post_ai_report(State(ctx.clone()), Path("acme".into())).await.expect("written");
        assert_eq!(report.model, ai::DEFAULT_REPORT_MODEL);
        assert_eq!(report.model_label, "Llama 3.3 70B (fast)");
        assert_eq!((report.input_tokens, report.output_tokens), (2000, 700));
        assert!((report.neurons - (2000.0 * 26668.0 + 700.0 * 204805.0) / 1e6).abs() < 1e-6);
        assert_eq!(report.unverified_numbers, ["8123%"]);
        assert!(report.markdown.starts_with("# Acme: AI-written briefing"));
        assert!(report.markdown.contains("Check these figures") && report.markdown.contains("## Acme: triage report and suggestions"));

        let requests = sent.lock().unwrap();
        assert_eq!(requests.len(), 1);
        let text = requests[0].to_string();
        assert!(!text.contains("ZZ-SECRET"), "no email text may be sent");
        assert!(text.contains("FACTS") && text.contains("## Bottom line"));
        assert_eq!(requests[0]["max_tokens"], 900);
    }
}

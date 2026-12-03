use crate::ai::AiOutcome;
use crate::model::{ClassifiedEmail, IncomingEmail};
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

/// Minimum keyword evidence before an email is routed to a real lane.
/// A single weak word ("return", "issue") is not enough; those go to `other`.
pub const MIN_EVIDENCE: i32 = 2;

/// Below this confidence an email is flagged for human review.
pub const REVIEW_THRESHOLD: f64 = 0.78;

/// An AI "urgent" probability at or above this forces high priority.
const URGENT_THRESHOLD: f64 = 0.6;

static COMPLAINT_PATTERNS: LazyLock<Vec<(Regex, i32)>> = LazyLock::new(|| {
    vec![
        (
            Regex::new(r"(?i)\b(complaint|complain|unacceptable|frustrat\w*|angry|disappoint\w*|escalat\w*|urgent|poor|rude|terrible|worst|legal|lawyer|consumer court)\b").unwrap(),
            3,
        ),
        (
            Regex::new(r"(?i)\b(not received|haven'?t received|hasn'?t arrived|didn'?t arrive|not arrived|delay(?:ed)?|(?:arrived|delivered|came|is|was|are|were) (?:very |too |so |really )?late|missing|damaged|broken|defective|cracked|wrong (?:item|product|size)|never (?:arrived|received)|no refund|refund not|refund still|not been refunded|overcharg\w*|can'?t log ?in(?:to)?|unable to log ?in|unable to access|(?:otp|password)[^.]{0,40}\b(?:not|never|isn'?t|aren'?t|didn'?t|doesn'?t)|cancel\w*|return request|quality issue|stopped working)\b").unwrap(),
            3,
        ),
        (
            Regex::new(r"(?i)\b(issue|problem|wrong|error|return|replace)\b").unwrap(),
            1,
        ),
    ]
});

static PAYMENT_PATTERNS: LazyLock<Vec<(Regex, i32)>> = LazyLock::new(|| {
    vec![
        (
            Regex::new(r"(?i)\b(payment|transaction|txn|gateway|upi|card|net ?banking|wallet|cod|cash on delivery|settlement|chargeback|debited|credited|charge)\b").unwrap(),
            2,
        ),
        (
            Regex::new(r"(?i)\b(payment failed|failed payment|amount debited|debited twice|pending payment|payment stuck|payment successful|paid but|refund processed|refund reference|double[- ]charg\w*|charged (?:twice|two times)|duplicate charges?|duplicate payment|collected twice|duplicate|transaction id|txn id|chargeback|dispute|fraud)\b").unwrap(),
            3,
        ),
        (
            Regex::new(r"(?i)\b(chargeback|dispute|fraud)\b").unwrap(),
            3,
        ),
    ]
});

static RECEIPT_PATTERNS: LazyLock<Vec<(Regex, i32)>> = LazyLock::new(|| {
    vec![
        (
            Regex::new(r"(?i)\b(invoice|receipt|gst|gstin|tax invoice|bill|billing document|purchase proof|e-?invoice)\b").unwrap(),
            3,
        ),
        (
            Regex::new(r"(?i)\b(share|send|issue|download|duplicate|copy|correct|update)\b[^.]{0,40}\b(invoice|receipt|bill)\b").unwrap(),
            2,
        ),
    ]
});

static HIGH_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(urgent|immediately|escalat\w*|angry|fraud|chargeback|legal|consumer court)\b").unwrap()
});

static NEGATIVE_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(angry|frustrat\w*|disappoint\w*|poor|unacceptable|rude|worst|terrible|broken|damaged|failed|stuck|duplicate|not received|missing|charged twice|double[- ]charg\w*|overcharg\w*|chargeback|fraud|stopped working|never (?:arrived|received))\b").unwrap()
});

static POSITIVE_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(thanks?|thank you|happy|great|appreciate|love)\b").unwrap()
});

/// Product names that contain a trigger word ("noise-cancelling headphones").
static PRODUCT_NOISE_CANCEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bnoise[- ]cancel\w*").unwrap());

/// "do not cancel", "don't want to cancel", "never cancel". Only the base verb
/// is negated, so "was not cancelled" stays a complaint about a failed cancellation.
static NEGATED_CANCEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:do not|don'?t|dont|never|no need to|not)\s+(?:(?:want|wish|intend) to\s+)?cancel\b").unwrap()
});

/// One category rule: the first rule (in list order) whose regex matches wins.
/// All patterns use `\b` so "footprint" never matches "otp" and "relationship" never matches "ship".
/// `hint` is the single human description of the category: it is shown in the Rules view
/// and sent to the AI model as the option description.
pub struct Rule {
    pub key: &'static str,
    pub label: &'static str,
    pub order: u32,
    pub hint: &'static str,
    re: Regex,
}

fn rule(key: &'static str, label: &'static str, order: u32, hint: &'static str, pattern: &str) -> Rule {
    Rule {
        key,
        label,
        order,
        hint,
        re: Regex::new(pattern).unwrap(),
    }
}

fn first_rule<'a>(rules: &'a [Rule], text: &str) -> Option<&'a Rule> {
    rules.iter().find(|r| r.re.is_match(text))
}

// Order matters: specific intent first, incidental context (delivery words) last.
static COMPLAINT_RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    vec![
        rule("account", "Account access", 7,
            "Cannot log in, forgot a password, or the OTP never arrives.",
            r"(?i)\b(?:log ?in(?:to|s)?|logg?ing in|sign(?:ing)? ?in|password|otp|locked out|access (?:my|the|our) account)\b"),
        rule("cancellation", "Cancellation", 9,
            "Wants an order cancelled, or a cancellation did not go through.",
            r"(?i)\bcancel(?:l?ed|l?ing|lations?|s)?\b"),
        rule("damaged", "Damaged item", 4,
            "The item arrived damaged, broken or crushed.",
            r"(?i)\b(?:damaged|broken|cracked|crushed|dented|shattered)\b"),
        rule("wrong_item", "Wrong item", 5,
            "Received a different item, size or colour than ordered.",
            r"(?i)\b(?:wrong (?:item|product|size|colou?r|order)|different (?:product|item)|incorrect (?:item|product|size)|not what i ordered)\b"),
        rule("billing", "Billing & charges", 3,
            "Overcharged or a billing error on an order.",
            r"(?i)\b(?:charged twice|double[- ]charg\w*|duplicate charges?|overcharg\w*|overbilled|billing (?:error|issue|problem|mistake|dispute)|card statement)\b"),
        rule("refund", "Refunds & returns", 2,
            "A refund or return that has not been completed.",
            r"(?i)\b(?:refunds?|refunded|refunding|returned|returning|return request)\b"),
        rule("quality", "Product quality", 6,
            "The product stopped working, is faulty, or needs a warranty claim.",
            r"(?i)\b(?:quality|stopped working|not working|doesn'?t work|defective|faulty|malfunction\w*|warranty)\b"),
        rule("delivery", "Delivery & shipping", 1,
            "The order is late, missing, lost or cannot be tracked.",
            r"(?i)\b(?:deliver\w*|arriv\w*|ship(?:ped|ping|ments?)?|track(?:ing)?|parcel|courier|missing|delayed?|not received|haven'?t received|never received)\b"),
        rule("service", "Staff & service", 8,
            "Rude staff, or a store visit or support contact that went badly.",
            r"(?i)\b(?:staff|rude|manager|store|support|salesperson|cashier|customer (?:care|service))\b"),
    ]
});

const COMPLAINT_FALLBACK: (&str, &str, u32, &str) =
    ("other", "Other query", 10, "A complaint that fits none of the categories above.");

static PAYMENT_RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    vec![
        rule("double_charge", "Duplicate charge", 0,
            "Charged or collected twice for the same order.",
            r"(?i)\b(?:twice|two times|duplicate|double[- ]charg\w*)\b"),
        rule("chargeback", "Chargeback", 0,
            "A chargeback or dispute was filed with the bank.",
            r"(?i)\b(?:chargebacks?|disputes?|disputed)\b"),
        rule("failed", "Payment failed", 0,
            "A payment failed or was declined.",
            r"(?i)\b(?:failed|fails?|failure|declined)\b"),
        rule("pending", "Payment pending", 0,
            "A payment is stuck, pending or not reflected on the order.",
            r"(?i)\b(?:pending|stuck|not reflected|unpaid)\b"),
        rule("refund", "Refund status", 0,
            "Asking for the status or reference of a refund.",
            r"(?i)\brefund\w*\b"),
        rule("confirmation", "Payment confirmation", 0,
            "Wants confirmation that a payment went through.",
            r"(?i)\b(?:confirm\w*|successful(?:ly)?|success|verif(?:y|ied))\b"),
    ]
});

const PAYMENT_FALLBACK: (&str, &str, u32, &str) =
    ("other", "Other payment", 0, "A payment question that fits none of the categories above.");

// invoice_correction is "a fixing word AND a document word, in any order".
static RECEIPT_RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    vec![
        rule("invoice_correction", "Invoice correction", 0,
            "The GSTIN, name or amount on an invoice is wrong and must be corrected.",
            r"(?is)\b(?:wrong|incorrect|correct\w*|updated?)\b.*\b(?:gst|gstin|invoice)\b|\b(?:gst|gstin|invoice)\b.*\b(?:wrong|incorrect|correct\w*|updated?)\b"),
        rule("duplicate", "Duplicate receipt", 0,
            "Received a duplicate or conflicting copy of a receipt.",
            r"(?i)\b(?:duplicate|two copies)\b"),
        rule("refund_receipt", "Refund receipt", 0,
            "Needs a receipt or proof for a refund.",
            r"(?i)\brefund\w*\b"),
        rule("invoice_request", "GST invoice", 0,
            "Needs a GST invoice or bill for an order.",
            r"(?i)\b(?:invoices?|bills?)\b"),
        rule("payment_receipt", "Payment receipt", 0,
            "Needs a receipt or proof of payment.",
            r"(?i)\b(?:receipts?|payment proof)\b"),
    ]
});

const RECEIPT_FALLBACK: (&str, &str, u32, &str) =
    ("other", "Other receipt", 0, "A document request that fits none of the categories above.");

const OTHER_CATEGORY: (&str, &str, u32, &str) = (
    "unclassified",
    "Unclassified",
    0,
    "Thanks, product questions, store hours and anything else that is not a complaint, a payment issue or a document request.",
);

const LANES: [&str; 4] = ["complaints", "payments", "receipts", "other"];

pub fn type_label(email_type: &str) -> &'static str {
    match email_type {
        "complaints" => "Complaints",
        "payments" => "Payments",
        "receipts" => "Receipts",
        _ => "Other",
    }
}

pub fn lane_static(lane: &str) -> Option<&'static str> {
    LANES.iter().copied().find(|l| *l == lane)
}

fn lane_rules(lane: &str) -> Option<(&'static [Rule], (&'static str, &'static str, u32, &'static str))> {
    match lane {
        "complaints" => Some((&COMPLAINT_RULES, COMPLAINT_FALLBACK)),
        "payments" => Some((&PAYMENT_RULES, PAYMENT_FALLBACK)),
        "receipts" => Some((&RECEIPT_RULES, RECEIPT_FALLBACK)),
        _ => None,
    }
}

/// (key, label, order, hint) of one category in a lane, or None when the key is unknown.
pub fn category_entry(lane: &str, key: &str) -> Option<(&'static str, &'static str, u32, &'static str)> {
    if lane == "other" {
        return (key == OTHER_CATEGORY.0).then_some(OTHER_CATEGORY);
    }
    let (rules, fallback) = lane_rules(lane)?;
    rules
        .iter()
        .find(|r| r.key == key)
        .map(|r| (r.key, r.label, r.order, r.hint))
        .or_else(|| (key == fallback.0).then_some(fallback))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryInfo {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub pattern: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaneInfo {
    #[serde(rename = "type")]
    pub lane_type: &'static str,
    pub label: &'static str,
    pub categories: Vec<CategoryInfo>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RulesInfo {
    pub min_evidence: i32,
    pub review_threshold: f64,
    pub lanes: Vec<LaneInfo>,
}

/// Categories of a lane in matching order, fallback last. Used by the Rules view and by the AI prompt.
pub fn lane_categories(lane: &str) -> Vec<CategoryInfo> {
    if lane == "other" {
        return vec![CategoryInfo {
            key: OTHER_CATEGORY.0,
            label: OTHER_CATEGORY.1,
            hint: OTHER_CATEGORY.3,
            pattern: String::new(),
        }];
    }
    let Some((rules, fallback)) = lane_rules(lane) else {
        return Vec::new();
    };
    let mut out: Vec<CategoryInfo> = rules
        .iter()
        .map(|r| CategoryInfo {
            key: r.key,
            label: r.label,
            hint: r.hint,
            pattern: r.re.as_str().to_string(),
        })
        .collect();
    out.push(CategoryInfo {
        key: fallback.0,
        label: fallback.1,
        hint: fallback.3,
        pattern: String::new(),
    });
    out
}

pub fn rules_info() -> RulesInfo {
    RulesInfo {
        min_evidence: MIN_EVIDENCE,
        review_threshold: REVIEW_THRESHOLD,
        lanes: LANES
            .iter()
            .map(|lane| LaneInfo {
                lane_type: lane,
                label: type_label(lane),
                categories: lane_categories(lane),
            })
            .collect(),
    }
}

/// Remove phrases that look like signals but are not (product names, negated cancels).
fn normalize(text: &str) -> String {
    let no_product = PRODUCT_NOISE_CANCEL.replace_all(text, "noise reduction");
    NEGATED_CANCEL.replace_all(&no_product, " ").into_owned()
}

fn score(patterns: &[(Regex, i32)], text: &str) -> i32 {
    patterns
        .iter()
        .filter(|(re, _)| re.is_match(text))
        .map(|(_, weight)| *weight)
        .sum()
}

fn aov_bucket(amount: u64) -> (&'static str, &'static str, u32) {
    if amount < 500 {
        ("aov-1", "Under ₹500", 1)
    } else if amount < 2000 {
        ("aov-2", "₹500–2,000", 2)
    } else if amount < 5000 {
        ("aov-3", "₹2,000–5,000", 3)
    } else if amount < 10000 {
        ("aov-4", "₹5,000–10,000", 4)
    } else {
        ("aov-5", "₹10,000+", 5)
    }
}

fn ltv_segment(ltv: u64) -> (&'static str, &'static str) {
    if ltv < 5000 {
        ("new", "New")
    } else if ltv < 25000 {
        ("repeat", "Repeat")
    } else if ltv < 75000 {
        ("loyal", "Loyal")
    } else {
        ("vip", "VIP")
    }
}

fn refund_label(status: &str) -> &'static str {
    match status {
        "pending" => "Refund pending",
        "processed" => "Refund processed",
        "requested" => "Refund requested",
        "full" => "Full refund",
        "partial" => "Partial refund",
        _ => "No refund",
    }
}

fn summarize(body: &str) -> String {
    let one = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = one
        .trim_start_matches("Hi team, ")
        .trim_start_matches("Hello, ")
        .trim_start_matches("Hi, ");
    let mut out = cleaned.to_string();
    if out.chars().count() > 168 {
        out = out.chars().take(165).collect::<String>();
        out.push('…');
    }
    out
}

fn push_tag(tags: &mut Vec<String>, tag: &str) {
    if !tags.iter().any(|t| t == tag) {
        tags.push(tag.to_string());
    }
}

/// What the keyword rules concluded, before any AI opinion.
pub struct RulesOutcome {
    pub email_type: &'static str,
    pub category_key: &'static str,
    /// Lower-cased, normalized subject + body (used again for severity).
    pub text: String,
    pub sentiment: &'static str,
    pub confidence: f64,
    pub review: bool,
}

pub fn analyze(incoming: &IncomingEmail) -> RulesOutcome {
    let text = normalize(&format!("{} {}", incoming.subject, incoming.body).to_lowercase());
    let complaint_score = score(&COMPLAINT_PATTERNS, &text);
    let payment_score = score(&PAYMENT_PATTERNS, &text);
    let receipt_score = score(&RECEIPT_PATTERNS, &text);

    // No lane is chosen without real evidence: unmatched mail goes to `other`
    // instead of being forced into Complaints.
    let (email_type, top, second) =
        if receipt_score >= 3 && receipt_score >= payment_score && receipt_score >= complaint_score {
            let mut scores = [complaint_score, payment_score];
            scores.sort_unstable();
            ("receipts", receipt_score, scores[1])
        } else if complaint_score >= MIN_EVIDENCE && complaint_score >= payment_score {
            let mut scores = [payment_score, receipt_score];
            scores.sort_unstable();
            ("complaints", complaint_score, scores[1])
        } else if payment_score >= MIN_EVIDENCE {
            let mut scores = [complaint_score, receipt_score];
            scores.sort_unstable();
            ("payments", payment_score, scores[1])
        } else {
            ("other", 0, 0)
        };

    let category_key = match email_type {
        "complaints" => first_rule(&COMPLAINT_RULES, &text).map_or(COMPLAINT_FALLBACK.0, |r| r.key),
        "payments" => first_rule(&PAYMENT_RULES, &text).map_or(PAYMENT_FALLBACK.0, |r| r.key),
        "receipts" => first_rule(&RECEIPT_RULES, &text).map_or(RECEIPT_FALLBACK.0, |r| r.key),
        _ => OTHER_CATEGORY.0,
    };

    // Sentiment is read from the words, not from the lane: a thank-you note is not a complaint.
    let sentiment = if NEGATIVE_PATTERN.is_match(&text) || (email_type == "complaints" && top >= 3) {
        "negative"
    } else if POSITIVE_PATTERN.is_match(&text) {
        "positive"
    } else {
        "neutral"
    };

    // Unclassified mail always goes to a human; its confidence is fixed, not derived.
    let (confidence, review) = if email_type == "other" {
        (0.55, true)
    } else {
        let margin = (top - second).max(0) as f64;
        let jitter = ((incoming.id.bytes().map(|b| b as u32).sum::<u32>() % 100) as f64 / 100.0)
            * 0.04
            - 0.02;
        let c = (0.72 + (top.min(20) as f64) * 0.015 + margin.min(20.0) * 0.01 + jitter)
            .clamp(0.61, 0.99);
        (c, c < REVIEW_THRESHOLD)
    };

    RulesOutcome {
        email_type,
        category_key,
        text,
        sentiment,
        confidence,
        review,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Rules,
    Both,
    Ai,
}

impl Source {
    fn as_str(self) -> &'static str {
        match self {
            Source::Rules => "rules",
            Source::Both => "rules+ai",
            Source::Ai => "ai",
        }
    }
}

/// How the AI opinion (if any) was used; drives the usage counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeKind {
    NotAsked,
    Skipped,
    Failed,
    Confirmed,
    Overridden,
    Unsure,
}

/// The final lane/category/sentiment/confidence after merging rules and AI.
pub struct Decision {
    pub email_type: &'static str,
    pub category_key: &'static str,
    pub sentiment: &'static str,
    pub confidence: f64,
    pub review: bool,
    pub urgent: bool,
    pub source: Source,
    pub ai_model: Option<String>,
    pub ai_confidence: Option<f64>,
    pub ai_note: Option<String>,
    pub kind: MergeKind,
}

fn pct(value: f64) -> u32 {
    (value * 100.0).round() as u32
}

fn route_name(email_type: &str, category_key: &str) -> String {
    match category_entry(email_type, category_key) {
        Some((_, label, _, _)) if email_type != "other" => {
            format!("{} · {}", type_label(email_type), label)
        }
        _ => type_label(email_type).to_string(),
    }
}

fn from_rules(rules: &RulesOutcome, kind: MergeKind, note: Option<String>) -> Decision {
    Decision {
        email_type: rules.email_type,
        category_key: rules.category_key,
        sentiment: rules.sentiment,
        confidence: rules.confidence,
        review: rules.review,
        urgent: false,
        source: Source::Rules,
        ai_model: None,
        ai_confidence: None,
        ai_note: note,
        kind,
    }
}

/// Combine the rules' answer with the AI outcome.
/// The AI is only accepted when it is confident enough AND either the rules had no answer (`other`),
/// agree with it, or were less confident than it is.
pub fn merge(rules: &RulesOutcome, ai: &AiOutcome, min_confidence: f64) -> Decision {
    let verdict = match ai {
        AiOutcome::None => return from_rules(rules, MergeKind::NotAsked, None),
        AiOutcome::Skipped(note) => return from_rules(rules, MergeKind::Skipped, Some(note.clone())),
        AiOutcome::Failed(message) => {
            return from_rules(
                rules,
                MergeKind::Failed,
                Some(format!("Cloudflare error: {message} — kept the rules result")),
            )
        }
        AiOutcome::Verdict(verdict) => verdict,
    };

    let resolved = lane_static(&verdict.lane).and_then(|lane| {
        category_entry(lane, &verdict.topic).map(|(key, ..)| (lane, key))
    });
    let sentiment = match verdict.sentiment.as_str() {
        "negative" => Some("negative"),
        "positive" => Some("positive"),
        "neutral" => Some("neutral"),
        _ => None,
    };
    let (Some((lane, topic)), Some(sentiment)) = (resolved, sentiment) else {
        return from_rules(
            rules,
            MergeKind::Failed,
            Some("Cloudflare error: unexpected answer — kept the rules result".to_string()),
        );
    };

    let ai_conf = verdict.confidence;
    let ai_pct = pct(ai_conf);
    let urgent = verdict.urgent >= URGENT_THRESHOLD;
    let agrees = lane == rules.email_type && (lane == "other" || topic == rules.category_key);

    let annotate = |mut decision: Decision, note: String| {
        decision.ai_model = Some(verdict.model.clone());
        decision.ai_confidence = Some(ai_conf);
        decision.ai_note = Some(note);
        decision
    };

    if ai_conf < min_confidence {
        return annotate(
            from_rules(rules, MergeKind::Unsure, None),
            format!("Cloudflare unsure ({ai_pct}%) — kept the rules result"),
        );
    }

    if agrees {
        let confidence = rules.confidence.max(ai_conf);
        let mut decision = from_rules(rules, MergeKind::Confirmed, None);
        decision.source = Source::Both;
        decision.confidence = confidence;
        decision.review = confidence < REVIEW_THRESHOLD;
        decision.urgent = urgent;
        return annotate(decision, format!("Cloudflare agreed with the rules ({ai_pct}%)"));
    }

    if rules.email_type == "other" || ai_conf > rules.confidence {
        let note = format!(
            "Cloudflare moved this from {} to {} ({ai_pct}%)",
            route_name(rules.email_type, rules.category_key),
            route_name(lane, topic)
        );
        let decision = Decision {
            email_type: lane,
            category_key: topic,
            sentiment,
            confidence: ai_conf,
            review: ai_conf < REVIEW_THRESHOLD,
            urgent,
            source: Source::Ai,
            ai_model: None,
            ai_confidence: None,
            ai_note: None,
            kind: MergeKind::Overridden,
        };
        return annotate(decision, note);
    }

    // The AI is sure enough to count, but the rules' heuristic score is higher, so the rules' answer stands.
    // A disagreement is exactly when a person should look, so the email is flagged for review.
    let mut decision = from_rules(rules, MergeKind::Unsure, None);
    decision.review = true;
    annotate(
        decision,
        format!("Cloudflare disagreed ({ai_pct}%) but the rules were more confident — kept the rules result, flagged for review"),
    )
}

pub fn build(incoming: IncomingEmail, rules: &RulesOutcome, decision: Decision) -> ClassifiedEmail {
    let email_type = decision.email_type;
    let (category, category_label, cat_order) = category_entry(email_type, decision.category_key)
        .map(|(key, label, order, _)| (key.to_string(), label.to_string(), order))
        .unwrap_or_else(|| ("other".to_string(), "Other query".to_string(), 10));

    let (aov_key, aov_label, aov_order) = aov_bucket(incoming.context.amount);
    let (ltv_key, ltv_label) = ltv_segment(incoming.context.customer.ltv);

    let (group_key, group_label, group_order) = match email_type {
        "complaints" => (category.clone(), category_label.clone(), cat_order),
        "other" => ("unclassified".to_string(), "Needs triage".to_string(), 0),
        _ => (aov_key.to_string(), aov_label.to_string(), aov_order),
    };

    let refund_status = incoming.context.refund_status.clone();
    let refund_text = refund_label(&refund_status).to_string();
    let payment_status = incoming.context.payment_status.clone();
    let payment_method = incoming.context.method.clone();
    let summary = summarize(&incoming.body);

    let high = HIGH_PATTERN.is_match(&rules.text)
        || decision.urgent
        || (email_type == "payments" && matches!(category.as_str(), "chargeback" | "double_charge"));
    let severity = if high {
        "high"
    } else if email_type == "complaints"
        || (email_type == "payments" && category != "confirmation")
        || matches!(refund_status.as_str(), "pending" | "requested")
    {
        "medium"
    } else {
        "low"
    };

    let confidence_pct = (decision.confidence * 100.0).round() as u32;

    let severity_label = match severity {
        "high" => "High",
        "medium" => "Medium",
        _ => "Low",
    };

    let mut tags = Vec::new();
    push_tag(&mut tags, severity_label);
    if email_type != "complaints" {
        push_tag(&mut tags, &category_label);
    } else {
        push_tag(&mut tags, aov_label);
    }
    push_tag(&mut tags, ltv_label);
    if refund_status != "none" && refund_status != "n/a" {
        push_tag(&mut tags, &refund_text);
    }
    if email_type == "payments" {
        push_tag(&mut tags, &incoming.context.method);
    }

    ClassifiedEmail {
        id: incoming.id,
        channel: incoming.channel,
        from: incoming.from,
        subject: incoming.subject,
        body: incoming.body,
        received_at: incoming.received_at,
        context: incoming.context,
        email_type: email_type.to_string(),
        type_label: type_label(email_type).to_string(),
        category,
        category_label,
        group_key,
        group_label,
        group_order,
        aov_bucket: aov_key.to_string(),
        aov_label: aov_label.to_string(),
        ltv_segment: ltv_key.to_string(),
        ltv_label: ltv_label.to_string(),
        refund_status,
        refund_label: refund_text,
        payment_status,
        payment_method,
        severity: severity.to_string(),
        sentiment: decision.sentiment.to_string(),
        confidence: decision.confidence,
        confidence_pct,
        review: decision.review,
        tags,
        summary,
        classified_by: decision.source.as_str().to_string(),
        ai_model: decision.ai_model,
        ai_confidence: decision.ai_confidence,
        ai_note: decision.ai_note,
    }
}

/// Rules-only classification (used for seeding, reset and the tests).
pub fn classify(incoming: IncomingEmail) -> ClassifiedEmail {
    let rules = analyze(&incoming);
    let decision = merge(&rules, &AiOutcome::None, 0.0);
    build(incoming, &rules, decision)
}

/// The phrases in a message that point to its lane, and the words that make it high priority.
/// Only for explaining a route to a person, so it is not on the path every email takes.
pub fn evidence(email: &ClassifiedEmail) -> (Vec<String>, Vec<String>) {
    let text = normalize(&format!("{} {}", email.subject, email.body).to_lowercase());
    let patterns: &[(Regex, i32)] = match email.email_type.as_str() {
        "complaints" => COMPLAINT_PATTERNS.as_slice(),
        "payments" => PAYMENT_PATTERNS.as_slice(),
        "receipts" => RECEIPT_PATTERNS.as_slice(),
        _ => &[],
    };

    fn distinct<'a>(phrases: impl Iterator<Item = &'a str>, limit: usize) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for phrase in phrases.map(str::trim).filter(|p| !p.is_empty()) {
            if !found.iter().any(|f| f == phrase) {
                found.push(phrase.to_string());
            }
            if found.len() == limit {
                break;
            }
        }
        found
    }

    let matched = distinct(patterns.iter().flat_map(|(re, _)| re.find_iter(&text).map(|m| m.as_str())), 6);
    let urgent = distinct(HIGH_PATTERN.find_iter(&text).map(|m| m.as_str()), 4);
    (matched, urgent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::Verdict;

    fn email(subject: &str, body: &str) -> IncomingEmail {
        let mut e = crate::data::generate_email(crate::data::default_profile());
        e.subject = subject.to_string();
        e.body = body.to_string();
        e.context.refund_status = "none".to_string();
        e
    }

    fn run(subject: &str, body: &str) -> ClassifiedEmail {
        classify(email(subject, body))
    }

    fn kind(subject: &str, body: &str) -> (String, String) {
        let c = run(subject, body);
        (c.email_type, c.category)
    }

    fn verdict(lane: &str, topic: &str, confidence: f64) -> Verdict {
        Verdict {
            lane: lane.to_string(),
            topic: topic.to_string(),
            sentiment: "negative".to_string(),
            urgent: 0.0,
            confidence,
            model: "@cf/cloudflare/clef-flash".to_string(),
            latency_ms: 300,
        }
    }

    /// Run the full merge+build path with an AI outcome.
    fn with_ai(subject: &str, body: &str, ai: AiOutcome, min: f64) -> (ClassifiedEmail, MergeKind) {
        let incoming = email(subject, body);
        let rules = analyze(&incoming);
        let decision = merge(&rules, &ai, min);
        let kind = decision.kind;
        (build(incoming, &rules, decision), kind)
    }

    #[test]
    fn substring_words_do_not_hijack_categories() {
        // "noise-cancelling" is a product, not a cancellation.
        let (t, c) = kind("Damaged headphones", "My noise-cancelling headphones arrived damaged and broken.");
        assert_eq!((t.as_str(), c.as_str()), ("complaints", "damaged"));
        // "arriving" must not beat the login problem.
        let (t, c) = kind("Can't log into my account", "Password reset emails are not arriving either, please help.");
        assert_eq!((t.as_str(), c.as_str()), ("complaints", "account"));
        // "footprint", "relationship", "restore" are not otp / ship / store.
        assert_eq!(kind("Policy", "What is your carbon footprint policy for packaging?").0, "other");
        assert_eq!(kind("Please restore", "Please restore my wishlist.").0, "other");
        let (t, c) = kind("Manager", "Your relationship manager was rude and unacceptable.");
        assert_eq!((t.as_str(), c.as_str()), ("complaints", "service"));
    }

    #[test]
    fn negated_cancel_is_not_a_cancellation_but_failed_cancel_is() {
        assert_eq!(kind("Order", "Please do NOT cancel my order, I still want it.").0, "other");
        assert_eq!(kind("Order", "I don't want to cancel my order.").0, "other");
        let (t, c) = kind("Cancel failed", "I asked to cancel but my order was not cancelled and it shipped.");
        assert_eq!((t.as_str(), c.as_str()), ("complaints", "cancellation"));
    }

    #[test]
    fn unmatched_mail_is_unclassified_not_a_negative_complaint() {
        let thanks = run("Thank you!", "Hi, just wanted to say thanks, I love the product. Great service.");
        assert_eq!(thanks.email_type, "other");
        assert_eq!(thanks.sentiment, "positive");
        assert_eq!(thanks.severity, "low");
        assert!(thanks.review);

        for (s, b) in [("", ""), ("Hindi", "मेरा ऑर्डर अभी तक नहीं आया है"), ("Policy", "What is your return policy?"),
                       ("Arrived", "My order arrived today and it's great, thank you"),
                       ("Hours", "Can you tell me the store opening hours? I will be late today")] {
            assert_eq!(run(s, b).email_type, "other", "{s}: {b}");
        }
    }

    #[test]
    fn real_complaints_still_route_and_keep_negative_sentiment() {
        let c = run("Where is my order?", "The delivery date was yesterday, tracking has not moved. This is frustrating.");
        assert_eq!((c.email_type.as_str(), c.category.as_str(), c.sentiment.as_str()), ("complaints", "delivery", "negative"));
        let c = run("URGENT", "I will go to consumer court, this is unacceptable.");
        assert_eq!(c.severity, "high");
        // Login trouble without the exact phrase "can't log in" is still an account complaint.
        let c = run("OTP", "My OTP is not arriving when I try to login");
        assert_eq!((c.email_type.as_str(), c.category.as_str()), ("complaints", "account"));
        // A legal threat belongs in a real lane, not in Other.
        let c = run("Legal", "My lawyer will contact you; this is legal harassment");
        assert_eq!((c.email_type.as_str(), c.severity.as_str()), ("complaints", "high"));
    }

    #[test]
    fn rules_only_results_are_marked_as_rules() {
        let c = run("Where is my order?", "Tracking has not moved. This is frustrating.");
        assert_eq!(c.classified_by, "rules");
        assert!(c.ai_model.is_none() && c.ai_confidence.is_none() && c.ai_note.is_none());
    }

    #[test]
    fn ai_agreeing_with_rules_confirms_and_raises_confidence() {
        let body = "My order arrived damaged and the product is broken. Please send a replacement.";
        let rules = analyze(&email("Damaged", body));
        assert_eq!((rules.email_type, rules.category_key), ("complaints", "damaged"));
        let (c, kind) = with_ai("Damaged", body, AiOutcome::Verdict(verdict("complaints", "damaged", 0.97)), 0.55);
        assert_eq!(kind, MergeKind::Confirmed);
        assert_eq!(c.classified_by, "rules+ai");
        assert_eq!(c.category, "damaged");
        assert!(c.confidence >= 0.97 && !c.review);
        assert_eq!(c.ai_confidence, Some(0.97));
        assert!(c.ai_note.unwrap().contains("agreed"));
    }

    #[test]
    fn ai_can_promote_other_into_a_real_lane() {
        let body = "Hi, the amount left my account twice for the same order, please sort it out.";
        let (rules_lane, _) = (analyze(&email("Help", body)).email_type, ());
        assert_eq!(rules_lane, "other", "premise: the rules cannot place this email");
        let mut v = verdict("payments", "double_charge", 0.88);
        v.sentiment = "negative".to_string();
        let (c, kind) = with_ai("Help", body, AiOutcome::Verdict(v), 0.55);
        assert_eq!(kind, MergeKind::Overridden);
        assert_eq!((c.classified_by.as_str(), c.email_type.as_str(), c.category.as_str()), ("ai", "payments", "double_charge"));
        assert_eq!(c.category_label, "Duplicate charge");
        assert_eq!(c.sentiment, "negative");
        assert_eq!(c.severity, "high", "duplicate charges are high priority");
        assert_eq!(c.confidence_pct, 88);
        let note = c.ai_note.unwrap();
        assert!(note.contains("from Other to Payments · Duplicate charge"), "{note}");
    }

    #[test]
    fn unsure_or_weaker_ai_never_overrides_the_rules() {
        let body = "My order arrived damaged and the product is broken. Please send a replacement.";
        let (c, kind) = with_ai("Damaged", body, AiOutcome::Verdict(verdict("payments", "failed", 0.40)), 0.55);
        assert_eq!(kind, MergeKind::Unsure);
        assert_eq!((c.classified_by.as_str(), c.email_type.as_str()), ("rules", "complaints"));
        assert!(c.ai_note.unwrap().contains("unsure (40%)"));

        // Confident enough for the threshold, but the rules were even more sure (0.99 cap vs 0.60 floor).
        let rules = analyze(&email("Damaged", body));
        let ai_conf = (rules.confidence - 0.05).max(0.56);
        let (c, kind) = with_ai("Damaged", body, AiOutcome::Verdict(verdict("payments", "failed", ai_conf)), 0.55);
        assert_eq!(kind, MergeKind::Unsure);
        assert_eq!(c.email_type, "complaints");
        assert!(c.review, "a confident disagreement must be reviewed by a person");
        assert!(c.ai_note.unwrap().contains("rules were more confident — kept the rules result, flagged for review"));
    }

    #[test]
    fn ai_errors_and_skips_keep_the_rules_result_with_a_note() {
        let body = "Tracking has not moved. This is frustrating.";
        let (c, kind) = with_ai("Where", body, AiOutcome::Failed("timed out".to_string()), 0.55);
        assert_eq!(kind, MergeKind::Failed);
        assert_eq!(c.classified_by, "rules");
        assert_eq!(c.ai_note.as_deref(), Some("Cloudflare error: timed out — kept the rules result"));

        let (c, kind) = with_ai("Where", body, AiOutcome::Skipped("AI skipped: daily Neuron budget reached".to_string()), 0.55);
        assert_eq!(kind, MergeKind::Skipped);
        assert_eq!(c.ai_note.as_deref(), Some("AI skipped: daily Neuron budget reached"));

        // An answer outside the allowed options is treated as an error, not trusted.
        let (c, kind) = with_ai("Where", body, AiOutcome::Verdict(verdict("complaints", "nonsense", 0.9)), 0.55);
        assert_eq!(kind, MergeKind::Failed);
        assert_eq!(c.classified_by, "rules");
    }

    #[test]
    fn urgent_ai_signal_forces_high_priority() {
        let body = "Thanks for the update on my order, I appreciate it.";
        let mut v = verdict("other", "unclassified", 0.9);
        v.urgent = 0.9;
        v.sentiment = "neutral".to_string();
        let (c, kind) = with_ai("Update", body, AiOutcome::Verdict(v), 0.55);
        assert_eq!(kind, MergeKind::Confirmed);
        assert_eq!(c.severity, "high");
    }

    #[test]
    fn every_lane_has_hints_and_the_fallback_last() {
        for lane in LANES {
            let categories = lane_categories(lane);
            assert!(!categories.is_empty(), "{lane}");
            assert!(categories.iter().all(|c| !c.hint.is_empty() && !c.label.is_empty()), "{lane}");
            for c in &categories {
                assert!(category_entry(lane, c.key).is_some(), "{lane}/{}", c.key);
            }
        }
        assert_eq!(lane_categories("complaints").last().unwrap().key, "other");
        assert_eq!(lane_categories("other")[0].key, "unclassified");
        // invoice_correction must stay reachable now that it is a normal rule.
        assert_eq!(kind("Wrong GSTIN", "The invoice has the wrong GSTIN, please correct it.").1, "invoice_correction");
    }

    #[test]
    fn plain_duplicate_charge_wording_is_a_payment_not_a_billing_complaint() {
        let payment = ("payments".to_string(), "double_charge".to_string());
        assert_eq!(kind("Charged twice", "I was charged twice for order ORD-482913, please refund the extra amount."), payment);
        assert_eq!(kind("Double charged", "I was double-charged for my order."), payment);
        assert_eq!(kind("Duplicate charges", "There are duplicate charges on my order."), payment);
        // A genuine overcharge is still a billing complaint.
        assert_eq!(kind("Overcharged", "I was overcharged for shipping on my order."), ("complaints".to_string(), "billing".to_string()));
    }
}

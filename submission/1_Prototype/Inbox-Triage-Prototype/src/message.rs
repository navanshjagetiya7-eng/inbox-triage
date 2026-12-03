//! A message typed into the app: turned into an email, routed like any other, and explained in plain words.
//!
//! The text is classified by exactly the same pipeline as the simulated mail. This module only builds the
//! `IncomingEmail` (pulling an amount, order id and so on out of the text when they are there) and describes
//! the outcome: where it is going, which words decided it, and what happens next.

use crate::classifier;
use crate::data::format_inr;
use crate::model::{ClassifiedEmail, Customer, EmailContext, IncomingEmail, Sender};
use chrono::Utc;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::{
    LazyLock,
    atomic::{AtomicU64, Ordering},
};

pub const MAX_BODY: usize = 4000;
const MAX_SUBJECT: usize = 120;
const MAX_NAME: usize = 60;
const MAX_EMAIL: usize = 120;
const AUTO_SUBJECT: usize = 70;

static COUNTER: AtomicU64 = AtomicU64::new(0);

static AMOUNT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:₹|\brs\.?|\binr)\s*([0-9][0-9,]*)").unwrap());
static ORDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bORD-?[0-9]{4,}\b").unwrap());
static TXN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bTXN[0-9]{6,}\b").unwrap());
static GSTIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b[0-9]{2}[A-Z]{5}[0-9]{4}[A-Z][A-Z0-9]Z[A-Z0-9]\b").unwrap());
static REFUND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\brefund\w*").unwrap());
static METHODS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        (r"(?i)\bupi\b", "UPI"),
        (r"(?i)\bcredit card\b", "Credit Card"),
        (r"(?i)\bdebit card\b", "Debit Card"),
        (r"(?i)\bnet ?banking\b", "Net Banking"),
        (r"(?i)\b(?:cash on delivery|cod)\b", "Cash on Delivery"),
        (r"(?i)\bwallet\b", "Wallet"),
    ]
    .into_iter()
    .map(|(pattern, name)| (Regex::new(pattern).unwrap(), name))
    .collect()
});

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageRequest {
    pub message: String,
    pub subject: Option<String>,
    pub name: Option<String>,
    pub email: Option<String>,
    /// Classify and explain, but do not add it to the inbox.
    #[serde(default)]
    pub preview: bool,
}

/// Where a message went and why, in words a customer-support person would use.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Explanation {
    /// `Payments › Duplicate charge`
    pub headline: String,
    /// `Shared inbox`, then the lane, then the category.
    pub path: Vec<String>,
    /// Phrases from the message that point to the lane.
    pub matched: Vec<String>,
    /// Phrases that made it high priority.
    pub urgent: Vec<String>,
    /// Who decided: the keyword rules, the AI, or both.
    pub decided_by: String,
    /// One sentence on why it went there.
    pub because: String,
    /// What happens to it now.
    pub next_step: String,
}

fn clean(value: &Option<String>, max: usize, what: &str) -> Result<Option<String>, String> {
    let Some(value) = value.as_deref().map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if value.chars().count() > max {
        return Err(format!("The {what} is too long: {max} characters at most."));
    }
    if value.chars().any(char::is_control) {
        return Err(format!("The {what} contains characters that cannot be shown."));
    }
    Ok(Some(value.to_string()))
}

fn looks_like_email(value: &str) -> bool {
    let mut parts = value.split('@');
    matches!(
        (parts.next(), parts.next(), parts.next()),
        (Some(local), Some(domain), None) if !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.') && !value.contains(char::is_whitespace)
    )
}

fn auto_subject(body: &str) -> String {
    let first = body.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    if first.chars().count() <= AUTO_SUBJECT {
        return first.to_string();
    }
    let mut cut: String = first.chars().take(AUTO_SUBJECT - 3).collect();
    cut.truncate(cut.trim_end().len());
    cut.push_str("...");
    cut
}

fn amount_in(text: &str) -> u64 {
    AMOUNT
        .captures(text)
        .and_then(|c| c[1].replace(',', "").parse::<u64>().ok())
        .map_or(0, |v| v.min(100_000_000))
}

fn first_match(re: &Regex, text: &str) -> String {
    re.find(text).map(|m| m.as_str().to_uppercase()).unwrap_or_default()
}

/// Validate a request and turn it into an email the normal pipeline can classify.
pub fn to_incoming(req: &MessageRequest) -> Result<IncomingEmail, String> {
    let body = req.message.trim();
    if body.chars().filter(|c| !c.is_whitespace()).count() < 3 {
        return Err("Type a message first (a few words at least).".to_string());
    }
    if body.chars().count() > MAX_BODY {
        return Err(format!("The message is too long: {MAX_BODY} characters at most."));
    }
    if body.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) {
        return Err("The message contains characters that cannot be shown.".to_string());
    }

    let name = clean(&req.name, MAX_NAME, "name")?.unwrap_or_else(|| "Guest customer".to_string());
    let email = match clean(&req.email, MAX_EMAIL, "email address")? {
        Some(address) if looks_like_email(&address) => address,
        Some(_) => return Err("That email address does not look right.".to_string()),
        None => "guest@example.com".to_string(),
    };
    let subject = clean(&req.subject, MAX_SUBJECT, "subject")?.unwrap_or_else(|| auto_subject(body));

    let amount = amount_in(body);
    let method = METHODS
        .iter()
        .find(|(re, _)| re.is_match(body))
        .map_or("Not stated", |(_, name)| name)
        .to_string();
    let now = Utc::now();
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed) + 1;

    Ok(IncomingEmail {
        id: format!("msg_{}_{}", now.timestamp_millis(), seq),
        channel: "email".to_string(),
        from: Sender { name: name.clone(), email: email.clone() },
        subject,
        body: body.to_string(),
        received_at: now.to_rfc3339(),
        context: EmailContext {
            customer: Customer { id: "c-guest".to_string(), name, email, ltv: 0 },
            amount,
            amount_text: if amount > 0 { format_inr(amount) } else { "—".to_string() },
            order_id: first_match(&ORDER, body),
            txn_id: first_match(&TXN, body),
            item: String::new(),
            method,
            gstin: first_match(&GSTIN, body),
            payment_status: "n/a".to_string(),
            refund_status: if REFUND.is_match(body) { "requested" } else { "none" }.to_string(),
        },
    })
}

fn quoted(phrases: &[String]) -> String {
    phrases.iter().map(|p| format!("“{p}”")).collect::<Vec<_>>().join(", ")
}

/// Describe a routed message: where it is going, who decided, and what happens next.
pub fn explain(email: &ClassifiedEmail) -> Explanation {
    let (matched, urgent) = classifier::evidence(email);
    let other = email.email_type == "other";

    let headline = format!("{} › {}", email.type_label, email.category_label);
    let path = vec!["Shared inbox".to_string(), email.type_label.clone(), email.category_label.clone()];

    let decided_by = match email.classified_by.as_str() {
        "rules+ai" => "Keyword rules, confirmed by Cloudflare AI".to_string(),
        "ai" => "Cloudflare AI (the rules had no clear answer)".to_string(),
        _ => "Keyword rules".to_string(),
    };

    let because = if other {
        "No keyword rule matched strongly enough, so it was not forced into a lane.".to_string()
    } else if !matched.is_empty() {
        format!("It mentions {}, which the {} rules look for.", quoted(&matched), email.type_label.to_lowercase())
    } else {
        match email.ai_confidence {
            Some(p) => format!("Cloudflare AI read the message and chose this route with {}% probability.", (p * 100.0).round() as u32),
            None => "The overall wording points to this route.".to_string(),
        }
    };

    let next_step = if other {
        format!("It stays in Other for a person to read and close: no lane matched, so the system is only {}% sure.", email.confidence_pct)
    } else if email.review {
        format!("A person should read it first: the system is only {}% sure.", email.confidence_pct)
    } else if email.severity == "high" {
        "Marked high priority, so it raises the alert in the inbox.".to_string()
    } else {
        "Sorted automatically: nobody has to touch it.".to_string()
    };

    Explanation { headline, path, matched, urgent, decided_by, because, next_step }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(message: &str) -> MessageRequest {
        MessageRequest { message: message.to_string(), ..Default::default() }
    }

    fn route(message: &str) -> (ClassifiedEmail, Explanation) {
        let email = classifier::classify(to_incoming(&request(message)).expect("valid message"));
        let why = explain(&email);
        (email, why)
    }

    #[test]
    fn a_duplicate_charge_message_goes_to_payments_and_names_its_words() {
        let (email, why) = route("I was charged twice for order ORD-482913, please refund the extra ₹1,499 immediately.");
        assert_eq!((email.email_type.as_str(), email.category.as_str()), ("payments", "double_charge"));
        assert_eq!((email.severity.as_str(), email.sentiment.as_str()), ("high", "negative"));
        assert_eq!(why.headline, "Payments › Duplicate charge");
        assert_eq!(why.path, ["Shared inbox", "Payments", "Duplicate charge"]);
        assert!(why.matched.iter().any(|m| m == "charged twice"), "{:?}", why.matched);
        assert!(why.urgent.iter().any(|m| m == "immediately"), "{:?}", why.urgent);
        assert!(why.because.contains("“charged twice”"), "{}", why.because);
        assert_eq!(why.decided_by, "Keyword rules");
    }

    #[test]
    fn typed_details_are_pulled_out_of_the_text() {
        let incoming = to_incoming(&request("Paid ₹12,500 by UPI for ORD-100200, txn TXN9876543210. GSTIN 27ABCDE1234F1Z5, refund please.")).unwrap();
        let ctx = &incoming.context;
        assert_eq!((ctx.amount, ctx.amount_text.as_str()), (12_500, "₹12,500"));
        assert_eq!((ctx.order_id.as_str(), ctx.txn_id.as_str(), ctx.method.as_str()), ("ORD-100200", "TXN9876543210", "UPI"));
        assert_eq!(ctx.gstin, "27ABCDE1234F1Z5");
        assert_eq!(ctx.refund_status, "requested");
    }

    #[test]
    fn missing_details_stay_empty_instead_of_being_invented() {
        let incoming = to_incoming(&request("Where is my parcel? It is very late.")).unwrap();
        let ctx = &incoming.context;
        assert_eq!((ctx.amount, ctx.amount_text.as_str(), ctx.order_id.as_str(), ctx.method.as_str()), (0, "—", "", "Not stated"));
        assert_eq!((incoming.from.name.as_str(), ctx.refund_status.as_str()), ("Guest customer", "none"));
    }

    #[test]
    fn unclear_text_is_not_forced_into_a_lane() {
        let (email, why) = route("Hello there, just checking something about the website colours.");
        assert_eq!(email.email_type, "other");
        assert!(email.review);
        assert!(why.matched.is_empty());
        assert!(why.because.starts_with("No keyword rule matched"), "{}", why.because);
        assert!(why.next_step.starts_with("It stays in Other for a person"), "{}", why.next_step);
    }

    #[test]
    fn the_next_step_depends_on_priority_and_confidence() {
        let (calm, why) = route("Please send me the GST invoice for ORD-555555.");
        assert_eq!((calm.email_type.as_str(), calm.review), ("receipts", false));
        assert_eq!(why.next_step, "Sorted automatically: nobody has to touch it.");
        let (urgent, why) = route("My payment failed and the amount was debited, I am very angry, fix this immediately.");
        assert_eq!(urgent.severity, "high");
        assert!(why.next_step.contains("high priority") || why.next_step.starts_with("A person"), "{}", why.next_step);
    }

    #[test]
    fn subject_is_taken_from_the_first_line_and_shortened() {
        let short = to_incoming(&request("Where is my order?\nIt was due on Monday.")).unwrap();
        assert_eq!(short.subject, "Where is my order?");
        let long = to_incoming(&request(&format!("{} end", "word ".repeat(40)))).unwrap();
        assert!(long.subject.chars().count() <= AUTO_SUBJECT && long.subject.ends_with("..."), "{}", long.subject);
        let named = to_incoming(&MessageRequest { subject: Some("  My subject ".into()), ..request("Body text here") }).unwrap();
        assert_eq!(named.subject, "My subject");
    }

    #[test]
    fn bad_input_is_rejected_with_a_readable_reason() {
        let err = |req: MessageRequest| to_incoming(&req).unwrap_err();
        assert!(err(request("   ")).starts_with("Type a message"));
        assert!(err(request("hi")).starts_with("Type a message"));
        assert!(err(request(&"a".repeat(MAX_BODY + 1))).contains("too long"));
        assert!(err(request("hello\u{0007}there friend")).contains("cannot be shown"));
        assert!(err(MessageRequest { email: Some("not-an-address".into()), ..request("Hello support team") }).contains("email address"));
        assert!(err(MessageRequest { email: Some("a@b".into()), ..request("Hello support team") }).contains("email address"));
        assert!(err(MessageRequest { name: Some("x".repeat(61)), ..request("Hello support team") }).contains("name is too long"));
        assert!(to_incoming(&MessageRequest { email: Some("ana@shop.in".into()), name: Some("Ana".into()), ..request("Hello support team") }).is_ok());
    }

    #[test]
    fn ids_are_unique() {
        let a = to_incoming(&request("Hello support team")).unwrap();
        let b = to_incoming(&request("Hello support team")).unwrap();
        assert_ne!(a.id, b.id);
    }
}

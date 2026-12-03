//! Suggestions for one company, computed from that company's own report data: its classified inbox.
//!
//! Every suggestion is a plain rule over counts ("delivery is 38 % of complaints"), so it can be explained,
//! tested, and shown next to the numbers that triggered it. Nothing here calls the AI.

use crate::ai::AiSummary;
use crate::data::format_inr;
use crate::model::{ClassifiedEmail, CompanyInfo};
use serde::Serialize;
use std::collections::HashMap;

/// Below this many requests there is not enough data to say anything useful.
pub const MIN_SAMPLE: usize = 20;
/// A single category needs at least this many emails before it can trigger a suggestion.
const MIN_GROUP: usize = 4;

fn pct(part: usize, whole: usize) -> f64 {
    if whole == 0 { 0.0 } else { part as f64 * 100.0 / whole as f64 }
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn whole_pct(part: usize, whole: usize) -> u32 {
    pct(part, whole).round() as u32
}

/// Counts that describe one inbox. Cheap to compute (one pass), used for suggestions and for peer comparison.
#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub total: usize,
    pub complaints: usize,
    pub payments: usize,
    pub receipts: usize,
    pub other: usize,
    pub high: usize,
    pub review: usize,
    pub negative: usize,
    pub ai_asked: usize,
    pub ai_confirmed: usize,
    pub ai_changed: usize,
    pub ai_unsure: usize,
    pub pending_refunds: usize,
    confidence_sum: f64,
}

impl Metrics {
    pub fn of(emails: &[ClassifiedEmail]) -> Self {
        let mut m = Metrics { total: emails.len(), ..Default::default() };
        for e in emails {
            match e.email_type.as_str() {
                "complaints" => m.complaints += 1,
                "payments" => m.payments += 1,
                "receipts" => m.receipts += 1,
                _ => m.other += 1,
            }
            m.high += (e.severity == "high") as usize;
            m.review += e.review as usize;
            m.negative += (e.sentiment == "negative") as usize;
            m.pending_refunds += matches!(e.refund_status.as_str(), "pending" | "requested") as usize;
            m.confidence_sum += e.confidence;
            if e.ai_model.is_some() {
                m.ai_asked += 1;
                match e.classified_by.as_str() {
                    "rules+ai" => m.ai_confirmed += 1,
                    "ai" => m.ai_changed += 1,
                    _ => m.ai_unsure += 1,
                }
            }
        }
        m
    }

    pub fn avg_confidence(&self) -> f64 {
        if self.total == 0 { 0.0 } else { self.confidence_sum * 100.0 / self.total as f64 }
    }

    fn ai_involved(&self) -> usize {
        self.ai_confirmed + self.ai_changed
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub id: String,
    pub title: String,
    /// `high`, `medium` or `low`.
    pub priority: &'static str,
    /// `complaints`, `payments`, `receipts`, `other` or `general`; used to open the matching inbox filter.
    pub lane: &'static str,
    /// Category label inside the lane, when the suggestion is about one category.
    pub category: Option<String>,
    /// The number that triggered it, e.g. "38% of complaints".
    pub headline: String,
    pub why: String,
    pub evidence: Vec<String>,
    pub actions: Vec<String>,
    /// Share of all mail this suggestion touches; ranks suggestions of the same priority.
    #[serde(skip)]
    weight: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Benchmark {
    pub label: &'static str,
    pub value: f64,
    pub peer_average: Option<f64>,
    /// `lower` or `higher` is better.
    pub better: &'static str,
    /// `better`, `worse`, `similar` or `n/a` (no peers yet).
    pub verdict: &'static str,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub requests: usize,
    pub complaints: usize,
    pub payments: usize,
    pub receipts: usize,
    pub other: usize,
    pub high_priority_pct: f64,
    pub needs_review_pct: f64,
    pub negative_pct: f64,
    pub ai_involved_pct: f64,
    pub avg_confidence_pct: f64,
    pub top_issue: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Advice {
    pub company: CompanyInfo,
    pub generated_at: String,
    /// False while there are fewer than `MIN_SAMPLE` requests.
    pub ready: bool,
    pub summary: Summary,
    pub suggestions: Vec<Suggestion>,
    pub benchmarks: Vec<Benchmark>,
}

struct Group<'a> {
    label: String,
    emails: Vec<&'a ClassifiedEmail>,
}

struct Groups<'a> {
    by_key: HashMap<(String, String), Group<'a>>,
}

impl<'a> Groups<'a> {
    fn new(emails: &'a [ClassifiedEmail]) -> Self {
        let mut by_key: HashMap<(String, String), Group<'a>> = HashMap::new();
        for e in emails {
            by_key
                .entry((e.email_type.clone(), e.category.clone()))
                .or_insert_with(|| Group { label: e.category_label.clone(), emails: Vec::new() })
                .emails
                .push(e);
        }
        Self { by_key }
    }

    fn get(&self, lane: &str, key: &str) -> &[&'a ClassifiedEmail] {
        self.by_key
            .get(&(lane.to_string(), key.to_string()))
            .map_or(&[][..], |g| g.emails.as_slice())
    }

    fn label(&self, lane: &str, key: &str) -> String {
        self.by_key
            .get(&(lane.to_string(), key.to_string()))
            .map_or_else(|| key.to_string(), |g| g.label.clone())
    }

    /// The most common real category (fallback buckets excluded), with its lane.
    fn top_issue(&self) -> Option<String> {
        self.by_key
            .iter()
            .filter(|((lane, key), _)| lane != "other" && key != "other")
            .max_by_key(|(key, g)| (g.emails.len(), key.0.clone(), key.1.clone()))
            .map(|((lane, _), g)| format!("{} ({})", g.label, lane))
    }
}

fn avg_amount(emails: &[&ClassifiedEmail]) -> String {
    if emails.is_empty() {
        return format_inr(0);
    }
    let sum: u64 = emails.iter().map(|e| e.context.amount).sum();
    format_inr(sum / emails.len() as u64)
}

fn high_count(emails: &[&ClassifiedEmail]) -> usize {
    emails.iter().filter(|e| e.severity == "high").count()
}

fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

struct Draft {
    id: &'static str,
    title: &'static str,
    lane: &'static str,
    category: Option<String>,
    headline: String,
    why: &'static str,
    evidence: Vec<String>,
    actions: &'static [&'static str],
}

fn finish(draft: Draft, priority: &'static str, weight: f64) -> Suggestion {
    Suggestion {
        id: draft.id.to_string(),
        title: draft.title.to_string(),
        priority,
        lane: draft.lane,
        category: draft.category,
        headline: draft.headline,
        why: draft.why.to_string(),
        evidence: draft.evidence,
        actions: draft.actions.iter().map(|a| a.to_string()).collect(),
        weight,
    }
}

fn priority_for(share: f64, high_at: f64) -> &'static str {
    if share >= high_at { "high" } else { "medium" }
}

/// A complaint category that is a large share of all complaints.
struct ComplaintRule {
    key: &'static str,
    id: &'static str,
    title: &'static str,
    min_share: f64,
    high_at: f64,
    why: &'static str,
    actions: &'static [&'static str],
}

const COMPLAINT_RULES: &[ComplaintRule] = &[
    ComplaintRule {
        key: "delivery",
        id: "delivery_delays",
        title: "Delivery problems drive your complaints",
        min_share: 25.0,
        high_at: 35.0,
        why: "Late, missing or untraceable orders are the single biggest reason customers write in.",
        actions: &[
            "Send proactive tracking updates at dispatch and whenever a delivery slips",
            "Review courier performance and promised delivery dates for the slowest routes",
            "Auto-reply to \"where is my order\" mail with a live tracking link and a new date",
            "Offer a small goodwill credit when a promised date is missed",
        ],
    },
    ComplaintRule {
        key: "damaged",
        id: "damaged_items",
        title: "Damaged deliveries need a packaging fix",
        min_share: 15.0,
        high_at: 25.0,
        why: "A large share of complaints are items that arrive damaged or broken.",
        actions: &[
            "Audit packaging for the most-damaged products and add protection",
            "Let customers upload a photo and get a replacement without back-and-forth",
            "File courier damage claims automatically from these photos",
        ],
    },
    ComplaintRule {
        key: "wrong_item",
        id: "wrong_items",
        title: "Wrong items are being shipped",
        min_share: 12.0,
        high_at: 20.0,
        why: "Customers are receiving a different product, size or colour than they ordered.",
        actions: &[
            "Add a scan-to-verify step at pick and pack",
            "Send a pre-dispatch confirmation with a photo of the packed item for high-value orders",
            "Make wrong-item returns pre-paid and instant to protect repeat purchases",
        ],
    },
    ComplaintRule {
        key: "account",
        id: "account_access",
        title: "Customers cannot get into their accounts",
        min_share: 15.0,
        high_at: 25.0,
        why: "Login, password and OTP problems are a large share of complaints, and these customers cannot self-serve.",
        actions: &[
            "Check SMS/OTP delivery rates with your provider and add an email fallback",
            "Offer a magic-link login and a self-serve password reset",
            "Show a status banner when OTP delivery is degraded",
        ],
    },
    ComplaintRule {
        key: "cancellation",
        id: "cancellations",
        title: "Let customers cancel without writing in",
        min_share: 15.0,
        high_at: 25.0,
        why: "Many emails are requests to cancel an order, which a self-serve button could handle.",
        actions: &[
            "Add a self-serve cancel button until the order is dispatched",
            "Show the cancellation cut-off time on the order page",
            "Auto-confirm cancellations and refund timelines by email",
        ],
    },
    ComplaintRule {
        key: "quality",
        id: "product_quality",
        title: "Product quality is generating complaints",
        min_share: 12.0,
        high_at: 20.0,
        why: "Products stopping working or falling short of expectations are a visible share of complaints.",
        actions: &[
            "Share the top affected products with sourcing and QA",
            "Create a one-click warranty claim flow",
            "Pause promotion of products with repeated quality complaints",
        ],
    },
    ComplaintRule {
        key: "service",
        id: "service_experience",
        title: "Service experience needs coaching",
        min_share: 12.0,
        high_at: 20.0,
        why: "Customers are complaining about staff or support behaviour.",
        actions: &[
            "Review these conversations in a coaching session",
            "Add a manager call-back for anyone who reports rude service",
            "Track a satisfaction score for support and store staff",
        ],
    },
    ComplaintRule {
        key: "billing",
        id: "billing_errors",
        title: "Billing errors are reaching support",
        min_share: 10.0,
        high_at: 20.0,
        why: "Customers report being overcharged or billed incorrectly.",
        actions: &[
            "Show an itemised price breakdown before payment",
            "Audit tax, shipping and discount calculation for these orders",
            "Refund the difference proactively when an error is confirmed",
        ],
    },
];

fn complaint_suggestions(groups: &Groups, m: &Metrics, out: &mut Vec<Suggestion>) {
    for rule in COMPLAINT_RULES {
        let hits = groups.get("complaints", rule.key);
        let share = pct(hits.len(), m.complaints);
        if hits.len() < MIN_GROUP || share < rule.min_share {
            continue;
        }
        let label = groups.label("complaints", rule.key);
        let draft = Draft {
            id: rule.id,
            title: rule.title,
            lane: "complaints",
            category: Some(label.clone()),
            headline: format!("{}% of complaints", whole_pct(hits.len(), m.complaints)),
            why: rule.why,
            evidence: vec![
                format!("{label}: {} of {} complaints ({}%)", hits.len(), m.complaints, whole_pct(hits.len(), m.complaints)),
                format!("{} of these are high priority", high_count(hits)),
                format!("Average order value: {}", avg_amount(hits)),
            ],
            actions: rule.actions,
        };
        out.push(finish(draft, priority_for(share, rule.high_at), pct(hits.len(), m.total)));
    }
}

fn payment_suggestions(groups: &Groups, m: &Metrics, out: &mut Vec<Suggestion>) {
    let duplicates = groups.get("payments", "double_charge");
    let dup_share = pct(duplicates.len(), m.payments);
    if duplicates.len() >= MIN_GROUP && dup_share >= 20.0 {
        out.push(finish(
            Draft {
                id: "duplicate_charges",
                title: "Duplicate charges are common",
                lane: "payments",
                category: Some(groups.label("payments", "double_charge")),
                headline: format!("{}% of payment mail", whole_pct(duplicates.len(), m.payments)),
                why: "Customers are being charged twice for one order, which creates urgent, high-emotion mail and refund work.",
                evidence: vec![
                    format!("Duplicate charge: {} of {} payment emails ({}%)", duplicates.len(), m.payments, whole_pct(duplicates.len(), m.payments)),
                    format!("{} of these are high priority", high_count(duplicates)),
                    format!("Average amount: {}", avg_amount(duplicates)),
                ],
                actions: &[
                    "Enforce idempotency keys on payment captures and retries",
                    "Reconcile duplicate captures daily and auto-refund within 24 hours",
                    "After a timeout, show one clear payment status instead of letting customers pay again",
                    "Alert on duplicate webhook events from the payment gateway",
                ],
            },
            "high",
            pct(duplicates.len(), m.total),
        ));
    }

    let stuck: Vec<&ClassifiedEmail> = groups
        .get("payments", "failed")
        .iter()
        .chain(groups.get("payments", "pending"))
        .copied()
        .collect();
    let stuck_share = pct(stuck.len(), m.payments);
    if stuck.len() >= MIN_GROUP && stuck_share >= 30.0 {
        let mut by_method: HashMap<&str, usize> = HashMap::new();
        for e in &stuck {
            *by_method.entry(e.payment_method.as_str()).or_default() += 1;
        }
        let mut methods: Vec<(&str, usize)> = by_method.into_iter().collect();
        methods.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let top_methods = methods
            .iter()
            .take(2)
            .map(|(name, count)| format!("{name} ({count})"))
            .collect::<Vec<_>>()
            .join(", ");
        out.push(finish(
            Draft {
                id: "payment_failures",
                title: "Payments fail or hang too often",
                lane: "payments",
                category: None,
                headline: format!("{}% of payment mail", whole_pct(stuck.len(), m.payments)),
                why: "Failed and pending payments leave customers unsure whether they paid, so they write in.",
                evidence: vec![
                    format!("Failed or pending: {} of {} payment emails ({}%)", stuck.len(), m.payments, whole_pct(stuck.len(), m.payments)),
                    format!("Most affected methods: {top_methods}"),
                    format!("{} of these are high priority", high_count(&stuck)),
                ],
                actions: &[
                    "Add automatic retry and a fallback payment method after a failure",
                    "Poll the gateway for pending payments and update the order within minutes",
                    "Email or SMS a clear \"payment received / not received\" status",
                    "Review timeouts on the most affected payment method with your gateway",
                ],
            },
            priority_for(stuck_share, 45.0),
            pct(stuck.len(), m.total),
        ));
    }

    let chargebacks = groups.get("payments", "chargeback");
    let cb_share = pct(chargebacks.len(), m.payments);
    if chargebacks.len() >= 3 && cb_share >= 8.0 {
        out.push(finish(
            Draft {
                id: "chargebacks",
                title: "Prepare a chargeback playbook",
                lane: "payments",
                category: Some(groups.label("payments", "chargeback")),
                headline: format!("{}% of payment mail", whole_pct(chargebacks.len(), m.payments)),
                why: "Customers are going to their bank instead of to you. Each chargeback costs the sale plus a fee.",
                evidence: vec![
                    format!("Chargebacks: {} of {} payment emails ({}%)", chargebacks.len(), m.payments, whole_pct(chargebacks.len(), m.payments)),
                    format!("Value at risk: about {}", format_inr(chargebacks.iter().map(|e| e.context.amount).sum())),
                ],
                actions: &[
                    "Contact the customer within an hour of any chargeback warning",
                    "Keep proof of delivery and communication ready for disputes",
                    "Resolve the root cause (late or missing delivery) before the dispute window closes",
                ],
            },
            "high",
            pct(chargebacks.len(), m.total),
        ));
    }
}

fn document_suggestions(groups: &Groups, m: &Metrics, out: &mut Vec<Suggestion>) {
    let receipts_share = pct(m.receipts, m.total);
    if m.receipts >= MIN_GROUP && receipts_share >= 15.0 {
        let requests = groups.get("receipts", "invoice_request").len();
        let receipts = groups.get("receipts", "payment_receipt").len();
        out.push(finish(
            Draft {
                id: "document_automation",
                title: "Send invoices and receipts automatically",
                lane: "receipts",
                category: None,
                headline: format!("{}% of all mail", whole_pct(m.receipts, m.total)),
                why: "A lot of mail is simply customers asking for a document that the system already has.",
                evidence: vec![
                    format!("Document requests: {} of {} emails ({}%)", m.receipts, m.total, whole_pct(m.receipts, m.total)),
                    format!("GST invoice requests: {requests}, payment receipt requests: {receipts}"),
                ],
                actions: &[
                    "Email the GST invoice automatically when the order completes",
                    "Add a self-serve invoice and receipt download to the order page",
                    "Collect the GSTIN at checkout so invoices are right the first time",
                ],
            },
            priority_for(receipts_share, 30.0),
            receipts_share,
        ));
    }

    let fixes = groups.get("receipts", "invoice_correction");
    let fix_share = pct(fixes.len(), m.receipts);
    if fixes.len() >= MIN_GROUP && fix_share >= 20.0 {
        out.push(finish(
            Draft {
                id: "invoice_corrections",
                title: "Validate GSTIN and invoice details at checkout",
                lane: "receipts",
                category: Some(groups.label("receipts", "invoice_correction")),
                headline: format!("{}% of document mail", whole_pct(fixes.len(), m.receipts)),
                why: "Customers are asking for invoices to be corrected, which means the details were wrong when they were issued.",
                evidence: vec![format!(
                    "Invoice corrections: {} of {} document emails ({}%)",
                    fixes.len(),
                    m.receipts,
                    whole_pct(fixes.len(), m.receipts)
                )],
                actions: &[
                    "Validate the GSTIN format and checksum before the order is placed",
                    "Show the invoice name and address for confirmation at checkout",
                    "Let customers fix invoice details themselves within a few days of the order",
                ],
            },
            "medium",
            pct(fixes.len(), m.total),
        ));
    }

    let dupes = groups.get("receipts", "duplicate");
    let dupe_share = pct(dupes.len(), m.receipts);
    if dupes.len() >= MIN_GROUP && dupe_share >= 15.0 {
        out.push(finish(
            Draft {
                id: "duplicate_receipts",
                title: "Stop sending duplicate receipts",
                lane: "receipts",
                category: Some(groups.label("receipts", "duplicate")),
                headline: format!("{}% of document mail", whole_pct(dupes.len(), m.receipts)),
                why: "Customers receive more than one receipt for the same order and ask which one is valid.",
                evidence: vec![format!(
                    "Duplicate receipts: {} of {} document emails ({}%)",
                    dupes.len(),
                    m.receipts,
                    whole_pct(dupes.len(), m.receipts)
                )],
                actions: &[
                    "Send one receipt per payment and mark re-sends as copies",
                    "De-duplicate receipt emails by order and transaction id",
                ],
            },
            "low",
            pct(dupes.len(), m.total),
        ));
    }
}

/// First two words of a subject, lower-cased, as a rough "kind of question" label.
fn stem(subject: &str) -> String {
    subject
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end_matches(['!', '?', ',', '.'])
        .to_lowercase()
}

fn operations_suggestions(emails: &[ClassifiedEmail], groups: &Groups, m: &Metrics, ai: &AiSummary, out: &mut Vec<Suggestion>) {
    let other_share = pct(m.other, m.total);
    if m.other >= MIN_GROUP && other_share >= 8.0 {
        let mut stems: HashMap<String, usize> = HashMap::new();
        for e in emails.iter().filter(|e| e.email_type == "other") {
            *stems.entry(stem(&e.subject)).or_default() += 1;
        }
        let mut top: Vec<(String, usize)> = stems.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let common = top.iter().take(3).map(|(s, c)| format!("\"{s}\" ({c})")).collect::<Vec<_>>().join(", ");
        out.push(finish(
            Draft {
                id: "faq_deflection",
                title: "Answer common questions without an agent",
                lane: "other",
                category: None,
                headline: format!("{}% of all mail", whole_pct(m.other, m.total)),
                why: "These emails are not complaints, payments or documents: mostly thanks and simple questions an FAQ could answer.",
                evidence: vec![
                    format!("Unclassified mail: {} of {} emails ({}%)", m.other, m.total, whole_pct(m.other, m.total)),
                    format!("Most common: {common}"),
                ],
                actions: &[
                    "Publish an FAQ for product, availability and opening-hours questions",
                    "Send an automatic reply with the answer and a link",
                    "Auto-close thank-you messages instead of routing them to an agent",
                ],
            },
            "low",
            other_share,
        ));
    }

    let high_share = pct(m.high, m.total);
    if m.high >= 5 && high_share >= 20.0 {
        let mut by_cat: HashMap<String, usize> = HashMap::new();
        for e in emails.iter().filter(|e| e.severity == "high") {
            *by_cat.entry(e.category_label.clone()).or_default() += 1;
        }
        let mut top: Vec<(String, usize)> = by_cat.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let causes = top.iter().take(3).map(|(s, c)| format!("{s} ({c})")).collect::<Vec<_>>().join(", ");
        out.push(finish(
            Draft {
                id: "urgent_queue",
                title: "Give urgent mail its own fast lane",
                lane: "general",
                category: None,
                headline: format!("{}% high priority", whole_pct(m.high, m.total)),
                why: "A fifth or more of incoming mail is urgent, so it should not wait in the same queue as everything else.",
                evidence: vec![
                    format!("High priority: {} of {} emails ({}%)", m.high, m.total, whole_pct(m.high, m.total)),
                    format!("Biggest causes: {causes}"),
                ],
                actions: &[
                    "Create a dedicated urgent queue with a one-hour first-response target",
                    "Notify the on-duty lead instantly for chargeback, legal and fraud wording",
                    "Fix the top causes above so fewer emails become urgent",
                ],
            },
            priority_for(high_share, 30.0),
            high_share,
        ));
    }

    let review_share = pct(m.review, m.total);
    if m.review >= MIN_GROUP && review_share >= 10.0 {
        let (title, actions): (&'static str, &'static [&'static str]) = if ai.active() {
            (
                "Many emails still need a human to check them",
                &[
                    "Lower the minimum AI confidence slightly, or switch to the larger Clef model",
                    "Add keyword rules for the phrases that keep landing in Other",
                    "Review the flagged emails once and turn the common ones into rules",
                ],
            )
        } else {
            (
                "Many emails need a human to check them: turn on the AI",
                &[
                    "Connect Cloudflare Workers AI under Rules & AI (free tier is enough for this volume)",
                    "Use \"When unsure\" so only the flagged emails are sent to the model",
                    "Add keyword rules for the phrases that keep landing in Other",
                ],
            )
        };
        out.push(finish(
            Draft {
                id: "review_backlog",
                title,
                lane: "general",
                category: None,
                headline: format!("{}% need review", whole_pct(m.review, m.total)),
                why: "Low-confidence emails cannot be routed automatically, so people have to read them first.",
                evidence: vec![
                    format!("Flagged for review: {} of {} emails ({}%)", m.review, m.total, whole_pct(m.review, m.total)),
                    format!("Average confidence: {}%", m.avg_confidence().round() as u32),
                    if ai.configured { format!("Cloudflare AI is connected ({}), mode: {}", ai.model_label, ai.mode_label()) } else { "Cloudflare AI is not connected".to_string() },
                ],
                actions,
            },
            priority_for(review_share, 20.0),
            review_share,
        ));
    }

    if m.ai_asked >= 8 && pct(m.ai_unsure, m.ai_asked) >= 30.0 {
        out.push(finish(
            Draft {
                id: "ai_unsure",
                title: "The AI is often unsure: tune it",
                lane: "general",
                category: None,
                headline: format!("{}% of AI answers unsure", whole_pct(m.ai_unsure, m.ai_asked)),
                why: "When the model's probability is below the threshold its answer is ignored, so those emails get no benefit from it.",
                evidence: vec![
                    format!("AI asked about {} emails: {} confirmed the rules, {} changed the result, {} were unsure", m.ai_asked, m.ai_confirmed, m.ai_changed, m.ai_unsure),
                ],
                actions: &[
                    "Lower the minimum AI confidence (Rules & AI) a few points and watch the result",
                    "Try the larger Clef model for this company",
                    "Add keyword rules for the emails the AI keeps being unsure about",
                ],
            },
            "medium",
            pct(m.ai_unsure, m.total),
        ));
    }

    let negative_share = pct(m.negative, m.total);
    if m.total >= MIN_SAMPLE && negative_share >= 65.0 {
        out.push(finish(
            Draft {
                id: "negative_sentiment",
                title: "Follow up after resolving a complaint",
                lane: "general",
                category: None,
                headline: format!("{}% negative tone", whole_pct(m.negative, m.total)),
                why: "Most mail is upset or frustrated, so how a case is closed matters as much as how fast.",
                evidence: vec![format!("Negative tone: {} of {} emails ({}%)", m.negative, m.total, whole_pct(m.negative, m.total))],
                actions: &[
                    "Send a short satisfaction check after each resolved complaint",
                    "Offer an apology credit for repeat or long-running issues",
                    "Reply within the hour to the most negative messages",
                ],
            },
            "medium",
            negative_share,
        ));
    }

    let complaints: Vec<&ClassifiedEmail> = emails.iter().filter(|e| e.email_type == "complaints").collect();
    let loyal: Vec<&ClassifiedEmail> = complaints
        .iter()
        .copied()
        .filter(|e| matches!(e.ltv_segment.as_str(), "loyal" | "vip"))
        .collect();
    if loyal.len() >= MIN_GROUP && pct(loyal.len(), complaints.len()) >= 55.0 {
        out.push(finish(
            Draft {
                id: "protect_best_customers",
                title: "Protect your best customers",
                lane: "complaints",
                category: None,
                headline: format!("{}% of complaints", whole_pct(loyal.len(), complaints.len())),
                why: "More than half of the complaints come from Loyal and VIP customers, who are the costliest to lose.",
                evidence: vec![
                    format!("Loyal or VIP: {} of {} complaints ({}%)", loyal.len(), complaints.len(), whole_pct(loyal.len(), complaints.len())),
                    format!("Average order value: {}", avg_amount(&loyal)),
                ],
                actions: &[
                    "Route Loyal and VIP customers to a priority queue",
                    "Give agents authority to resolve their cases without approval",
                    "Have a manager follow up personally on unresolved cases",
                ],
            },
            "medium",
            pct(loyal.len(), m.total),
        ));
    }

    let valuable: Vec<&ClassifiedEmail> = emails
        .iter()
        .filter(|e| matches!(e.email_type.as_str(), "complaints" | "payments") && e.context.amount >= 10_000)
        .collect();
    let problem_mail = m.complaints + m.payments;
    if valuable.len() >= MIN_GROUP && pct(valuable.len(), problem_mail) >= 15.0 {
        out.push(finish(
            Draft {
                id: "high_value_orders",
                title: "High-value orders deserve a senior agent",
                lane: "general",
                category: None,
                headline: format!("{}% of problem mail", whole_pct(valuable.len(), problem_mail)),
                why: "Orders of ₹10,000 or more are a visible share of complaints and payment problems.",
                evidence: vec![
                    format!("Orders of ₹10,000+: {} of {} complaint and payment emails ({}%)", valuable.len(), problem_mail, whole_pct(valuable.len(), problem_mail)),
                    format!("Average value: {}", avg_amount(&valuable)),
                    format!("{} of these are high priority", high_count(&valuable)),
                ],
                actions: &[
                    "Escalate any problem on an order above ₹10,000 to a senior agent automatically",
                    "Confirm high-value payments and deliveries proactively",
                ],
            },
            "medium",
            pct(valuable.len(), m.total),
        ));
    }

    let refund_mail = groups.get("complaints", "refund").len()
        + groups.get("payments", "refund").len()
        + groups.get("receipts", "refund_receipt").len();
    // Only mail that is about a refund triggers this; open refunds on other orders are shown as context.
    let refund_share = pct(refund_mail, m.total);
    if refund_mail >= MIN_GROUP && refund_share >= 12.0 {
        out.push(finish(
            Draft {
                id: "refund_visibility",
                title: "Show refund status before customers ask",
                lane: "general",
                category: None,
                headline: format!("{}% about refunds", whole_pct(refund_mail, m.total)),
                why: "Refund questions and open refunds make up a large part of the inbox.",
                evidence: vec![
                    format!("Refund-related emails: {} of {} ({}%)", refund_mail, m.total, whole_pct(refund_mail, m.total)),
                    format!("Refunds pending or requested: {}", m.pending_refunds),
                ],
                actions: &[
                    "Email or SMS a refund reference and the expected credit date as soon as a refund starts",
                    "Show refund status on the order page",
                    "Escalate refunds that pass their promised date",
                ],
            },
            priority_for(refund_share, 25.0),
            refund_share,
        ));
    }
}

fn benchmarks(m: &Metrics, peers: &[Metrics]) -> Vec<Benchmark> {
    type Measure = fn(&Metrics) -> f64;
    const ROWS: &[(&str, &str, Measure)] = &[
        ("High-priority share", "lower", |m| pct(m.high, m.total)),
        ("Needs human review", "lower", |m| pct(m.review, m.total)),
        ("Negative tone", "lower", |m| pct(m.negative, m.total)),
        ("Complaints", "lower", |m| pct(m.complaints, m.total)),
        ("Payment problems", "lower", |m| pct(m.payments, m.total)),
        ("Average confidence", "higher", |m| m.avg_confidence()),
    ];
    ROWS.iter()
        .map(|(label, better, measure)| {
            let value = measure(m);
            let peer_average = (!peers.is_empty()).then(|| peers.iter().map(measure).sum::<f64>() / peers.len() as f64);
            let verdict = match peer_average {
                None => "n/a",
                Some(avg) if (value - avg).abs() < 3.0 => "similar",
                Some(avg) => {
                    if (value < avg) == (*better == "lower") { "better" } else { "worse" }
                }
            };
            Benchmark {
                label,
                value: round1(value),
                peer_average: peer_average.map(round1),
                better,
                verdict,
            }
        })
        .collect()
}

/// Build the suggestions for one company. `peers` are the metrics of the other companies that have enough data.
pub fn advise(company: &CompanyInfo, emails: &[ClassifiedEmail], ai: &AiSummary, peers: &[Metrics]) -> Advice {
    let m = Metrics::of(emails);
    let groups = Groups::new(emails);
    let ready = m.total >= MIN_SAMPLE;

    let mut suggestions = Vec::new();
    if ready {
        complaint_suggestions(&groups, &m, &mut suggestions);
        payment_suggestions(&groups, &m, &mut suggestions);
        document_suggestions(&groups, &m, &mut suggestions);
        operations_suggestions(emails, &groups, &m, ai, &mut suggestions);

        let rank = |p: &str| match p {
            "high" => 0,
            "medium" => 1,
            _ => 2,
        };
        suggestions.sort_by(|a, b| {
            rank(a.priority)
                .cmp(&rank(b.priority))
                .then(b.weight.total_cmp(&a.weight))
                .then(a.id.cmp(&b.id))
        });

        if suggestions.is_empty() {
            suggestions.push(finish(
                Draft {
                    id: "healthy",
                    title: "No urgent patterns: keep monitoring",
                    lane: "general",
                    category: None,
                    headline: "Nothing stands out".to_string(),
                    why: "No single category, payment problem or priority share is large enough to act on.",
                    evidence: vec![
                        format!("{} requests reviewed, {}% high priority, {}% need review", m.total, whole_pct(m.high, m.total), whole_pct(m.review, m.total)),
                    ],
                    actions: &["Re-check after the next few hundred requests, or after a campaign or release"],
                },
                "low",
                0.0,
            ));
        }
    } else {
        suggestions.push(finish(
            Draft {
                id: "collecting",
                title: "Still collecting data",
                lane: "general",
                category: None,
                headline: format!("{} of {} requests", m.total, MIN_SAMPLE),
                why: "Suggestions need at least a few dozen requests to avoid reacting to noise.",
                evidence: vec![format!("{} so far", plural(m.total, "request"))],
                actions: &["Come back after more requests have arrived, or run a burst in the demo"],
            },
            "low",
            0.0,
        ));
    }

    let summary = Summary {
        requests: m.total,
        complaints: m.complaints,
        payments: m.payments,
        receipts: m.receipts,
        other: m.other,
        high_priority_pct: round1(pct(m.high, m.total)),
        needs_review_pct: round1(pct(m.review, m.total)),
        negative_pct: round1(pct(m.negative, m.total)),
        ai_involved_pct: round1(pct(m.ai_involved(), m.total)),
        avg_confidence_pct: round1(m.avg_confidence()),
        top_issue: groups.top_issue(),
    };

    Advice {
        company: company.clone(),
        generated_at: chrono::Utc::now().to_rfc3339(),
        ready,
        summary,
        suggestions,
        benchmarks: benchmarks(&m, peers),
    }
}

/// A human-readable report for one company: numbers first, then what to do about them.
pub fn render_markdown(advice: &Advice) -> String {
    let s = &advice.summary;
    let mut out = String::new();
    out.push_str(&format!("# {}: triage report and suggestions\n\n", advice.company.name));
    out.push_str(&format!(
        "{} · generated {} · based on the latest {} requests\n\n",
        advice.company.industry,
        advice.generated_at.get(..16).unwrap_or(&advice.generated_at).replace('T', " "),
        s.requests
    ));

    out.push_str("## Summary\n\n| Measure | Value |\n|---|---|\n");
    out.push_str(&format!("| Requests | {} |\n", s.requests));
    out.push_str(&format!(
        "| Complaints / Payments / Receipts / Other | {} / {} / {} / {} |\n",
        s.complaints, s.payments, s.receipts, s.other
    ));
    out.push_str(&format!("| High priority | {}% |\n", s.high_priority_pct));
    out.push_str(&format!("| Needs review | {}% |\n", s.needs_review_pct));
    out.push_str(&format!("| Negative tone | {}% |\n", s.negative_pct));
    out.push_str(&format!("| Cloudflare AI involved | {}% |\n", s.ai_involved_pct));
    out.push_str(&format!("| Average confidence | {}% |\n", s.avg_confidence_pct));
    if let Some(issue) = &s.top_issue {
        out.push_str(&format!("| Biggest issue | {issue} |\n"));
    }

    out.push_str("\n## Suggestions\n\n");
    if !advice.ready {
        out.push_str("Not enough data yet to make suggestions.\n\n");
    }
    for (index, suggestion) in advice.suggestions.iter().enumerate() {
        out.push_str(&format!(
            "### {}. {} ({} priority)\n\n**{}.** {}\n\n",
            index + 1,
            suggestion.title,
            suggestion.priority,
            suggestion.headline,
            suggestion.why
        ));
        out.push_str("Evidence:\n\n");
        for line in &suggestion.evidence {
            out.push_str(&format!("- {line}\n"));
        }
        out.push_str("\nWhat to do:\n\n");
        for action in &suggestion.actions {
            out.push_str(&format!("- [ ] {action}\n"));
        }
        out.push('\n');
    }

    out.push_str("## Compared with other companies\n\n| Measure | This company | Other companies | Verdict |\n|---|---|---|---|\n");
    for b in &advice.benchmarks {
        let peer = b.peer_average.map_or("n/a".to_string(), |v| format!("{v}%"));
        out.push_str(&format!("| {} | {}% | {} | {} |\n", b.label, b.value, peer, b.verdict));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::Mode;
    use crate::classifier::classify;
    use crate::data;

    fn company(name: &str) -> CompanyInfo {
        CompanyInfo { id: name.to_lowercase(), name: name.to_string(), profile: "ecommerce".into(), industry: "Online store".into() }
    }

    fn ai(active: bool) -> AiSummary {
        AiSummary { configured: active, mode: if active { Mode::Fallback } else { Mode::Off }, model_label: "Clef Flash".into() }
    }

    fn mail(subject: &str, body: &str) -> ClassifiedEmail {
        let mut e = data::generate_email(data::default_profile());
        e.subject = subject.to_string();
        e.body = body.to_string();
        e.context.refund_status = "none".to_string();
        classify(e)
    }

    fn delivery() -> ClassifiedEmail {
        mail("Where is my order?", "The delivery date was yesterday and tracking has not moved. This is frustrating.")
    }

    fn duplicate_charge() -> ClassifiedEmail {
        mail("Charged twice for order ORD-1", "I was charged twice. Please reverse the duplicate charge immediately.")
    }

    fn thanks() -> ClassifiedEmail {
        mail("Thank you!", "Just wanted to say thanks, I love it. Great service.")
    }

    fn ids(advice: &Advice) -> Vec<&str> {
        advice.suggestions.iter().map(|s| s.id.as_str()).collect()
    }

    fn of(parts: &[(usize, fn() -> ClassifiedEmail)]) -> Vec<ClassifiedEmail> {
        parts.iter().flat_map(|(n, make)| (0..*n).map(move |_| make())).collect()
    }

    #[test]
    fn too_little_data_only_says_so() {
        let advice = advise(&company("Tiny"), &of(&[(5, delivery)]), &ai(false), &[]);
        assert!(!advice.ready);
        assert_eq!(ids(&advice), ["collecting"]);
    }

    #[test]
    fn a_dominant_complaint_becomes_a_high_priority_suggestion_with_its_numbers() {
        let mut emails = of(&[(12, delivery), (4, thanks)]);
        for _ in 0..8 {
            emails.push(mail("Please cancel order ORD-9", "I want to cancel order ORD-9. It has not shipped yet."));
        }
        let advice = advise(&company("Acme"), &emails, &ai(false), &[]);
        assert!(advice.ready);
        let first = advice.suggestions.iter().find(|s| s.id == "delivery_delays").expect("delivery_delays");
        assert_eq!(first.priority, "high");
        assert_eq!(first.headline, "60% of complaints");
        assert!(first.evidence[0].starts_with("Delivery & shipping: 12 of 20 complaints"), "{:?}", first.evidence);
        assert_eq!(first.category.as_deref(), Some("Delivery & shipping"));
        assert_eq!(first.lane, "complaints");
        assert!(first.actions.len() >= 3);
    }

    #[test]
    fn duplicate_charges_are_flagged_from_payment_mail() {
        let emails = of(&[(8, duplicate_charge), (14, thanks)]);
        let advice = advise(&company("Pay"), &emails, &ai(false), &[]);
        let dup = advice.suggestions.iter().find(|s| s.id == "duplicate_charges").expect("duplicate_charges");
        assert_eq!(dup.priority, "high");
        assert_eq!(dup.headline, "100% of payment mail");
        assert!(dup.actions.iter().any(|a| a.contains("idempotency")));
    }

    #[test]
    fn review_advice_depends_on_whether_the_ai_is_connected() {
        let emails = of(&[(12, thanks), (10, delivery)]);
        let off = advise(&company("A"), &emails, &ai(false), &[]);
        let review_off = off.suggestions.iter().find(|s| s.id == "review_backlog").expect("review_backlog");
        assert!(review_off.title.contains("turn on the AI"), "{}", review_off.title);
        let on = advise(&company("A"), &emails, &ai(true), &[]);
        let review_on = on.suggestions.iter().find(|s| s.id == "review_backlog").expect("review_backlog");
        assert!(!review_on.title.contains("turn on"), "{}", review_on.title);
    }

    #[test]
    fn suggestions_are_sorted_by_priority_then_size() {
        let emails = of(&[(10, delivery), (8, duplicate_charge), (6, thanks)]);
        let advice = advise(&company("Mix"), &emails, &ai(false), &[]);
        let order: Vec<&str> = advice.suggestions.iter().map(|s| s.priority).collect();
        let rank = |p: &&str| match *p { "high" => 0, "medium" => 1, _ => 2 };
        assert!(order.windows(2).all(|w| rank(&w[0]) <= rank(&w[1])), "{order:?}");
    }

    #[test]
    fn benchmarks_compare_with_peers_and_say_who_is_better() {
        let busy = Metrics::of(&of(&[(10, delivery), (10, thanks)]));
        let calm = Metrics::of(&of(&[(2, delivery), (18, thanks)]));
        let rows = benchmarks(&calm, &[busy.clone()]);
        let complaints = rows.iter().find(|b| b.label == "Complaints").unwrap();
        assert_eq!((complaints.value, complaints.peer_average, complaints.verdict), (10.0, Some(50.0), "better"));
        let rows = benchmarks(&busy, &[calm]);
        assert_eq!(rows.iter().find(|b| b.label == "Complaints").unwrap().verdict, "worse");
        assert!(benchmarks(&busy, &[]).iter().all(|b| b.verdict == "n/a" && b.peer_average.is_none()));
    }

    #[test]
    fn different_company_profiles_get_different_advice() {
        let build = |key: &str| {
            let profile = data::profile(key).unwrap();
            let emails: Vec<ClassifiedEmail> = (0..400).map(|_| classify(data::generate_email(profile))).collect();
            let info = CompanyInfo { id: key.into(), name: key.into(), profile: key.into(), industry: profile.industry.into() };
            advise(&info, &emails, &ai(false), &[])
        };
        let grocery = build("grocery");
        let fintech = build("fintech");
        assert!(ids(&grocery).contains(&"delivery_delays"), "{:?}", ids(&grocery));
        assert!(!ids(&fintech).contains(&"delivery_delays"), "{:?}", ids(&fintech));
        assert!(ids(&fintech).contains(&"payment_failures"), "{:?}", ids(&fintech));
    }

    #[test]
    fn markdown_report_has_the_numbers_and_the_actions() {
        let emails = of(&[(12, delivery), (8, thanks)]);
        let advice = advise(&company("Acme Commerce"), &emails, &ai(false), &[]);
        let md = render_markdown(&advice);
        assert!(md.starts_with("# Acme Commerce: triage report and suggestions"));
        assert!(md.contains("| Requests | 20 |"));
        assert!(md.contains("Delivery problems drive your complaints (high priority)"));
        assert!(md.contains("- [ ] Send proactive tracking updates"));
        assert!(md.contains("## Compared with other companies"));
    }

    #[test]
    fn the_report_that_goes_to_the_ai_writer_holds_figures_only_never_email_text() {
        let mut emails = of(&[(12, delivery), (8, duplicate_charge), (6, thanks)]);
        for (i, e) in emails.iter_mut().enumerate() {
            e.subject = format!("ZZ-SUBJECT-{i}");
            e.body = format!("ZZ-BODY-{i} private words");
            e.from.name = "ZZ-SENDER-NAME".to_string();
            e.from.email = "zz-sender@example.com".to_string();
            e.summary = "ZZ-SUMMARY".to_string();
        }
        let advice = advise(&company("Acme"), &emails, &ai(true), &[]);
        let md = render_markdown(&advice);
        assert!(md.contains("| Requests | 26 |"), "premise: the report has real content");
        for secret in ["ZZ-SUBJECT", "ZZ-BODY", "ZZ-SENDER", "zz-sender", "ZZ-SUMMARY", "private words"] {
            assert!(!md.contains(secret), "{secret} must not appear in the facts sent to the AI");
        }
    }
}

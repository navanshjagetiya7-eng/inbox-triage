//! The AI-written briefing for a company: a large chat model turns the numbers of the rule-based report into
//! readable prose.
//!
//! * The model only ever sees the aggregate figures of `advisor::render_markdown`: counts, shares, suggestion
//!   headlines and checklists. No email subject, body, name or address is sent.
//! * It is told to use only those facts. Afterwards every number in its text is looked up in the facts, and the ones
//!   it cannot be matched to are listed so a person checks them before the briefing is used.
//! * The deterministic report stays the source of truth and is appended to every briefing.

use regex::Regex;
use std::{collections::HashSet, sync::LazyLock};

pub const SYSTEM_PROMPT: &str = "You write a short weekly briefing for the head of customer support at a company, \
from the FACTS in the user message.

Rules:
- Use ONLY the facts provided. Copy every number exactly as given. Never invent a number, name, date or cause.
- If something is not in the facts, leave it out. If the sample is small or the AI was not used, say so in one line under \"Watch-outs\".
- Plain English, short sentences, no jargon, no emojis, no marketing words.
- Interpret the facts; do not repeat them as a table.
- Do not write a title. Start directly with \"## Bottom line\".

Use exactly these sections:
## Bottom line
Two sentences: what is going on, and the single most important thing to do.
## What stands out
Three bullets. Each states a finding and the number behind it.
## Do this first
A numbered list of at most four actions, most important first. Each item: the action in one sentence, then \"Why:\" and the number that justifies it. Base the actions on the suggestions and their checklists in the facts.
## Compared with other companies
Two or three sentences from the comparison table. If it says n/a, say there is nothing to compare with yet.
## Watch-outs
One or two sentences on the limits of the data (number of requests, share handled by the AI, review backlog).

Keep it under 350 words.";

pub fn user_prompt(facts: &str) -> String {
    format!("FACTS (the only source you may use):\n\n{facts}\n\nWrite the briefing now.")
}

static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+(?:[,.]\d+)*)(\s?%)?").expect("number pattern"));

/// "1,499" -> "1499"; "20.0" -> "20".
fn normalise(number: &str) -> String {
    let digits = number.replace(',', "");
    match digits.split_once('.') {
        Some((whole, fraction)) if fraction.chars().all(|c| c == '0') => whole.to_string(),
        _ => digits,
    }
}

/// Every number in the facts, plus its rounded forms (a briefing may say "44%" for 44.3%).
fn known_numbers(facts: &str) -> HashSet<String> {
    let mut known = HashSet::new();
    for capture in NUMBER.captures_iter(facts) {
        let text = normalise(&capture[1]);
        if let Ok(value) = text.parse::<f64>() {
            known.insert(format!("{}", value.round() as i64));
            known.insert(format!("{}", (value * 10.0).round() / 10.0));
        }
        known.insert(text);
    }
    known
}

/// Numbers in `text` that cannot be found in `facts`: figures the model may have invented or calculated itself.
/// Small whole numbers without a percent sign (list numbers, "three bullets", "2 actions") are ignored.
pub fn unverified_numbers(text: &str, facts: &str) -> Vec<String> {
    let known = known_numbers(facts);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for line in text.lines() {
        // "1. Do this" and "### 2. Title" are numbering, not figures.
        let line = line.trim_start().trim_start_matches('#').trim_start();
        let line = match line.split_once(|c: char| c == '.' || c == ')') {
            Some((head, rest)) if !head.is_empty() && head.chars().all(|c| c.is_ascii_digit()) => rest,
            _ => line,
        };
        for capture in NUMBER.captures_iter(line) {
            let normal = normalise(&capture[1]);
            let percent = capture.get(2).is_some();
            let small_whole = !percent && !capture[1].contains(['.', ',']) && normal.parse::<u64>().is_ok_and(|n| n <= 10);
            if small_whole || known.contains(&normal) {
                continue;
            }
            let shown = format!("{}{}", &capture[1], if percent { "%" } else { "" });
            if seen.insert(shown.clone()) {
                out.push(shown);
            }
        }
    }
    out
}

/// The downloadable Markdown: the AI briefing first, clearly labelled, then the facts it was written from.
pub fn compose(company: &str, model_label: &str, written_at: &str, narrative: &str, unverified: &[String], facts: &str) -> String {
    let mut out = format!(
        "# {company}: AI-written briefing\n\n*Written by {model_label} on {written_at} from the figures in the facts section below. AI-written text can be wrong: check every number against the facts.*\n\n"
    );
    if !unverified.is_empty() {
        out.push_str(&format!(
            "> **Check these figures.** They do not appear in the facts and may be wrong or calculated by the model: {}\n\n",
            unverified.join(", ")
        ));
    }
    out.push_str(narrative.trim());
    out.push_str("\n\n---\n\n");
    // The facts start with their own title; demote every heading one level so the page has one title.
    for line in facts.lines() {
        if line.starts_with('#') {
            out.push('#');
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FACTS: &str = "# Acme: triage report\n\n| Requests | 93 |\n| High priority | 20.3% |\n| Needs review | 11% |\n\n### 1. Duplicate charges (high priority)\n\n**44% of payment mail.** Average amount ₹1,499\n";

    #[test]
    fn numbers_the_model_took_from_the_facts_are_accepted_even_when_rounded() {
        let text = "## Bottom line\nThere were 93 requests and 20% were high priority (20.3%). Duplicate charges are 44% of payment mail, about ₹1,499 each.\n1. First, fix it.\n2. Then 3 checks.";
        assert!(unverified_numbers(text, FACTS).is_empty(), "{:?}", unverified_numbers(text, FACTS));
    }

    #[test]
    fn invented_or_calculated_numbers_are_listed_once() {
        let text = "Needs review is 11% but backlog grew 47%, to 12,500 emails; again 47%. Resolution takes 36 hours.";
        assert_eq!(unverified_numbers(text, FACTS), ["47%", "12,500", "36"]);
    }

    #[test]
    fn numbering_and_small_counts_are_not_figures() {
        let text = "### 1. Act\n2) Next\nThree bullets, 2 actions and 7 days.";
        assert!(unverified_numbers(text, FACTS).is_empty());
        // ...but a small percentage is still a claim.
        assert_eq!(unverified_numbers("Only 5% matter.", FACTS), ["5%"]);
    }

    #[test]
    fn the_briefing_is_labelled_flagged_and_followed_by_the_facts() {
        let out = compose("Acme", "Llama 3.3 70B", "2026-01-01 10:00 UTC", "## Bottom line\nAll fine.", &["47%".to_string()], FACTS);
        assert!(out.starts_with("# Acme: AI-written briefing"));
        assert!(out.contains("AI-written text can be wrong"));
        assert!(out.contains("Check these figures") && out.contains("47%"));
        assert_eq!(out.matches("\n# ").count(), 0, "only one level-1 title");
        assert!(out.contains("\n## Acme: triage report") && out.contains("#### 1. Duplicate charges"));
        let clean = compose("Acme", "Llama", "now", "Fine.", &[], FACTS);
        assert!(!clean.contains("Check these figures"));
    }

    #[test]
    fn the_prompt_forbids_inventing_and_asks_for_fixed_sections() {
        for needle in ["ONLY the facts", "Never invent", "## Bottom line", "## Do this first", "## Watch-outs"] {
            assert!(SYSTEM_PROMPT.contains(needle), "missing: {needle}");
        }
        assert!(user_prompt(FACTS).contains("93"));
    }
}

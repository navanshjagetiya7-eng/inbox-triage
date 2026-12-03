use crate::model::{Customer, EmailContext, IncomingEmail, Sender};
use chrono::{Duration, Local, Utc};
use rand::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering};

const CUSTOMERS: &[(&str, &str, &str, u64)] = &[
    ("c-1001", "Aarav Mehta", "aarav.mehta@example.com", 148500),
    ("c-1002", "Priya Sharma", "priya.sharma@example.com", 64200),
    ("c-1003", "Rohan Verma", "rohan.verma@example.com", 38400),
    ("c-1004", "Ananya Iyer", "ananya.iyer@example.com", 21800),
    ("c-1005", "Kabir Singh", "kabir.singh@example.com", 96500),
    ("c-1006", "Meera Nair", "meera.nair@example.com", 14200),
    ("c-1007", "Vivaan Gupta", "vivaan.gupta@example.com", 3100),
    ("c-1008", "Ishita Rao", "ishita.rao@example.com", 52300),
    ("c-1009", "Aditya Joshi", "aditya.joshi@example.com", 7600),
    ("c-1010", "Saanvi Desai", "saanvi.desai@example.com", 119800),
    ("c-1011", "Arjun Kapoor", "arjun.kapoor@example.com", 2400),
    ("c-1012", "Neha Bhatt", "neha.bhatt@example.com", 18700),
];

/// How one kind of company talks to its customers: what it sells, how big the orders are,
/// and which kinds of email dominate its inbox. Weights are relative, per template, in the
/// same order as the template lists below (a weight of 0 removes a template).
pub struct Profile {
    pub key: &'static str,
    pub industry: &'static str,
    items: &'static [&'static str],
    /// (weight, low, high): order-value bands in rupees.
    bands: &'static [(u32, u64, u64)],
    /// Relative weight of complaints, payments, receipts and other mail.
    lane_mix: [u32; 4],
    complaint: &'static [u32],
    payment: &'static [u32],
    receipt: &'static [u32],
    other: &'static [u32],
}

// Item names avoid the classifier's trigger words (bill, wallet, card, charge, invoice ...), on purpose:
// the template tests below run every item through the rules.
pub static PROFILES: &[Profile] = &[
    Profile {
        key: "ecommerce",
        industry: "Online store",
        items: &[
            "wireless earbuds",
            "running shoes",
            "coffee machine",
            "office chair",
            "skincare kit",
            "mechanical keyboard",
            "smart watch",
            "travel backpack",
            "protein powder",
            "desk lamp",
            "noise-cancelling headphones",
            "yoga mat",
        ],
        bands: &[(18, 149, 500), (30, 500, 2000), (25, 2000, 5000), (15, 5000, 10000), (12, 10000, 46000)],
        lane_mix: [38, 34, 20, 8],
        complaint: &[1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
        payment: &[1, 1, 1, 1, 1, 1],
        receipt: &[1, 1, 1, 1, 1],
        other: &[1, 1, 1],
    },
    Profile {
        key: "grocery",
        industry: "Quick-commerce grocery",
        items: &[
            "fresh vegetable box",
            "milk and egg pack",
            "atta 10 kg",
            "snack hamper",
            "fruit basket",
            "cooking oil 5 L",
            "dal and rice combo",
            "breakfast essentials",
        ],
        bands: &[(55, 149, 500), (38, 500, 2000), (7, 2000, 5000)],
        lane_mix: [55, 22, 13, 10],
        // delivery_delay, damaged, wrong_item, billing, refund_not_received, account, service, quality, cancellation, missing_item
        complaint: &[4, 2, 2, 0, 3, 1, 0, 1, 2, 4],
        // failed, pending, chargeback, duplicate payment, refund processed, cod twice
        payment: &[2, 2, 1, 1, 3, 1],
        receipt: &[1, 1, 2, 2, 1],
        other: &[3, 3, 1],
    },
    Profile {
        key: "fintech",
        industry: "Payments app",
        items: &[
            "mobile top-up",
            "DTH pack",
            "metro pass",
            "insurance cover",
            "broadband plan",
            "gas cylinder booking",
        ],
        bands: &[(30, 99, 500), (35, 500, 2000), (20, 2000, 5000), (10, 5000, 10000), (5, 10000, 25000)],
        lane_mix: [18, 62, 15, 5],
        complaint: &[0, 0, 0, 3, 3, 5, 0, 0, 1, 0],
        payment: &[5, 5, 2, 3, 3, 0],
        receipt: &[2, 2, 4, 2, 1],
        other: &[2, 1, 0],
    },
    Profile {
        key: "saas",
        industry: "Online learning (SaaS)",
        items: &[
            "annual plan",
            "team licence",
            "course bundle",
            "exam test series",
            "mentorship pack",
        ],
        bands: &[(25, 499, 2000), (35, 2000, 5000), (25, 5000, 10000), (15, 10000, 46000)],
        lane_mix: [30, 28, 34, 8],
        complaint: &[0, 0, 0, 2, 2, 5, 0, 1, 3, 0],
        payment: &[3, 3, 2, 1, 3, 0],
        receipt: &[5, 4, 2, 1, 1],
        other: &[2, 4, 0],
    },
];

pub fn profile(key: &str) -> Option<&'static Profile> {
    PROFILES.iter().find(|p| p.key == key)
}

#[cfg(test)]
pub fn default_profile() -> &'static Profile {
    &PROFILES[0]
}

fn weighted_index(rng: &mut ThreadRng, weights: &[u32]) -> usize {
    let total: u32 = weights.iter().sum();
    if total == 0 {
        return rng.gen_range(0..weights.len());
    }
    let mut roll = rng.gen_range(0..total);
    for (index, weight) in weights.iter().enumerate() {
        if roll < *weight {
            return index;
        }
        roll -= *weight;
    }
    weights.len() - 1
}

const METHODS: &[&str] = &[
    "UPI",
    "Credit Card",
    "Debit Card",
    "Net Banking",
    "Cash on Delivery",
    "Wallet",
];

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct GenCtx {
    customer: Customer,
    amount: u64,
    amount_text: String,
    order_id: String,
    txn_id: String,
    txn_id2: String,
    item: String,
    method: String,
    gstin: String,
    order_date: String,
}

struct Draft {
    subject: String,
    body: String,
    payment_status: String,
    refund_status: String,
    method: Option<String>,
}

fn draft(subject: String, body: String) -> Draft {
    Draft {
        subject,
        body,
        payment_status: "success".to_string(),
        refund_status: "none".to_string(),
        method: None,
    }
}

fn gstin(rng: &mut ThreadRng) -> String {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut mid = String::new();
    for _ in 0..5 {
        mid.push(letters[rng.gen_range(0..26)] as char);
    }
    format!(
        "27{}{:04}F1Z{}",
        mid,
        rng.gen_range(0..10000u32),
        rng.gen_range(1..10u32)
    )
}

fn random_amount(rng: &mut ThreadRng, profile: &Profile) -> u64 {
    let weights: Vec<u32> = profile.bands.iter().map(|band| band.0).collect();
    let (_, low, high) = profile.bands[weighted_index(rng, &weights)];
    rng.gen_range(low..high)
}

pub fn format_inr(amount: u64) -> String {
    let s = amount.to_string();
    if s.len() <= 3 {
        return format!("₹{}", s);
    }
    let (head, tail) = s.split_at(s.len() - 3);
    let head_len = head.len();
    let mut out = String::new();
    for (idx, ch) in head.chars().enumerate() {
        if idx > 0 && (head_len - idx) % 2 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    format!("₹{},{}", out, tail)
}

fn build_context(rng: &mut ThreadRng, profile: &Profile) -> GenCtx {
    let (id, name, email, ltv) = CUSTOMERS[rng.gen_range(0..CUSTOMERS.len())];
    let customer = Customer {
        id: id.to_string(),
        name: name.to_string(),
        email: email.to_string(),
        ltv,
    };
    let amount = random_amount(rng, profile);
    let order_date = (Local::now() - Duration::days(rng.gen_range(3..17)))
        .format("%d %b")
        .to_string();
    GenCtx {
        customer,
        amount,
        amount_text: format_inr(amount),
        order_id: format!("ORD-{}", rng.gen_range(100000..1000000)),
        txn_id: format!("TXN{}", rng.gen_range(1_000_000_000u64..10_000_000_000u64)),
        txn_id2: format!("TXN{}", rng.gen_range(1_000_000_000u64..10_000_000_000u64)),
        item: profile.items[rng.gen_range(0..profile.items.len())].to_string(),
        method: METHODS[rng.gen_range(0..METHODS.len())].to_string(),
        gstin: gstin(rng),
        order_date,
    }
}

fn t_delivery_delay(c: &GenCtx) -> Draft {
    draft(
        format!("Where is my order {}?", c.order_id),
        format!(
            "Hi team,\n\nI placed order {} ({}) on {} and the delivery date was yesterday. The tracking has not moved in 4 days. Could you please tell me where my parcel is?\n\nThis is getting frustrating.\n\n{}",
            c.order_id, c.item, c.order_date, c.customer.name
        ),
    )
}

fn t_damaged_item(c: &GenCtx) -> Draft {
    let mut d = draft(
        format!("Damaged {} received ({})", c.item, c.order_id),
        format!(
            "Hello,\n\nThe {} from order {} arrived damaged. The box was crushed and the product is broken. I have attached photos. Please arrange a replacement or refund of {}.\n\n{}",
            c.item, c.order_id, c.amount_text, c.customer.name
        ),
    );
    d.refund_status = "requested".to_string();
    d
}

fn t_wrong_item(c: &GenCtx) -> Draft {
    draft(
        format!("Wrong item delivered for {}", c.order_id),
        format!(
            "I received a completely different product from what I ordered. Order {} was supposed to contain a {}. Please fix this and send the correct item.\n\n{}",
            c.order_id, c.item, c.customer.name
        ),
    )
}

fn t_billing(c: &GenCtx) -> Draft {
    let mut d = draft(
        format!("Charged twice for order {}", c.order_id),
        format!(
            "I was charged twice for order {}. The amount {} appears two times on my card statement. Please reverse the duplicate charge immediately.\n\n{}",
            c.order_id, c.amount_text, c.customer.name
        ),
    );
    d.payment_status = "duplicate".to_string();
    d.method = Some("Credit Card".to_string());
    d
}

fn t_refund_not_received(c: &GenCtx) -> Draft {
    let mut d = draft(
        format!("Refund not received for {}", c.order_id),
        format!(
            "I returned the {} from order {} ten days ago. The refund of {} has still not been credited to my account. Please confirm when I will receive it.\n\n{}",
            c.item, c.order_id, c.amount_text, c.customer.name
        ),
    );
    d.refund_status = "pending".to_string();
    d
}

fn t_account_access(c: &GenCtx) -> Draft {
    let mut d = draft(
        "Can't log into my account".to_string(),
        format!(
            "I have been trying to log into my account for the last hour but I keep getting an error. Password reset emails are not arriving either. Please help me access my account.\n\n{}",
            c.customer.name
        ),
    );
    d.payment_status = "n/a".to_string();
    d
}

fn t_service(c: &GenCtx) -> Draft {
    let mut d = draft(
        "Very poor experience at your store".to_string(),
        format!(
            "I visited your store yesterday and the staff was extremely rude. Nobody helped me for 30 minutes and the manager dismissed my concern. This is unacceptable.\n\n{}",
            c.customer.name
        ),
    );
    d.payment_status = "n/a".to_string();
    d
}

fn t_quality(c: &GenCtx) -> Draft {
    let mut d = draft(
        format!("Quality issue with {}", c.item),
        format!(
            "The {} I ordered ({}) stopped working within a week. The build quality is disappointing. I want a replacement under warranty.\n\n{}",
            c.item, c.order_id, c.customer.name
        ),
    );
    d.refund_status = "requested".to_string();
    d
}

fn t_cancellation(c: &GenCtx) -> Draft {
    let mut d = draft(
        format!("Please cancel order {}", c.order_id),
        format!(
            "I want to cancel order {} for the {}. I placed it by mistake and it has not shipped yet. Please cancel and refund {}.\n\n{}",
            c.order_id, c.item, c.amount_text, c.customer.name
        ),
    );
    d.refund_status = "requested".to_string();
    d
}

fn t_missing_item(c: &GenCtx) -> Draft {
    draft(
        format!("Missing item in order {}", c.order_id),
        format!(
            "My order {} arrived today but one item is missing. I paid {} for two products and only received one. Please send the missing item.\n\n{}",
            c.order_id, c.amount_text, c.customer.name
        ),
    )
}

fn t_payment_failed(c: &GenCtx) -> Draft {
    let mut d = draft(
        "Payment failed but amount debited".to_string(),
        format!(
            "My payment of {} for order {} failed at checkout, but the amount was debited from my card. Transaction ID {}. Please confirm the refund or complete the order.\n\n{}",
            c.amount_text, c.order_id, c.txn_id, c.customer.name
        ),
    );
    d.payment_status = "failed".to_string();
    d.refund_status = "pending".to_string();
    d.method = Some("Credit Card".to_string());
    d
}

fn t_payment_pending(c: &GenCtx) -> Draft {
    let mut d = draft(
        "UPI payment stuck in pending".to_string(),
        format!(
            "I paid {} via UPI for order {} and the payment is still pending after 2 hours. The order shows as unpaid. UPI reference {}.\n\n{}",
            c.amount_text, c.order_id, c.txn_id, c.customer.name
        ),
    );
    d.payment_status = "pending".to_string();
    d.method = Some("UPI".to_string());
    d
}

fn t_chargeback(c: &GenCtx) -> Draft {
    let mut d = draft(
        format!("Chargeback filed for transaction {}", c.txn_id),
        format!(
            "I have filed a chargeback with my bank for transaction {} ({}), because the product never arrived. Please treat this as urgent.\n\n{}",
            c.txn_id, c.amount_text, c.customer.name
        ),
    );
    d.payment_status = "chargeback".to_string();
    d.method = Some("Credit Card".to_string());
    d
}

fn t_duplicate_payment(c: &GenCtx) -> Draft {
    let mut d = draft(
        format!("Duplicate payment for order {}", c.order_id),
        format!(
            "Order {} shows two successful payments of {} on my account. Please reverse the duplicate payment. Transaction IDs {} and {}.\n\n{}",
            c.order_id, c.amount_text, c.txn_id, c.txn_id2, c.customer.name
        ),
    );
    d.payment_status = "duplicate".to_string();
    d.refund_status = "requested".to_string();
    d
}

fn t_refund_processed(c: &GenCtx) -> Draft {
    let mut d = draft(
        "Refund processed - reference needed".to_string(),
        format!(
            "My refund of {} for order {} shows as processed. Can you share the refund reference number and expected credit date? Payment method: {}.\n\n{}",
            c.amount_text, c.order_id, c.method, c.customer.name
        ),
    );
    d.refund_status = "processed".to_string();
    d
}

fn t_cod_twice(c: &GenCtx) -> Draft {
    let mut d = draft(
        "COD payment collected twice".to_string(),
        format!(
            "The delivery agent collected {} in cash for order {}, but the app also shows a COD payment due. I have the payment slip. Please update the payment status.\n\n{}",
            c.amount_text, c.order_id, c.customer.name
        ),
    );
    d.payment_status = "duplicate".to_string();
    d.method = Some("Cash on Delivery".to_string());
    d
}

fn t_invoice_request(c: &GenCtx) -> Draft {
    draft(
        format!("Please share GST invoice for order {}", c.order_id),
        format!(
            "Hello, could you please email me the GST invoice for order {} ({})? I need it for expense reimbursement. My GSTIN is {}.\n\n{}",
            c.order_id, c.amount_text, c.gstin, c.customer.name
        ),
    )
}

fn t_invoice_correction(c: &GenCtx) -> Draft {
    draft(
        format!("Wrong GSTIN on invoice for {}", c.order_id),
        format!(
            "The invoice for order {} has the wrong GSTIN. Please correct it and send an updated tax invoice. Amount: {}.\n\n{}",
            c.order_id, c.amount_text, c.customer.name
        ),
    )
}

fn t_payment_receipt(c: &GenCtx) -> Draft {
    draft(
        format!("Payment receipt required for {}", c.txn_id),
        format!(
            "I need a payment receipt for transaction {} of {}. The order is {}. Please send the receipt to this email.\n\n{}",
            c.txn_id, c.amount_text, c.order_id, c.customer.name
        ),
    )
}

fn t_refund_receipt(c: &GenCtx) -> Draft {
    let mut d = draft(
        format!("Refund receipt for order {}", c.order_id),
        format!(
            "Please share the refund receipt for {} against order {}. I need proof of the refund for my records.\n\n{}",
            c.amount_text, c.order_id, c.customer.name
        ),
    );
    d.refund_status = "processed".to_string();
    d
}

fn t_duplicate_receipt(c: &GenCtx) -> Draft {
    draft(
        format!("Duplicate receipt for order {}", c.order_id),
        format!(
            "I received two copies of the receipt for order {}. Please confirm which one is valid and send a corrected copy.\n\n{}",
            c.order_id, c.customer.name
        ),
    )
}

fn t_thanks(c: &GenCtx) -> Draft {
    draft(
        "Thank you!".to_string(),
        format!(
            "Hi, just wanted to say thanks for the quick delivery of my {}. I love it, great service.\n\n{}",
            c.item, c.customer.name
        ),
    )
}

fn t_product_question(c: &GenCtx) -> Draft {
    draft(
        format!("Question about {}", c.item),
        format!(
            "Hello, does the {} come in other colours, and is it available in the Pune store?\n\n{}",
            c.item, c.customer.name
        ),
    )
}

fn t_store_hours(c: &GenCtx) -> Draft {
    draft(
        "Store timings".to_string(),
        format!(
            "Hi, what are your store timings on Sunday? I am planning to visit next week.\n\n{}",
            c.customer.name
        ),
    )
}

static COMPLAINT_TEMPLATES: &[fn(&GenCtx) -> Draft] = &[
    t_delivery_delay,
    t_damaged_item,
    t_wrong_item,
    t_billing,
    t_refund_not_received,
    t_account_access,
    t_service,
    t_quality,
    t_cancellation,
    t_missing_item,
];

static PAYMENT_TEMPLATES: &[fn(&GenCtx) -> Draft] = &[
    t_payment_failed,
    t_payment_pending,
    t_chargeback,
    t_duplicate_payment,
    t_refund_processed,
    t_cod_twice,
];

static RECEIPT_TEMPLATES: &[fn(&GenCtx) -> Draft] = &[
    t_invoice_request,
    t_invoice_correction,
    t_payment_receipt,
    t_refund_receipt,
    t_duplicate_receipt,
];

static OTHER_TEMPLATES: &[fn(&GenCtx) -> Draft] = &[t_thanks, t_product_question, t_store_hours];

fn pick_template(rng: &mut ThreadRng, profile: &Profile) -> fn(&GenCtx) -> Draft {
    let (bag, weights) = match weighted_index(rng, &profile.lane_mix) {
        0 => (COMPLAINT_TEMPLATES, profile.complaint),
        1 => (PAYMENT_TEMPLATES, profile.payment),
        2 => (RECEIPT_TEMPLATES, profile.receipt),
        _ => (OTHER_TEMPLATES, profile.other),
    };
    bag[weighted_index(rng, weights)]
}

pub fn generate_email(profile: &Profile) -> IncomingEmail {
    let mut rng = rand::thread_rng();
    let ctx = build_context(&mut rng, profile);
    let template = pick_template(&mut rng, profile);
    let Draft {
        subject,
        body,
        payment_status,
        refund_status,
        method,
    } = template(&ctx);

    let now = Utc::now();
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed) + 1;

    IncomingEmail {
        id: format!("em_{}_{}", now.timestamp_millis(), seq),
        channel: "email".to_string(),
        from: Sender {
            name: ctx.customer.name.clone(),
            email: ctx.customer.email.clone(),
        },
        subject,
        body,
        received_at: now.to_rfc3339(),
        context: EmailContext {
            customer: ctx.customer,
            amount: ctx.amount,
            amount_text: ctx.amount_text,
            order_id: ctx.order_id,
            txn_id: ctx.txn_id,
            item: ctx.item,
            method: method.unwrap_or(ctx.method),
            gstin: ctx.gstin,
            payment_status,
            refund_status,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classifier::classify;

    /// Every generator template must be routed to the lane/category it was written for, whichever
    /// company's item names and amounts it is filled with.
    /// "Charged twice" (t_billing) is deliberately a Payments / double_charge email: the payment
    /// rules own duplicate-charge wording, so the Billing complaint category is only reached
    /// by complaint-type mail that mentions overcharging or a billing error.
    fn check(bag: &[fn(&GenCtx) -> Draft], expected: &[(&str, &str)]) {
        assert_eq!(bag.len(), expected.len());
        let mut rng = rand::thread_rng();
        for profile in PROFILES {
            for (i, template) in bag.iter().enumerate() {
                for _ in 0..100 {
                    let ctx = build_context(&mut rng, profile);
                    let draft = template(&ctx);
                    let mut e = generate_email(profile);
                    e.subject = draft.subject.clone();
                    e.body = draft.body.clone();
                    e.context.refund_status = draft.refund_status;
                    e.context.payment_status = draft.payment_status;
                    let got = classify(e);
                    assert_eq!(
                        (got.email_type.as_str(), got.category.as_str()),
                        expected[i],
                        "{} template #{i}: {} / {}",
                        profile.key,
                        draft.subject,
                        draft.body
                    );
                }
            }
        }
    }

    #[test]
    fn every_profile_has_one_weight_per_template() {
        for p in PROFILES {
            assert_eq!(p.complaint.len(), COMPLAINT_TEMPLATES.len(), "{}", p.key);
            assert_eq!(p.payment.len(), PAYMENT_TEMPLATES.len(), "{}", p.key);
            assert_eq!(p.receipt.len(), RECEIPT_TEMPLATES.len(), "{}", p.key);
            assert_eq!(p.other.len(), OTHER_TEMPLATES.len(), "{}", p.key);
            assert!(p.complaint.iter().chain(p.payment).chain(p.receipt).chain(p.other).any(|w| *w > 0));
            assert!(p.bands.iter().all(|(w, lo, hi)| *w > 0 && lo < hi), "{}", p.key);
        }
    }

    #[test]
    fn companies_get_visibly_different_mail() {
        let lane_shares = |key: &str| {
            let profile = profile(key).unwrap();
            let mut counts = [0u32; 4];
            for _ in 0..1500 {
                let c = classify(generate_email(profile));
                match c.email_type.as_str() {
                    "complaints" => counts[0] += 1,
                    "payments" => counts[1] += 1,
                    "receipts" => counts[2] += 1,
                    _ => counts[3] += 1,
                }
            }
            counts.map(|n| n as f64 / 1500.0)
        };
        let grocery = lane_shares("grocery");
        let fintech = lane_shares("fintech");
        assert!(grocery[0] > 0.4, "grocery is complaint-heavy: {grocery:?}");
        assert!(fintech[1] > 0.5, "fintech is payment-heavy: {fintech:?}");
        assert!(grocery[0] > fintech[0] + 0.2);
    }

    #[test]
    fn complaint_templates_route_correctly() {
        check(
            COMPLAINT_TEMPLATES,
            &[
                ("complaints", "delivery"),
                ("complaints", "damaged"),
                ("complaints", "wrong_item"),
                ("payments", "double_charge"),
                ("complaints", "refund"),
                ("complaints", "account"),
                ("complaints", "service"),
                ("complaints", "quality"),
                ("complaints", "cancellation"),
                ("complaints", "delivery"),
            ],
        );
    }

    #[test]
    fn payment_templates_route_correctly() {
        check(
            PAYMENT_TEMPLATES,
            &[
                ("payments", "failed"),
                ("payments", "pending"),
                ("payments", "chargeback"),
                ("payments", "double_charge"),
                ("payments", "refund"),
                ("payments", "double_charge"),
            ],
        );
    }

    #[test]
    fn receipt_templates_route_correctly() {
        check(
            RECEIPT_TEMPLATES,
            &[
                ("receipts", "invoice_request"),
                ("receipts", "invoice_correction"),
                ("receipts", "payment_receipt"),
                ("receipts", "refund_receipt"),
                ("receipts", "duplicate"),
            ],
        );
    }

    #[test]
    fn generic_mail_goes_to_other_lane() {
        check(
            OTHER_TEMPLATES,
            &[
                ("other", "unclassified"),
                ("other", "unclassified"),
                ("other", "unclassified"),
            ],
        );
    }
}

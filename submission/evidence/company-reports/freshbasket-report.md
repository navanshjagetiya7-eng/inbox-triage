# FreshBasket: triage report and suggestions

Quick-commerce grocery · generated 2026-12-03 08:20 · based on the latest 300 requests

## Summary

| Measure | Value |
|---|---|
| Requests | 300 |
| Complaints / Payments / Receipts / Other | 175 / 61 / 42 / 22 |
| High priority | 5.7% |
| Needs review | 20.7% |
| Negative tone | 69% |
| Cloudflare AI involved | 0% |
| Average confidence | 80% |
| Biggest issue | Delivery & shipping (complaints) |

## Suggestions

### 1. Delivery problems drive your complaints (high priority)

**41% of complaints.** Late, missing or untraceable orders are the single biggest reason customers write in.

Evidence:

- Delivery & shipping: 72 of 175 complaints (41%)
- 0 of these are high priority
- Average order value: ₹997

What to do:

- [ ] Send proactive tracking updates at dispatch and whenever a delivery slips
- [ ] Review courier performance and promised delivery dates for the slowest routes
- [ ] Auto-reply to "where is my order" mail with a live tracking link and a new date
- [ ] Offer a small goodwill credit when a promised date is missed

### 2. Many emails need a human to check them: turn on the AI (high priority)

**21% need review.** Low-confidence emails cannot be routed automatically, so people have to read them first.

Evidence:

- Flagged for review: 62 of 300 emails (21%)
- Average confidence: 80%
- Cloudflare AI is connected (Clef Flash), mode: off

What to do:

- [ ] Connect Cloudflare Workers AI under Rules & AI (free tier is enough for this volume)
- [ ] Use "When unsure" so only the flagged emails are sent to the model
- [ ] Add keyword rules for the phrases that keep landing in Other

### 3. Prepare a chargeback playbook (high priority)

**11% of payment mail.** Customers are going to their bank instead of to you. Each chargeback costs the sale plus a fee.

Evidence:

- Chargebacks: 7 of 61 payment emails (11%)
- Value at risk: about ₹5,668

What to do:

- [ ] Contact the customer within an hour of any chargeback warning
- [ ] Keep proof of delivery and communication ready for disputes
- [ ] Resolve the root cause (late or missing delivery) before the dispute window closes

### 4. Follow up after resolving a complaint (medium priority)

**69% negative tone.** Most mail is upset or frustrated, so how a case is closed matters as much as how fast.

Evidence:

- Negative tone: 207 of 300 emails (69%)

What to do:

- [ ] Send a short satisfaction check after each resolved complaint
- [ ] Offer an apology credit for repeat or long-running issues
- [ ] Reply within the hour to the most negative messages

### 5. Show refund status before customers ask (medium priority)

**21% about refunds.** Refund questions and open refunds make up a large part of the inbox.

Evidence:

- Refund-related emails: 64 of 300 (21%)
- Refunds pending or requested: 88

What to do:

- [ ] Email or SMS a refund reference and the expected credit date as soon as a refund starts
- [ ] Show refund status on the order page
- [ ] Escalate refunds that pass their promised date

### 6. Payments fail or hang too often (medium priority)

**33% of payment mail.** Failed and pending payments leave customers unsure whether they paid, so they write in.

Evidence:

- Failed or pending: 20 of 61 payment emails (33%)
- Most affected methods: Credit Card (12), UPI (8)
- 0 of these are high priority

What to do:

- [ ] Add automatic retry and a fallback payment method after a failure
- [ ] Poll the gateway for pending payments and update the order within minutes
- [ ] Email or SMS a clear "payment received / not received" status
- [ ] Review timeouts on the most affected payment method with your gateway

## Compared with other companies

| Measure | This company | Other companies | Verdict |
|---|---|---|---|
| High-priority share | 5.7% | 17.7% | better |
| Needs human review | 20.7% | 12.8% | worse |
| Negative tone | 69% | 61.1% | worse |
| Complaints | 58.3% | 23.6% | worse |
| Payment problems | 20.3% | 43.6% | better |
| Average confidence | 80% | 81.4% | similar |

# Lumen Learning: triage report and suggestions

Online learning (SaaS) · generated 2026-12-03 08:20 · based on the latest 300 requests

## Summary

| Measure | Value |
|---|---|
| Requests | 300 |
| Complaints / Payments / Receipts / Other | 71 / 89 / 110 / 30 |
| High priority | 12.3% |
| Needs review | 14.7% |
| Negative tone | 50.7% |
| Cloudflare AI involved | 0% |
| Average confidence | 80.8% |
| Biggest issue | GST invoice (receipts) |

## Suggestions

### 1. Send invoices and receipts automatically (high priority)

**37% of all mail.** A lot of mail is simply customers asking for a document that the system already has.

Evidence:

- Document requests: 110 of 300 emails (37%)
- GST invoice requests: 41, payment receipt requests: 14

What to do:

- [ ] Email the GST invoice automatically when the order completes
- [ ] Add a self-serve invoice and receipt download to the order page
- [ ] Collect the GSTIN at checkout so invoices are right the first time

### 2. Customers cannot get into their accounts (high priority)

**45% of complaints.** Login, password and OTP problems are a large share of complaints, and these customers cannot self-serve.

Evidence:

- Account access: 32 of 71 complaints (45%)
- 0 of these are high priority
- Average order value: ₹9,075

What to do:

- [ ] Check SMS/OTP delivery rates with your provider and add an email fallback
- [ ] Offer a magic-link login and a self-serve password reset
- [ ] Show a status banner when OTP delivery is degraded

### 3. Duplicate charges are common (high priority)

**21% of payment mail.** Customers are being charged twice for one order, which creates urgent, high-emotion mail and refund work.

Evidence:

- Duplicate charge: 19 of 89 payment emails (21%)
- 19 of these are high priority
- Average amount: ₹8,403

What to do:

- [ ] Enforce idempotency keys on payment captures and retries
- [ ] Reconcile duplicate captures daily and auto-refund within 24 hours
- [ ] After a timeout, show one clear payment status instead of letting customers pay again
- [ ] Alert on duplicate webhook events from the payment gateway

### 4. Prepare a chargeback playbook (high priority)

**20% of payment mail.** Customers are going to their bank instead of to you. Each chargeback costs the sale plus a fee.

Evidence:

- Chargebacks: 18 of 89 payment emails (20%)
- Value at risk: about ₹1,07,350

What to do:

- [ ] Contact the customer within an hour of any chargeback warning
- [ ] Keep proof of delivery and communication ready for disputes
- [ ] Resolve the root cause (late or missing delivery) before the dispute window closes

### 5. Many emails need a human to check them: turn on the AI (medium priority)

**15% need review.** Low-confidence emails cannot be routed automatically, so people have to read them first.

Evidence:

- Flagged for review: 44 of 300 emails (15%)
- Average confidence: 81%
- Cloudflare AI is connected (Clef Flash), mode: off

What to do:

- [ ] Connect Cloudflare Workers AI under Rules & AI (free tier is enough for this volume)
- [ ] Use "When unsure" so only the flagged emails are sent to the model
- [ ] Add keyword rules for the phrases that keep landing in Other

### 6. Show refund status before customers ask (medium priority)

**13% about refunds.** Refund questions and open refunds make up a large part of the inbox.

Evidence:

- Refund-related emails: 40 of 300 (13%)
- Refunds pending or requested: 61

What to do:

- [ ] Email or SMS a refund reference and the expected credit date as soon as a refund starts
- [ ] Show refund status on the order page
- [ ] Escalate refunds that pass their promised date

### 7. Validate GSTIN and invoice details at checkout (medium priority)

**35% of document mail.** Customers are asking for invoices to be corrected, which means the details were wrong when they were issued.

Evidence:

- Invoice corrections: 38 of 110 document emails (35%)

What to do:

- [ ] Validate the GSTIN format and checksum before the order is placed
- [ ] Show the invoice name and address for confirmation at checkout
- [ ] Let customers fix invoice details themselves within a few days of the order

### 8. Payments fail or hang too often (medium priority)

**43% of payment mail.** Failed and pending payments leave customers unsure whether they paid, so they write in.

Evidence:

- Failed or pending: 38 of 89 payment emails (43%)
- Most affected methods: UPI (20), Credit Card (18)
- 0 of these are high priority

What to do:

- [ ] Add automatic retry and a fallback payment method after a failure
- [ ] Poll the gateway for pending payments and update the order within minutes
- [ ] Email or SMS a clear "payment received / not received" status
- [ ] Review timeouts on the most affected payment method with your gateway

### 9. High-value orders deserve a senior agent (medium priority)

**15% of problem mail.** Orders of ₹10,000 or more are a visible share of complaints and payment problems.

Evidence:

- Orders of ₹10,000+: 24 of 160 complaint and payment emails (15%)
- Average value: ₹28,162
- 6 of these are high priority

What to do:

- [ ] Escalate any problem on an order above ₹10,000 to a senior agent automatically
- [ ] Confirm high-value payments and deliveries proactively

### 10. Let customers cancel without writing in (medium priority)

**23% of complaints.** Many emails are requests to cancel an order, which a self-serve button could handle.

Evidence:

- Cancellation: 16 of 71 complaints (23%)
- 0 of these are high priority
- Average order value: ₹6,743

What to do:

- [ ] Add a self-serve cancel button until the order is dispatched
- [ ] Show the cancellation cut-off time on the order page
- [ ] Auto-confirm cancellations and refund timelines by email

### 11. Answer common questions without an agent (low priority)

**10% of all mail.** These emails are not complaints, payments or documents: mostly thanks and simple questions an FAQ could answer.

Evidence:

- Unclassified mail: 30 of 300 emails (10%)
- Most common: "question about" (23), "thank you" (7)

What to do:

- [ ] Publish an FAQ for product, availability and opening-hours questions
- [ ] Send an automatic reply with the answer and a link
- [ ] Auto-close thank-you messages instead of routing them to an agent

## Compared with other companies

| Measure | This company | Other companies | Verdict |
|---|---|---|---|
| High-priority share | 12.3% | 15.4% | better |
| Needs human review | 14.7% | 14.8% | similar |
| Negative tone | 50.7% | 67.2% | better |
| Complaints | 23.7% | 35.1% | better |
| Payment problems | 29.7% | 40.4% | better |
| Average confidence | 80.8% | 81.1% | similar |

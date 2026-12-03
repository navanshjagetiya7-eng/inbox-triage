# Acme Commerce: triage report and suggestions

Online store · generated 2026-12-03 08:20 · based on the latest 300 requests

## Summary

| Measure | Value |
|---|---|
| Requests | 300 |
| Complaints / Payments / Receipts / Other | 97 / 103 / 76 / 24 |
| High priority | 18.3% |
| Needs review | 14.3% |
| Negative tone | 60.7% |
| Cloudflare AI involved | 0% |
| Average confidence | 81% |
| Biggest issue | Duplicate charge (payments) |

## Suggestions

### 1. Duplicate charges are common (high priority)

**40% of payment mail.** Customers are being charged twice for one order, which creates urgent, high-emotion mail and refund work.

Evidence:

- Duplicate charge: 41 of 103 payment emails (40%)
- 41 of these are high priority
- Average amount: ₹5,375

What to do:

- [ ] Enforce idempotency keys on payment captures and retries
- [ ] Reconcile duplicate captures daily and auto-refund within 24 hours
- [ ] After a timeout, show one clear payment status instead of letting customers pay again
- [ ] Alert on duplicate webhook events from the payment gateway

### 2. Prepare a chargeback playbook (high priority)

**14% of payment mail.** Customers are going to their bank instead of to you. Each chargeback costs the sale plus a fee.

Evidence:

- Chargebacks: 14 of 103 payment emails (14%)
- Value at risk: about ₹63,610

What to do:

- [ ] Contact the customer within an hour of any chargeback warning
- [ ] Keep proof of delivery and communication ready for disputes
- [ ] Resolve the root cause (late or missing delivery) before the dispute window closes

### 3. Send invoices and receipts automatically (medium priority)

**25% of all mail.** A lot of mail is simply customers asking for a document that the system already has.

Evidence:

- Document requests: 76 of 300 emails (25%)
- GST invoice requests: 15, payment receipt requests: 19

What to do:

- [ ] Email the GST invoice automatically when the order completes
- [ ] Add a self-serve invoice and receipt download to the order page
- [ ] Collect the GSTIN at checkout so invoices are right the first time

### 4. Many emails need a human to check them: turn on the AI (medium priority)

**14% need review.** Low-confidence emails cannot be routed automatically, so people have to read them first.

Evidence:

- Flagged for review: 43 of 300 emails (14%)
- Average confidence: 81%
- Cloudflare AI is connected (Clef Flash), mode: off

What to do:

- [ ] Connect Cloudflare Workers AI under Rules & AI (free tier is enough for this volume)
- [ ] Use "When unsure" so only the flagged emails are sent to the model
- [ ] Add keyword rules for the phrases that keep landing in Other

### 5. Show refund status before customers ask (medium priority)

**14% about refunds.** Refund questions and open refunds make up a large part of the inbox.

Evidence:

- Refund-related emails: 42 of 300 (14%)
- Refunds pending or requested: 63

What to do:

- [ ] Email or SMS a refund reference and the expected credit date as soon as a refund starts
- [ ] Show refund status on the order page
- [ ] Escalate refunds that pass their promised date

### 6. Customers cannot get into their accounts (medium priority)

**15% of complaints.** Login, password and OTP problems are a large share of complaints, and these customers cannot self-serve.

Evidence:

- Account access: 15 of 97 complaints (15%)
- 0 of these are high priority
- Average order value: ₹5,324

What to do:

- [ ] Check SMS/OTP delivery rates with your provider and add an email fallback
- [ ] Offer a magic-link login and a self-serve password reset
- [ ] Show a status banner when OTP delivery is degraded

### 7. Wrong items are being shipped (medium priority)

**12% of complaints.** Customers are receiving a different product, size or colour than they ordered.

Evidence:

- Wrong item: 12 of 97 complaints (12%)
- 0 of these are high priority
- Average order value: ₹1,986

What to do:

- [ ] Add a scan-to-verify step at pick and pack
- [ ] Send a pre-dispatch confirmation with a photo of the packed item for high-value orders
- [ ] Make wrong-item returns pre-paid and instant to protect repeat purchases

### 8. Answer common questions without an agent (low priority)

**8% of all mail.** These emails are not complaints, payments or documents: mostly thanks and simple questions an FAQ could answer.

Evidence:

- Unclassified mail: 24 of 300 emails (8%)
- Most common: "store timings" (11), "thank you" (8), "question about" (5)

What to do:

- [ ] Publish an FAQ for product, availability and opening-hours questions
- [ ] Send an automatic reply with the answer and a link
- [ ] Auto-close thank-you messages instead of routing them to an agent

### 9. Stop sending duplicate receipts (low priority)

**20% of document mail.** Customers receive more than one receipt for the same order and ask which one is valid.

Evidence:

- Duplicate receipts: 15 of 76 document emails (20%)

What to do:

- [ ] Send one receipt per payment and mark re-sends as copies
- [ ] De-duplicate receipt emails by order and transaction id

## Compared with other companies

| Measure | This company | Other companies | Verdict |
|---|---|---|---|
| High-priority share | 18.3% | 13.4% | worse |
| Needs human review | 14.3% | 14.9% | similar |
| Negative tone | 60.7% | 63.9% | better |
| Complaints | 32.3% | 32.2% | similar |
| Payment problems | 34.3% | 38.9% | better |
| Average confidence | 81% | 81.1% | similar |

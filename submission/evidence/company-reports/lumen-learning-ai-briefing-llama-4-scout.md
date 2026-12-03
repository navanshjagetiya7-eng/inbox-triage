# Lumen Learning: AI-written briefing

*Written by Llama 4 Scout 17B on 2026-12-03 09:53 UTC from the figures in the facts section below. AI-written text can be wrong: check every number against the facts.*

## Bottom line
The customer support team at Lumen Learning handled 300 requests, with 11.3% being high priority and 11.7% needing human review. The most important thing to do is to address the high-priority issues, particularly account access problems, which make up 47% of complaints.

## What stands out
* 47% of complaints are about account access issues, with 39 out of 83 complaints.
* 32% of all mail is document requests, with 95 out of 300 emails.
* 22% of payment emails are about duplicate charges, with 22 out of 98 payment emails.

## Do this first
1. Implement automatic invoice and receipt sending to reduce document requests. Why: 32% of all mail (95 of 300 emails) is about document requests.
2. Fix account access issues by adding a magic-link login, self-serve password reset, and SMS/OTP delivery rate checks. Why: 47% of complaints (39 of 83 complaints) are about account access.
3. Enforce idempotency keys on payment captures and retries to prevent duplicate charges. Why: 22% of payment emails (22 of 98 payment emails) are about duplicate charges.
4. Prepare a chargeback playbook to handle chargebacks effectively. Why: 12% of payment emails (12 of 98 payment emails) are about chargebacks.

## Compared with other companies
Lumen Learning's high-priority share is 11.3%, which is better than the average of 19% from other companies. The company's share of emails needing human review is 11.7%, also better than the average of 14.9%. Overall, Lumen Learning's performance is better than or similar to other companies in these metrics.

## Watch-outs
The analysis is based on a sample of 300 requests, which may not be representative of the entire customer base. Additionally, the Cloudflare AI has not been used, with 0% involvement.

---

## Lumen Learning: triage report and suggestions

Online learning (SaaS) · generated 2026-12-03 09:53 · based on the latest 300 requests

### Summary

| Measure | Value |
|---|---|
| Requests | 300 |
| Complaints / Payments / Receipts / Other | 83 / 98 / 95 / 24 |
| High priority | 11.3% |
| Needs review | 11.7% |
| Negative tone | 54.3% |
| Cloudflare AI involved | 0% |
| Average confidence | 81.4% |
| Biggest issue | Account access (complaints) |

### Suggestions

#### 1. Send invoices and receipts automatically (high priority)

**32% of all mail.** A lot of mail is simply customers asking for a document that the system already has.

Evidence:

- Document requests: 95 of 300 emails (32%)
- GST invoice requests: 35, payment receipt requests: 20

What to do:

- [ ] Email the GST invoice automatically when the order completes
- [ ] Add a self-serve invoice and receipt download to the order page
- [ ] Collect the GSTIN at checkout so invoices are right the first time

#### 2. Customers cannot get into their accounts (high priority)

**47% of complaints.** Login, password and OTP problems are a large share of complaints, and these customers cannot self-serve.

Evidence:

- Account access: 39 of 83 complaints (47%)
- 0 of these are high priority
- Average order value: ₹7,369

What to do:

- [ ] Check SMS/OTP delivery rates with your provider and add an email fallback
- [ ] Offer a magic-link login and a self-serve password reset
- [ ] Show a status banner when OTP delivery is degraded

#### 3. Duplicate charges are common (high priority)

**22% of payment mail.** Customers are being charged twice for one order, which creates urgent, high-emotion mail and refund work.

Evidence:

- Duplicate charge: 22 of 98 payment emails (22%)
- 22 of these are high priority
- Average amount: ₹5,523

What to do:

- [ ] Enforce idempotency keys on payment captures and retries
- [ ] Reconcile duplicate captures daily and auto-refund within 24 hours
- [ ] After a timeout, show one clear payment status instead of letting customers pay again
- [ ] Alert on duplicate webhook events from the payment gateway

#### 4. Prepare a chargeback playbook (high priority)

**12% of payment mail.** Customers are going to their bank instead of to you. Each chargeback costs the sale plus a fee.

Evidence:

- Chargebacks: 12 of 98 payment emails (12%)
- Value at risk: about ₹47,881

What to do:

- [ ] Contact the customer within an hour of any chargeback warning
- [ ] Keep proof of delivery and communication ready for disputes
- [ ] Resolve the root cause (late or missing delivery) before the dispute window closes

#### 5. Show refund status before customers ask (medium priority)

**15% about refunds.** Refund questions and open refunds make up a large part of the inbox.

Evidence:

- Refund-related emails: 45 of 300 (15%)
- Refunds pending or requested: 73

What to do:

- [ ] Email or SMS a refund reference and the expected credit date as soon as a refund starts
- [ ] Show refund status on the order page
- [ ] Escalate refunds that pass their promised date

#### 6. Payments fail or hang too often (medium priority)

**43% of payment mail.** Failed and pending payments leave customers unsure whether they paid, so they write in.

Evidence:

- Failed or pending: 42 of 98 payment emails (43%)
- Most affected methods: UPI (22), Credit Card (20)
- 0 of these are high priority

What to do:

- [ ] Add automatic retry and a fallback payment method after a failure
- [ ] Poll the gateway for pending payments and update the order within minutes
- [ ] Email or SMS a clear "payment received / not received" status
- [ ] Review timeouts on the most affected payment method with your gateway

#### 7. Many emails need a human to check them: turn on the AI (medium priority)

**12% need review.** Low-confidence emails cannot be routed automatically, so people have to read them first.

Evidence:

- Flagged for review: 35 of 300 emails (12%)
- Average confidence: 81%
- Cloudflare AI is connected (Clef Flash), mode: off

What to do:

- [ ] Connect Cloudflare Workers AI under Rules & AI (free tier is enough for this volume)
- [ ] Use "When unsure" so only the flagged emails are sent to the model
- [ ] Add keyword rules for the phrases that keep landing in Other

#### 8. Validate GSTIN and invoice details at checkout (medium priority)

**31% of document mail.** Customers are asking for invoices to be corrected, which means the details were wrong when they were issued.

Evidence:

- Invoice corrections: 29 of 95 document emails (31%)

What to do:

- [ ] Validate the GSTIN format and checksum before the order is placed
- [ ] Show the invoice name and address for confirmation at checkout
- [ ] Let customers fix invoice details themselves within a few days of the order

#### 9. Let customers cancel without writing in (medium priority)

**22% of complaints.** Many emails are requests to cancel an order, which a self-serve button could handle.

Evidence:

- Cancellation: 18 of 83 complaints (22%)
- 0 of these are high priority
- Average order value: ₹11,056

What to do:

- [ ] Add a self-serve cancel button until the order is dispatched
- [ ] Show the cancellation cut-off time on the order page
- [ ] Auto-confirm cancellations and refund timelines by email

#### 10. Product quality is generating complaints (medium priority)

**12% of complaints.** Products stopping working or falling short of expectations are a visible share of complaints.

Evidence:

- Product quality: 10 of 83 complaints (12%)
- 0 of these are high priority
- Average order value: ₹3,268

What to do:

- [ ] Share the top affected products with sourcing and QA
- [ ] Create a one-click warranty claim flow
- [ ] Pause promotion of products with repeated quality complaints

#### 11. Answer common questions without an agent (low priority)

**8% of all mail.** These emails are not complaints, payments or documents: mostly thanks and simple questions an FAQ could answer.

Evidence:

- Unclassified mail: 24 of 300 emails (8%)
- Most common: "question about" (17), "thank you" (7)

What to do:

- [ ] Publish an FAQ for product, availability and opening-hours questions
- [ ] Send an automatic reply with the answer and a link
- [ ] Auto-close thank-you messages instead of routing them to an agent

### Compared with other companies

| Measure | This company | Other companies | Verdict |
|---|---|---|---|
| High-priority share | 11.3% | 19% | better |
| Needs human review | 11.7% | 14.9% | better |
| Negative tone | 54.3% | 70.1% | better |
| Complaints | 27.7% | 33.7% | better |
| Payment problems | 32.7% | 45% | better |
| Average confidence | 81.4% | 81.6% | similar |

# Acme Commerce: AI-written briefing

*Written by Llama 3.3 70B (fast) on 2026-12-03 08:40 UTC from the figures in the facts section below. AI-written text can be wrong: check every number against the facts.*

## Bottom line
The customer support team is dealing with a high volume of urgent and negative emails, with 24.4% of emails being high priority and 68.3% having a negative tone. The most important thing to do is to address the issue of duplicate charges, which accounts for 54% of payment emails and is causing a significant amount of urgent and high-emotion mail.

## What stands out
* 54% of payment emails are related to duplicate charges, which is a significant issue that needs to be addressed.
* 18% of payment emails are related to chargebacks, which can result in significant financial losses.
* 68% of all emails have a negative tone, indicating a high level of customer frustration and dissatisfaction.

## Do this first
1. Enforce idempotency keys on payment captures and retries to prevent duplicate charges. Why: 54% of payment emails are related to duplicate charges, which is a significant issue that needs to be addressed.
2. Create a dedicated urgent queue with a one-hour first-response target to handle high-priority emails. Why: 24% of emails are high priority and require immediate attention.
3. Send proactive tracking updates at dispatch and whenever a delivery slips to reduce delivery-related complaints. Why: 28% of complaints are related to delivery problems.
4. Connect Cloudflare Workers AI under Rules & AI to help route emails and reduce the need for human review. Why: 17% of emails need human review, which can be time-consuming and inefficient.

## Compared with other companies
Compared to other companies, Acme Commerce has a higher share of high-priority emails (24.4% vs 7.7%) and a higher percentage of complaints (39% vs 30.1%). However, the company has a lower percentage of payment problems (34.1% vs 39.4%) and similar average confidence levels (80% vs 79.9%).

## Watch-outs
The data is based on a relatively small sample of 82 requests, which may not be representative of the overall customer support experience. Additionally, the Cloudflare AI is currently not involved in the email routing process, which may limit the effectiveness of the support team.

---

## Acme Commerce: triage report and suggestions

Online store · generated 2026-12-03 08:40 · based on the latest 82 requests

### Summary

| Measure | Value |
|---|---|
| Requests | 82 |
| Complaints / Payments / Receipts / Other | 32 / 28 / 14 / 8 |
| High priority | 24.4% |
| Needs review | 17.1% |
| Negative tone | 68.3% |
| Cloudflare AI involved | 0% |
| Average confidence | 80% |
| Biggest issue | Duplicate charge (payments) |

### Suggestions

#### 1. Duplicate charges are common (high priority)

**54% of payment mail.** Customers are being charged twice for one order, which creates urgent, high-emotion mail and refund work.

Evidence:

- Duplicate charge: 15 of 28 payment emails (54%)
- 15 of these are high priority
- Average amount: ₹6,863

What to do:

- [ ] Enforce idempotency keys on payment captures and retries
- [ ] Reconcile duplicate captures daily and auto-refund within 24 hours
- [ ] After a timeout, show one clear payment status instead of letting customers pay again
- [ ] Alert on duplicate webhook events from the payment gateway

#### 2. Prepare a chargeback playbook (high priority)

**18% of payment mail.** Customers are going to their bank instead of to you. Each chargeback costs the sale plus a fee.

Evidence:

- Chargebacks: 5 of 28 payment emails (18%)
- Value at risk: about ₹12,612

What to do:

- [ ] Contact the customer within an hour of any chargeback warning
- [ ] Keep proof of delivery and communication ready for disputes
- [ ] Resolve the root cause (late or missing delivery) before the dispute window closes

#### 3. Follow up after resolving a complaint (medium priority)

**68% negative tone.** Most mail is upset or frustrated, so how a case is closed matters as much as how fast.

Evidence:

- Negative tone: 56 of 82 emails (68%)

What to do:

- [ ] Send a short satisfaction check after each resolved complaint
- [ ] Offer an apology credit for repeat or long-running issues
- [ ] Reply within the hour to the most negative messages

#### 4. Give urgent mail its own fast lane (medium priority)

**24% high priority.** A fifth or more of incoming mail is urgent, so it should not wait in the same queue as everything else.

Evidence:

- High priority: 20 of 82 emails (24%)
- Biggest causes: Duplicate charge (15), Chargeback (5)

What to do:

- [ ] Create a dedicated urgent queue with a one-hour first-response target
- [ ] Notify the on-duty lead instantly for chargeback, legal and fraud wording
- [ ] Fix the top causes above so fewer emails become urgent

#### 5. Send invoices and receipts automatically (medium priority)

**17% of all mail.** A lot of mail is simply customers asking for a document that the system already has.

Evidence:

- Document requests: 14 of 82 emails (17%)
- GST invoice requests: 3, payment receipt requests: 3

What to do:

- [ ] Email the GST invoice automatically when the order completes
- [ ] Add a self-serve invoice and receipt download to the order page
- [ ] Collect the GSTIN at checkout so invoices are right the first time

#### 6. Many emails need a human to check them: turn on the AI (medium priority)

**17% need review.** Low-confidence emails cannot be routed automatically, so people have to read them first.

Evidence:

- Flagged for review: 14 of 82 emails (17%)
- Average confidence: 80%
- Cloudflare AI is connected (Clef Flash), mode: off

What to do:

- [ ] Connect Cloudflare Workers AI under Rules & AI (free tier is enough for this volume)
- [ ] Use "When unsure" so only the flagged emails are sent to the model
- [ ] Add keyword rules for the phrases that keep landing in Other

#### 7. Delivery problems drive your complaints (medium priority)

**28% of complaints.** Late, missing or untraceable orders are the single biggest reason customers write in.

Evidence:

- Delivery & shipping: 9 of 32 complaints (28%)
- 0 of these are high priority
- Average order value: ₹3,736

What to do:

- [ ] Send proactive tracking updates at dispatch and whenever a delivery slips
- [ ] Review courier performance and promised delivery dates for the slowest routes
- [ ] Auto-reply to "where is my order" mail with a live tracking link and a new date
- [ ] Offer a small goodwill credit when a promised date is missed

#### 8. Wrong items are being shipped (medium priority)

**19% of complaints.** Customers are receiving a different product, size or colour than they ordered.

Evidence:

- Wrong item: 6 of 32 complaints (19%)
- 0 of these are high priority
- Average order value: ₹16,911

What to do:

- [ ] Add a scan-to-verify step at pick and pack
- [ ] Send a pre-dispatch confirmation with a photo of the packed item for high-value orders
- [ ] Make wrong-item returns pre-paid and instant to protect repeat purchases

#### 9. Let customers cancel without writing in (medium priority)

**16% of complaints.** Many emails are requests to cancel an order, which a self-serve button could handle.

Evidence:

- Cancellation: 5 of 32 complaints (16%)
- 0 of these are high priority
- Average order value: ₹2,808

What to do:

- [ ] Add a self-serve cancel button until the order is dispatched
- [ ] Show the cancellation cut-off time on the order page
- [ ] Auto-confirm cancellations and refund timelines by email

#### 10. Answer common questions without an agent (low priority)

**10% of all mail.** These emails are not complaints, payments or documents: mostly thanks and simple questions an FAQ could answer.

Evidence:

- Unclassified mail: 8 of 82 emails (10%)
- Most common: "thank you" (4), "store timings" (3), "question about" (1)

What to do:

- [ ] Publish an FAQ for product, availability and opening-hours questions
- [ ] Send an automatic reply with the answer and a link
- [ ] Auto-close thank-you messages instead of routing them to an agent

### Compared with other companies

| Measure | This company | Other companies | Verdict |
|---|---|---|---|
| High-priority share | 24.4% | 7.7% | worse |
| Needs human review | 17.1% | 17.1% | similar |
| Negative tone | 68.3% | 61% | worse |
| Complaints | 39% | 30.1% | worse |
| Payment problems | 34.1% | 39.4% | better |
| Average confidence | 80% | 79.9% | similar |


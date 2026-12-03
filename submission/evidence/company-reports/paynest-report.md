# PayNest: triage report and suggestions

Payments app · generated 2026-12-03 08:20 · based on the latest 300 requests

## Summary

| Measure | Value |
|---|---|
| Requests | 300 |
| Complaints / Payments / Receipts / Other | 44 / 200 / 39 / 17 |
| High priority | 22.3% |
| Needs review | 9.3% |
| Negative tone | 72% |
| Cloudflare AI involved | 0% |
| Average confidence | 82.3% |
| Biggest issue | Payment failed (payments) |

## Suggestions

### 1. Payments fail or hang too often (high priority)

**51% of payment mail.** Failed and pending payments leave customers unsure whether they paid, so they write in.

Evidence:

- Failed or pending: 101 of 200 payment emails (51%)
- Most affected methods: Credit Card (61), UPI (40)
- 0 of these are high priority

What to do:

- [ ] Add automatic retry and a fallback payment method after a failure
- [ ] Poll the gateway for pending payments and update the order within minutes
- [ ] Email or SMS a clear "payment received / not received" status
- [ ] Review timeouts on the most affected payment method with your gateway

### 2. Duplicate charges are common (high priority)

**26% of payment mail.** Customers are being charged twice for one order, which creates urgent, high-emotion mail and refund work.

Evidence:

- Duplicate charge: 52 of 200 payment emails (26%)
- 52 of these are high priority
- Average amount: ₹2,524

What to do:

- [ ] Enforce idempotency keys on payment captures and retries
- [ ] Reconcile duplicate captures daily and auto-refund within 24 hours
- [ ] After a timeout, show one clear payment status instead of letting customers pay again
- [ ] Alert on duplicate webhook events from the payment gateway

### 3. Customers cannot get into their accounts (high priority)

**50% of complaints.** Login, password and OTP problems are a large share of complaints, and these customers cannot self-serve.

Evidence:

- Account access: 22 of 44 complaints (50%)
- 0 of these are high priority
- Average order value: ₹3,301

What to do:

- [ ] Check SMS/OTP delivery rates with your provider and add an email fallback
- [ ] Offer a magic-link login and a self-serve password reset
- [ ] Show a status banner when OTP delivery is degraded

### 4. Follow up after resolving a complaint (medium priority)

**72% negative tone.** Most mail is upset or frustrated, so how a case is closed matters as much as how fast.

Evidence:

- Negative tone: 216 of 300 emails (72%)

What to do:

- [ ] Send a short satisfaction check after each resolved complaint
- [ ] Offer an apology credit for repeat or long-running issues
- [ ] Reply within the hour to the most negative messages

### 5. Give urgent mail its own fast lane (medium priority)

**22% high priority.** A fifth or more of incoming mail is urgent, so it should not wait in the same queue as everything else.

Evidence:

- High priority: 67 of 300 emails (22%)
- Biggest causes: Duplicate charge (52), Chargeback (15)

What to do:

- [ ] Create a dedicated urgent queue with a one-hour first-response target
- [ ] Notify the on-duty lead instantly for chargeback, legal and fraud wording
- [ ] Fix the top causes above so fewer emails become urgent

### 6. Show refund status before customers ask (medium priority)

**19% about refunds.** Refund questions and open refunds make up a large part of the inbox.

Evidence:

- Refund-related emails: 57 of 300 (19%)
- Refunds pending or requested: 120

What to do:

- [ ] Email or SMS a refund reference and the expected credit date as soon as a refund starts
- [ ] Show refund status on the order page
- [ ] Escalate refunds that pass their promised date

### 7. Protect your best customers (medium priority)

**57% of complaints.** More than half of the complaints come from Loyal and VIP customers, who are the costliest to lose.

Evidence:

- Loyal or VIP: 25 of 44 complaints (57%)
- Average order value: ₹3,060

What to do:

- [ ] Route Loyal and VIP customers to a priority queue
- [ ] Give agents authority to resolve their cases without approval
- [ ] Have a manager follow up personally on unresolved cases

## Compared with other companies

| Measure | This company | Other companies | Verdict |
|---|---|---|---|
| High-priority share | 22.3% | 12.1% | worse |
| Needs human review | 9.3% | 16.6% | better |
| Negative tone | 72% | 60.1% | worse |
| Complaints | 14.7% | 38.1% | better |
| Payment problems | 66.7% | 28.1% | worse |
| Average confidence | 82.3% | 80.6% | similar |

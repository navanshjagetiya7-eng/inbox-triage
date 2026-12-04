# Inbox Triage

A live email-triage dashboard built with Rust, Axum and Server-Sent Events. Incoming emails are sorted into
**Complaints / Payments / Receipts / Other**, with sub-categories, priority, sentiment and a confidence score.
The inbox is simulated (random demo emails) so the app runs with no setup. It serves several **companies**, each
with its own inbox, traffic, numbers and suggestions (see [Companies and suggestions](#companies-and-suggestions)).
An optional AI-written briefing turns a company's figures into a short management summary (see
[AI-written briefing](#ai-written-briefing)).

## Live demo

<https://inbox-triage-sgrv.onrender.com> — free Render instance, so the first load after inactivity can take ~50 seconds.

## Run

```bash
cargo run            # http://localhost:4000   (PORT=4001 to change)
cargo test           # 67 tests
```

Needs Rust 1.88 or newer (edition 2024 dependency minimum).

## Screens

| Screen | What it does |
|---|---|
| Live flow | Emails leave the shared inbox and land in a sub-category; pause, speed, burst, reset. Above the diagram, the **message box** (see below) |
| Inbox | Every request in the buffer with lane, priority, "classified by" and review filters |
| Rules & AI | The keyword rules, and the Cloudflare Workers AI settings, test button and usage meter |
| Insights | Lane mix, priority, sentiment, top routes, order value, confidence, who decided, arrivals |
| Suggestions | Per-company suggestions worked out from that company's own requests, an overview of every company, a comparison with the other companies, a downloadable report, and an optional AI-written briefing |

The company switcher in the top bar changes which company every screen shows. The **Aa** button next to it switches
between three text sizes (Normal, Large, Extra large); the choice is remembered in the browser.

## Message box

On the Live flow screen, type what a customer might write and press **Route this message** (or Ctrl+Enter). It goes
through the same pipeline as every other email, into the selected company's inbox, and the box answers:
where it is going (`Payments › Duplicate charge`), priority, tone, confidence, who decided, the words that decided it,
the urgent words, and what happens next. Tick **Preview only** to get the answer without adding it to the inbox.
An amount (₹/Rs/INR), order id, transaction id, GSTIN and payment method are read from the text when present;
anything missing stays empty. Messages are 3 to 4,000 characters.

## Companies and suggestions

Four demo companies start with the app: **Acme Commerce** (online store), **FreshBasket** (grocery delivery),
**PayNest** (payments app) and **Lumen Learning** (online learning). Each generates its own kind of mail: grocery is
mostly delivery and missing-item complaints, the payments app is mostly failed payments and account access, and so
on. Add or remove companies on the Suggestions screen (at most 12; the last one cannot be removed).

Suggestions (`src/advisor.rs`) are plain rules over one company's latest requests (up to 300), so each one can be
explained and shown with the numbers that triggered it. Each has a priority, the evidence, and a checklist of
actions. Examples: delivery problems above 25 % of complaints, duplicate charges above 20 % of payment mail,
failed or pending payments above 30 %, document requests above 15 % of all mail, review backlog above 10 %,
and AI tuning advice when the AI is often unsure. Suggestions are ranked by priority, then by the share of all mail
they affect. A company needs at least 20 requests before it gets any. The Suggestions screen also compares each
company with the average of the others, and **Download report** saves the same content as Markdown.

## AI-written briefing

On the Suggestions screen, **Write briefing with AI** turns the rule-based report into a short briefing: bottom line,
what stands out, do this first, comparison and watch-outs. It is optional and needs Cloudflare credentials.

- The **report writer** is a separate setting from the routing model. The default is Llama 3.3 70B
  (`@cf/meta/llama-3.3-70b-instruct-fp8-fast`); Llama 4 Scout is cheaper. Clef decision models are refused because
  they cannot write prose.
- It receives **only aggregate figures** from the rule-based report: counts, shares, suggestion headlines and
  checklists. No email subject, body, name or address is sent.
- Every number in the reply is looked up in those figures, including rounded forms. Numbers that cannot be matched
  are shown in a warning above the briefing and listed in the download.
- The page labels the text AI-written and the download appends the rule-based report it came from. Nothing reads the
  briefing back: it changes no routing, count or suggestion.
- It needs at least 20 requests, uses the same daily Neuron budget and 20-calls-a-minute window as routing, and costs
  about 80 to 143 Neurons a briefing (measured). It has a 60-second timeout and at most 900 output tokens.

## How classification works

1. **Keyword rules** (`src/classifier.rs`) run first: instant and free. A lane needs at least 2 points of
   keyword evidence, otherwise the email goes to **Other**.
2. **Cloudflare Workers AI** (`src/ai.rs`, optional) gives a second opinion when the rules are unsure
   (lane Other, or confidence below 78 %), or on every email in `always` mode. Its answer is used only above a
   minimum probability, and only when it agrees with the rules, the rules had no answer, or the AI is more
   confident. If the AI confidently disagrees but the rules are more confident, the rules result is kept **and the
   email is flagged for review**. Every email shows who decided (`rules`, `rules+ai` or `ai`).

## Cloudflare Workers AI (free tier)

The free plan includes 10,000 Neurons per day. The default model, **Clef Flash**
(`@cf/cloudflare/clef-flash`), is a decision model that returns real per-option probabilities and costs about
4 Neurons per email (measured: about 1,250 input tokens per call). The app keeps its own estimate of the day's Neurons and stops calling the AI at
`AI_DAILY_NEURON_BUDGET` (default 9000), at most 20 calls per minute.

1. Cloudflare dashboard → **Workers AI** → **Use REST API** → create a Workers AI API token and copy your Account ID.
2. Either open **Rules & AI** in the app and paste them in (kept in memory only), or copy `.env.example` to `.env`:

```env
CF_ACCOUNT_ID=your-account-id
CF_API_TOKEN=your-token
CF_MODEL=clef-flash        # clef | clef-flash | clef-omni | any @cf/... chat model
CF_REPORT_MODEL=@cf/meta/llama-3.3-70b-instruct-fp8-fast   # writes the briefing; Scout is cheaper
AI_MODE=fallback           # off | fallback | always
```

Press **Test connection** to verify. Real environment variables override `.env`.
If you already use `wrangler` or Cloudflare's examples, the standard `CLOUDFLARE_ACCOUNT_ID` and
`CLOUDFLARE_API_TOKEN` variables are picked up automatically (`CF_*` wins when both are set).

Credentials alone never switch the AI on. Every company's inbox keeps generating mail, so asking the AI on each
uncertain email would use the free daily allowance in a couple of hours. Choose **When unsure** or **Every email**
under Rules & AI, or set `AI_MODE`. The AI settings, budget and usage are shared by all companies.

| Setting | Default | Meaning |
|---|---|---|
| `AI_MODE` | `off` | when the AI is asked: `off`, `fallback` (rules unsure) or `always` |
| `AI_MIN_CONFIDENCE` | `0.55` | the AI answer is ignored below this probability |
| `AI_DAILY_NEURON_BUDGET` | `9000` | stop calling the AI after this many estimated Neurons per UTC day |
| `CF_REPORT_MODEL` | `@cf/meta/llama-3.3-70b-instruct-fp8-fast` | chat model that writes the briefing; Llama 4 Scout is a cheaper alternative |
| `CF_API_BASE` | `https://api.cloudflare.com/client/v4` | for tests and proxies |

The token is never logged, serialized or returned by the API.

## API

| Endpoint | |
|---|---|
| `GET /api/companies` | every company with its request, high-priority and review counts |
| `POST /api/companies` | add one: `{ "name": "...", "profile": "ecommerce" \| "grocery" \| "fintech" \| "saas" }` |
| `DELETE /api/companies/{id}` | remove one (not the last) |
| `GET /api/profiles` | the industry profiles a company can use |
| `GET /api/companies/{id}/state` | that company's emails, stats, simulation |
| `POST /api/companies/{id}/control` | `pause`, `resume`, `speed`, `burst`, `reset` for that company |
| `GET /api/companies/{id}/advice` | suggestions, summary and comparison for that company |
| `GET /api/companies/{id}/report.md` | the same as a Markdown download |
| `POST /api/companies/{id}/report/ai` | write the AI briefing: aggregate figures only; 409 below 20 requests or without credentials; 429/502 on budget, rate limit or model error |
| `POST /api/companies/{id}/messages` | route a typed message: `message`, optional `subject`, `name`, `email`, `preview`; returns `{ added, company, email, explanation }` |
| `GET /api/overview` | summary and top three suggestions for every company |
| `GET /api/events` | SSE: `email:new`, `simulation`, `reset` (each names its `companyId`), `company:added`, `company:removed` |
| `GET /api/rules` | the rule tables (lanes, categories, hints, patterns) |
| `GET /api/ai` | AI status, model catalog, report model, usage |
| `POST /api/ai/config` | `accountId`, `apiToken`, `model`, `reportModel`, `mode`, `minConfidence`, `dailyBudget`, `clearToken` |
| `POST /api/ai/test` | classify a sample with the current settings |

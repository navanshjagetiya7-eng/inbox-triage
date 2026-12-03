# Inbox Triage: demonstration script (about 6 minutes)

Companion to `4_Presentation.pdf` (slides 6 to 8). Every expected result below was produced by the running app with
AI mode **Off** (keyword rules only), so the core demo works without a Cloudflare account or internet. The one optional
step that needs a token is the AI-written briefing in section 3.

## Before you start (once)

1. Unzip `1_Prototype/Inbox-Triage-Prototype.zip`, double-click `run.bat` (Windows) and open <http://localhost:4000>.
   No account, token or `.env` file is needed. See `START-HERE.md` in the package for other systems.
2. Open **Rules & AI** and check the mode is **Off**. On **Live flow**, the **Pause** button stops the simulated mail if you want a still inbox.

## 1. The problem and the inbox (1 min)

- Open **Inbox**. Say: one mixed stream; each row shows lane, category, priority, tone, confidence and whether a person should read it.
- Click one row: the drawer shows *decided by*, the matched phrase and the next step.
- Point at the **review** flag: "anything the system is unsure about goes to a person."

## 2. Type a message and see where it goes (2 min)

On **Live flow**, find the **Try it** box (the message box). Paste each message and press **Route this message** (Ctrl+Enter).
Tick *Preview only* if you do not want it added to the inbox.

| # | Message | Expected route | Say |
|---|---|---|---|
| 1 | `I was charged twice for order ORD-100200, please refund immediately` | Payments › Duplicate charge · High · Negative · Keyword rules · about 80 % | Money problem, so it is high priority; reason is the phrase "charged twice" |
| 2 | `Please send me the GST invoice for my order ORD-100311, my GSTIN is 27ABCDE1234F1Z5` | Receipts › GST invoice · Low · about 85 % | Order id and GSTIN are read from the text |
| 3 | `My parcel never arrived and the tracking has not moved for a week` | Complaints › Delivery & shipping · Medium · Negative | |
| 4 | `Thanks a lot, the team was very helpful` | Other › Unclassified · Positive · **flagged for review** | Not forced into a lane |

Confidence shown is a heuristic and can differ by a point or two between runs (message id offset).

### Show the limits honestly (1 min)

| # | Message | What happens | Say |
|---|---|---|---|
| 5 | `What is a chargeback? I am just curious how it works` | Payments › Chargeback · High · **not flagged** | Keyword present, intent absent: the main weakness of rules. The AI, when asked about every message, disagrees and sends it to a person |
| 6 | `Bhai mera paisa kat gaya do baar, jaldi wapas karo` | Other › Unclassified · **flagged** | Hinglish: no English keyword. In the held-out test the AI fixed the Hinglish case |

(Optional, needs your own Cloudflare token: Rules & AI → set mode to *AI on every message* → **Test connection** → repeat 5 and 6.)

## 3. One tool, several companies (1 min)

- Use the company switcher: **FreshBasket** (grocery) and **PayNest** (fintech). Open **Suggestions**: each company gets different advice, each with the numbers it was computed from, a checklist and a comparison with the other companies.
- Click **Download report** for the Markdown report of the selected company.
- **Optional (needs your own Cloudflare token):** open **Rules & AI** → **Report writer** → choose **Llama 3.3 70B** (or Llama 4 Scout, cheaper), connect; on **Suggestions** press **Write briefing with AI**. Expect five sections (bottom line, what stands out, do this first, comparison, watch-outs), at most four actions, and no number warning when every figure matches the facts. Try **Copy**, **Download .md** and **Save as PDF**. It takes about 6–13 s and costs about 80–143 Neurons. Below 20 requests the button explains why it cannot run.

## 4. Evidence and close (1 min)

- Held-out test, 42 new messages written before running: rules only **69.0%**, AI when unsure **78.6%**, AI on every message **81.0%**. The AI fixed 5 answers and broke 0.
- Wrong answers not flagged for a person: **6** (rules only), **5** (AI when unsure), **0** (AI on every message).
- 67 automated tests; prompt-injection probes caused no leak.
- AI briefing: three saved live briefings (two 70B, one Scout), five fixed sections, every number found in the facts; the rule-based report is appended to every download.
- Value case is a formula with assumptions, break-even about 17 % unnoticed misroutes at 60 s per email; recommendation: four-week shadow pilot.

## Likely questions

| Question | Short answer |
|---|---|
| Is this agentic? | It is an AI-assisted copilot with a human in the loop. The AI can only choose among fixed options and cannot act. Agentic actions are roadmap phase 4, with approvals. |
| Why keyword rules first? | Free, instant, explainable; they handle the clear majority. The AI is a second opinion for what the rules cannot read. |
| What if the AI is wrong? | Closed options, a 55 % minimum probability, never over a more confident rule, and a confident disagreement goes to a person. On the held-out set it fixed 5 answers and broke 0; this is a small set. |
| Privacy? | AI is off by default. When on, only the subject and first 1,500 characters go to Cloudflare, which states that Workers AI does not train on customer content. Real data would need redaction, notice, retention rules and an agreement first. |
| Cost? | About 4.3 Neurons per email; 10,000 free per day (about 2,300 emails); 100,000 emails a month is about $1.43. A briefing is about 125 Neurons (80–143 measured); 10 a day is about 1,250, still inside the free tier. |
| Why a 70B model for the report? | The briefing is prose, not a label, so writing quality matters. It is a separate setting from routing, sees aggregate figures only, and costs about 125 Neurons a briefing; Llama 4 Scout is a cheaper alternative. |
| Can the briefing invent numbers? | It is told to use only the facts; every number in its text is looked up in the facts, and unmatched numbers are shown in a warning. The check proves copying, not understanding, so a person reads it and the rule-based report is appended. |
| What did you do yourself? | See section 6 of `5_AI_Use_Declaration.pdf` (to be completed by the student). |
| Is the data real? | No. All mail is simulated or typed by hand. |

# Inbox Triage: final submission package

PGDM 2025-27, Semester III, IILM-AHL Jaipur · *Agentic & Generative AI Applications for Business* · individual project

| Item (faculty list) | File | Notes |
|---|---|---|
| i. Demonstrable prototype | `1_Prototype/Inbox-Triage-Prototype.zip` (same files unzipped in `1_Prototype/Inbox-Triage-Prototype/`) | Locally runnable: unzip, double-click `run.bat`, open <http://localhost:4000>. Sample data included, no account, no credentials. Instructions: `START-HERE.md` inside |
| ii. Project report (sections i to xi) | `2_Project_Report.pdf` | 26 pages, structure as recommended by the faculty |
| iii. Technical appendix | `3_Technical_Appendix.pdf` | 20 pages: prompt and workflow versions, architecture, configuration, data dictionary, test log, limitations, API list |
| iv. Presentation / demonstration | `4_Presentation.pdf` (16 slides) and `4_Demo_Script.md` (6-minute live demo, every expected result checked) | The faculty text for item iv was cut off in the pasted brief; it was read as a presentation and demonstration (problem, solution, demonstration, evidence, risks and controls, value, next steps). **Confirm against the original brief.** |
| v. AI-use declaration | `5_AI_Use_Declaration.pdf` | 6 pages: tools and models, how used, key prompts and workflows, verification, student contribution |
| Evidence | `evidence/` | Held-out test set and results (CSV, JSON), the scripts that produce them, prompt-injection probes, per-company reports, AI-written briefing samples (Llama 3.3 70B and Llama 4 Scout), screenshots |
| Editable sources | `editable/` | The four documents as HTML with the same content. Click and type over any yellow field in a browser, or run `python fill-details.py "Name" "Roll" "Faculty"`; then Print to PDF (instructions in the script) |

## To complete before submitting (cannot be known from the project)

1. **Student name, roll number, faculty name**: yellow fields on the covers and in the declaration.
2. **Declaration section 6 ("student's own contribution")** and the signature and date: only the student can write these. Section 4a gives paraphrased prompts; replace them with the original wording from your chat history.
3. **Item iv**: check what the faculty actually asked for (see above).
4. **Model names** in the declaration: the tool model reported (`anthropic/claude-sonnet-5-5`) and the app's report writer (`@cf/meta/llama-3.3-70b-instruct-fp8-fast`). Confirm both in your own settings.
5. **Base code licence**: the application started from `github.com/Kashishtanwani/inbox-triage`, which has no licence file. It is credited everywhere; ask the author before publishing it.
6. **Assumptions in the value case** (1,000 emails a day, 60 s of manual triage per email, ₹300 per agent hour, review and audit shares) are placeholders to be replaced with the company's own figures.

## What is and is not claimed

- Prototype scope: human-in-the-loop AI-assisted triage. Keyword rules decide; an optional Cloudflare Workers AI decision model (Clef Flash) gives a second opinion; it cannot act. Agentic actions are a later roadmap phase, not built.
- Optional AI-written briefing: a separate report writer (Llama 3.3 70B) turns the figures already on screen into a short manager's briefing. It receives figures only, every number in its output is checked against those figures, and unverified numbers are labelled. It is a draft, not an action; the report uses the three saved runs (Acme, PayNest, Lumen) as its samples.
- No real customer data; hosted demo at <https://inbox-triage-sgrv.onrender.com> (free tier, spins down when idle); no measured time saving.
- Held-out test (42 messages, written before running, not tuned): rules only 29/42, rules + AI when unsure 33/42, rules + AI on every message 34/42. The earlier 100 % figure comes from the system's own templates and is only an upper bound. The set is small, English-centred and was written by the same author that built the rules.

# Inbox Triage: prototype package

A live email-triage dashboard. Incoming customer email is sorted into Complaints, Payments, Receipts or Other, shown
live, explained in plain words, and turned into suggestions for each company. Everything runs on your own computer.

## 1. Run it (2 minutes, Windows)

1. Unzip the package anywhere.
2. Double-click **`run.bat`**. A window opens and your browser goes to **http://localhost:4000**.
3. Close the window to stop it.

No account, no internet connection and no password are needed. The mail is simulated and the AI is **off**.

Other ways to run:

| You have | Do this |
|---|---|
| Another program on port 4000 | `set PORT=4001` then `run.bat` |
| macOS or Linux, or you want to rebuild | Install Rust 1.85+ (https://rustup.rs), then `cargo run` in this folder |
| Want to run the tests | `cargo test` (67 tests, about 10 seconds after the first build) |

If the page is blank, check that the black window is still open and says `Inbox Triage running at ...`.

## 2. Five-minute tour

1. **Live flow**: watch four companies' mail arrive. Pause with the button, change speed, press *Burst +5*.
2. **Try a message** (box above the flow diagram): press the *Charged twice* example, then *Route this message*.
   You get the lane, category, priority, tone, confidence, the words that decided it, and what happens next.
   Tick *Preview only* to see the answer without adding it to the inbox.
3. **Company switcher** (top right): change company; everything on every screen changes with it.
4. **Suggestions**: per-company suggestions with evidence and a checklist, a comparison with the other companies,
   *Download report* (Markdown), and an optional *Write briefing with AI* (needs your own Cloudflare token, see below).
5. **Aa button** (top bar): three text sizes.
6. **Inbox**, **Rules & AI**, **Insights**: all requests with filters, the routing rules, and live charts.

`sample-data/messages-to-try.csv` has 42 ready-made messages with the answer a person would expect, including hard ones.

## 3. Sample data

| File | What it is |
|---|---|
| `sample-data/emails-*.json` | 60 simulated emails per company, already classified (every name and address is fictional, `@example.com`) |
| `sample-data/messages-to-try.csv` | 42 test messages for the message box, with expected routes |
| `sample-data/README.md` | Field notes |

## 4. Optional: switch on the Cloudflare AI second opinion

Off by default. To use it you need your own Cloudflare account (the free plan is enough):

1. Copy `.env.example` to `.env` and fill in `CF_ACCOUNT_ID` and `CF_API_TOKEN` (a Workers AI token), **or** paste them on
   the *Rules & AI* screen (kept in memory only).
2. Choose *When unsure* on the *Rules & AI* screen, or set `AI_MODE=fallback`.
3. Optional briefing: on *Rules & AI* choose the *Report writer* (Llama 3.3 70B by default; Llama 4 Scout is cheaper),
   then press *Write briefing with AI* on *Suggestions*. It needs 20+ requests and costs about 80–143 Neurons; it sends
   only aggregate figures, checks every number against them, and appends the rule-based report to the download.
3. Press *Test connection*.

**Credentials:** this package contains none. `.env` is never created for you and is never read back by the web page or the
API (the page shows only that a token is saved). Do not email or upload your `.env`.

## 5. What is in the folder

| Item | Purpose |
|---|---|
| `inbox-triage.exe` | Prebuilt Windows program (release build) |
| `public/` | The web page (it must stay next to the program, or set `PUBLIC_DIR`) |
| `run.bat` | Starts the program and opens the browser |
| `src/`, `Cargo.toml`, `Cargo.lock` | Source code (Rust) |
| `.env.example` | Settings template, with empty credentials |
| `sample-data/` | Sample emails and test messages |
| `README.md` | Developer notes and API list |

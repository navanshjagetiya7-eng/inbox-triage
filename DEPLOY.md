# Host it

Live now: <https://inbox-triage-sgrv.onrender.com>.

## One click (Render, free)

1. Open <https://render.com/deploy?repo=https://github.com/navanshjagetiya7-eng/inbox-triage>.
2. Sign in with GitHub once.
3. Click **Apply**. The repo's `render.yaml` creates a free Docker web service.
4. Open the service URL when the build finishes.

The free instance sleeps after 15 minutes without traffic; the first request after that takes about a minute. The app keeps everything in memory, so data resets when the service restarts.

The AI briefing is optional. Routing and the rule-based report work without it. To turn the briefing on, add `CF_ACCOUNT_ID` and `CF_API_TOKEN` under the service's **Environment** tab once.

## Docker (any host)

```bash
docker build -t inbox-triage .
docker run -p 4000:4000 inbox-triage
```

Open <http://localhost:4000>.

## Same binary without Docker

```powershell
cargo build --release
$env:PORT=4000
$env:HOST="0.0.0.0"
.\target\release\inbox-triage.exe
```

@echo off
rem Starts Inbox Triage and opens it in the browser. No setup, no account and no internet are needed:
rem the mail is simulated and the Cloudflare AI stays off unless you add a .env file (see START-HERE.md).
cd /d "%~dp0"
if "%PORT%"=="" set PORT=4000
echo Starting Inbox Triage on http://localhost:%PORT%
echo Close this window (or press Ctrl+C) to stop it.
start "" /b cmd /c "timeout /t 2 /nobreak >nul & start http://localhost:%PORT%"
inbox-triage.exe
echo.
echo The server has stopped. If it said the port is in use, close the other copy or run:  set PORT=4001 ^& run.bat
pause

#!/usr/bin/env bash
# Background test: Gmail's sign-in ran out, and one click fixes it in place
# (docs/design/fix-in-place.md; Robin, 14 Dec 2026: "It should right there
# be a one click that starts exactly the resetup … Sokki should tell the
# user proactively when a summary cannot be sent"). A made-up meeting whose
# notes mail is due 20 s after start, a made-up calendar
# (SOKKI_TEST_CALENDAR) and a made-up Gmail whose sign-in ran out
# (SOKKI_TEST_GMAIL=expired, meeting/gmail_account.rs: nothing leaves the
# Mac, no browser opens, the mail is written to a file):
#   1. The automatic send fails; the row top right says "Notes not sent ·
#      Gmail is signed out" with "Reconnect Gmail", the notice is raised,
#      and the note has the line with the same button.
#   2. The row's button starts Gmail's sign-in at once (the consent page's
#      address goes to a file instead of a browser), no Settings page.
#   3. The made-up sign-in succeeds; Sokki sends the notes by itself, the
#      note shows them as sent and the line is gone.
# Drives the windows off-screen through Accessibility (SOKKI_TEST_WINDOW=1,
# scripts/night/ax.swift), no mouse or keyboard. Prints PASS or the first
# step that failed.
#
# CLOSED=1: Sokki's window is closed before the send fails: the row top
# right must come up on its own, and the note is checked on disk.
#
# Own test app (TEST_ID/TEST_NAME, default org.sokki.test.reconnect); its
# data is backed up and put back. Build it first:
#   TEST_ID=org.sokki.test.reconnect TEST_NAME="Sokki Test Reconnect" scripts/test-dictation.sh --build
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ID="${TEST_ID:-org.sokki.test.reconnect}"
NAME="${TEST_NAME:-Sokki Test Reconnect}"
TESTAPP="${TESTAPP:-$HOME/Applications/$NAME.app}"
DATA="$HOME/Library/Application Support/$ID"
LOG="$HOME/Library/Logs/$ID/sokki.log"
REAL_ID="$(defaults read /Applications/Sokki.app/Contents/Info.plist CFBundleIdentifier 2>/dev/null || echo org.sokki.app)"
REAL_DATA="$HOME/Library/Application Support/$REAL_ID"
REAL_INDEX="$REAL_DATA/meetings/index.json"
ax="${TMPDIR:-/tmp}/sokki-night-ax"
M1=meeting-20261214-040000-001
T1="Budgetrunde (Test)"
NOTES="$DATA/night-notes-reconnect"

fail() {
  echo "FAIL: $*"
  [ -f "$LOG" ] && tail -n +"${log_from:-1}" "$LOG" | grep -E "Fix|Gmail|notes|prompt|Notice" | tail -20 | sed 's/^/  log| /'
  exit 1
}

[ "$ID" != "$REAL_ID" ] || fail "the test app's id is Robin's ($REAL_ID)"
[ "$(cd "$REAL_DATA" 2>/dev/null && pwd -P)" != "$(mkdir -p "$DATA" && cd "$DATA" && pwd -P)" ] \
  || fail "the test app's data folder is Robin's"
if grep -q '"kind": *"\(recording\|processing\|queued\)"' "$REAL_INDEX" 2>/dev/null; then
  fail "Robin's Sokki records or processes a meeting; try later"
fi
if ioreg -n Root -d1 -a 2>/dev/null | grep -A1 ScreenIsLocked | grep -q true; then
  fail "the screen is locked: Accessibility sees no windows; try when it's unlocked"
fi
[ -d "$TESTAPP" ] || fail "no test app $TESTAPP; build it (see the top of this script)"
grep -q SOKKI_TEST_GMAIL_SIGNIN_S <<<"$(strings "$TESTAPP/Contents/MacOS/sokki")" \
  || fail "the test app is older than this feature; rebuild it"
swiftc -O -o "$ax" "$here/ax.swift" 2>/dev/null || fail "could not build the Accessibility helper"

test_pids() { pgrep -f "^$TESTAPP/Contents/MacOS/" || true; }
quit_test_app() {
  local pids
  pids="$(test_pids)"
  [ -n "$pids" ] || return 0
  kill -TERM $pids 2>/dev/null || true
  for _ in $(seq 1 10); do
    [ -z "$(test_pids)" ] && return 0
    sleep 0.5
  done
  kill -KILL $pids 2>/dev/null || true
}

backup="$(mktemp -d)"
for f in settings_store.json meetings/index.json voice-profiles.json; do
  if [ -f "$DATA/$f" ]; then mkdir -p "$backup/$(dirname "$f")"; cp -p "$DATA/$f" "$backup/$f"; fi
done
restore() {
  quit_test_app
  for f in settings_store.json meetings/index.json voice-profiles.json; do
    if [ -f "$backup/$f" ]; then cp -p "$backup/$f" "$DATA/$f"; else rm -f "$DATA/$f"; fi
  done
  rm -rf "$DATA/meetings/$M1" "$NOTES" "$backup"
}
trap restore EXIT
quit_test_app

mkdir -p "$DATA/meetings/$M1" "$NOTES" "$backup/out"
OUT="$backup/out"
cat > "$NOTES/$M1.md" <<NOTE
---
type: meeting
id: $M1
participants:
  - Mara Lind
  - Jonas Weber
tags: [meeting]
---

# $T1

## Summary

- Jonas Weber presents the budget for the first quarter.

## Action items

- [ ] **Jonas Weber**: send the numbers to Mara Lind

## Transcript

**[00:04] Mara Lind:** Where are we with the budget?

**[00:09] Jonas Weber:** I have the numbers for the first quarter.

Summarized by AI. Local, free, open source. Dictation app and meeting notetaker: sokki.org
NOTE
python3 - "$DATA" "$NOTES" "$M1" "$T1" "$backup/events.json" <<'PY'
import json, sys, datetime, math, random
data, notes, m1, t1, events = sys.argv[1:]
random.seed(7)
def unit(v):
    n = math.sqrt(sum(x * x for x in v)); return [x / n for x in v]
def rnd(): return unit([random.gauss(0, 1) for _ in range(192)])
now = datetime.datetime.now().astimezone()
due = (now + datetime.timedelta(seconds=20)).isoformat()
path = f"{data}/meetings/index.json"
try:
    index = json.load(open(path))
except FileNotFoundError:
    index = []
index = [r for r in index if r.get("id") != m1]
start = now - datetime.timedelta(minutes=50)
index.insert(0, {
    "id": m1, "started_at": start.isoformat(), "duration_s": 1800.0,
    "status": {"kind": "done"}, "tracks": [], "source_app": "Zoom",
    "title": t1, "note_path": f"{notes}/{m1}.md",
    "speakers": ["Mara Lind", "Jonas Weber"], "warnings": [],
    "summary_missing": None, "audio_deleted": True, "online": True,
    "mail_at": due, "mail_held": False,
})
json.dump([
    {"name": "Mara Lind", "embedding": rnd(), "track": "mic", "speech_s": 100.0},
    {"name": "Jonas Weber", "embedding": rnd(), "track": "system", "speech_s": 80.0},
], open(f"{data}/meetings/{m1}/speakers.json", "w"))
person = lambda n, e, me=False: {"name": n, "email": f"mailto:{e}", "is_me": me, "status": "accepted", "kind": "person"}
s = start.timestamp()
json.dump([{
    "title": t1, "start": s, "end": s + 1800,
    "organizer": person("Mara Lind", "mara.lind@example.org", True),
    "attendees": [
        person("Mara Lind", "mara.lind@example.org", True),
        person("Jonas Weber", "jonas@example.com"),
    ],
}], open(events, "w"))
json.dump(index, open(path, "w"))
json.dump({"version": 1, "profiles": []}, open(f"{data}/voice-profiles.json", "w"))
PY

seed="${backup}/settings_store.json"
[ -f "$seed" ] || seed="$HOME/Library/Application Support/org.sokki.test/settings_store.json"
jq '.settings.onboarding_completed = true
  | .settings.app_language = "en"
  | .settings.start_hidden = false
  | .settings.autostart_enabled = false
  | .settings.update_checks_enabled = false
  | .settings.show_tray_icon = false
  | .settings.meetings.user_name = "Mara Lind"
  | .settings.meetings.detection_enabled = false
  | .settings.meetings.auto_start_enabled = false
  | .settings.meetings.auto_start_set = true
  | .settings.meetings.mail_notes_auto = true
  | .settings.meetings.mail_notes_auto_set = true
  | .settings.meetings.mail_transcript = false
  | .settings.meetings.slack_post_huddles = false
  | .settings.meetings.phone_link_enabled = false
  | .settings.meetings.reminders_enabled = false
  | .settings.meetings.summary_enabled = true
  | .settings.meetings.llm_provider = "ollama"' \
  "$seed" > "$DATA/settings_store.json" 2>/dev/null \
  || fail "no settings to start from"

silence="$backup/silence.wav"
python3 - "$silence" <<'PY'
import sys, wave
w = wave.open(sys.argv[1], "wb"); w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000)
w.writeframes(b"\0\0" * 1600); w.close()
PY
log_from=$(( $( (wc -l < "$LOG") 2>/dev/null || echo 0) + 1 ))
open -g --env SOKKI_TEST_MIC="$silence" --env SOKKI_TEST_AUTO=1 --env SOKKI_TEST_WINDOW=1 \
  --env SOKKI_TEST_CALENDAR="$backup/events.json" \
  --env SOKKI_TEST_MAIL_TO=mara.lind@example.org --env SOKKI_TEST_MAIL_DRY_OUT="$OUT" \
  --env SOKKI_TEST_GMAIL=expired --env SOKKI_TEST_GMAIL_SIGNIN_S=2 \
  --env SOKKI_TEST_MAIL_DELAY_S=20 -a "$TESTAPP"
for _ in $(seq 1 40); do [ -n "$(test_pids)" ] && break; sleep 0.5; done
pid="$(test_pids | head -1)"
[ -n "$pid" ] || fail "the test app did not start"
newlog() { tail -n +"$log_from" "$LOG" 2>/dev/null; }
if [ "${CLOSED:-0}" = 1 ]; then
  # Test mode opens the window (it has no menu bar icon to come back
  # through); close it as a person does, with its close button.
  "$ax" "$pid" wait "Meetings" 20 || fail "the window did not come up to be closed"
  "$ax" "$pid" close "Meetings" 5 || fail "could not close Sokki's window"
  "$ax" "$pid" gone "Meetings" 5 || fail "Sokki's window did not close"
fi
step() { echo "ok: $*"; }

# 1. The send fails as an expired sign-in does, and says so at once.
for _ in $(seq 1 90); do newlog | grep -q "Fix row GmailNotesNotSent\|Meeting prompt shown" && break; sleep 1; done
newlog | grep -q "Gmail refused the send" || fail "step 1: the send didn't fail as an expired sign-in"
"$ax" "$pid" wait "Gmail is signed out" 15 || fail "step 1: no row top right saying Gmail is signed out"
"$ax" "$pid" wait "Notes not sent" 5 || fail "step 1: the row has no title"
failed_at=$(date +%s)
python3 - "$DATA/meetings/index.json" "$M1" <<'PY' || fail "step 1: the note has no line with the Gmail button"
import json, sys
r = [r for r in json.load(open(sys.argv[1])) if r["id"] == sys.argv[2]][0]
fixes = r.get("warning_fixes") or {}
ok = any(w.startswith("Notes not sent: Gmail is no longer connected.") and fixes.get(w) == {"kind": "reconnect_gmail"} for w in r["warnings"])
sys.exit(0 if ok and not r.get("mailed") else 1)
PY
if [ "${CLOSED:-0}" = 1 ]; then
  "$ax" "$pid" wait "Meetings" 2 && fail "step 1: Sokki's window opened; it should stay closed"
  step "1: the send failed; with Sokki's window closed, the row top right says so (the note's line is on disk)"
else
  "$ax" "$pid" press "Meetings" 20 || fail "step 1: no Meetings section"
  "$ax" "$pid" press "$T1" 10 || fail "step 1: the meeting is not in the list"
  "$ax" "$pid" wait "Notes not sent: Gmail is no longer connected." 10 \
    || fail "step 1: the note shows no line"
  step "1: the send failed; the row top right, the notice and the note's line say so, each with Reconnect Gmail"
fi

# 2. The row's button: Google's sign-in at once, no Settings.
"$ax" "$pid" press "in:Gmail is signed out|Reconnect Gmail" 5 || fail "step 2: no Reconnect Gmail button in the row"
for _ in $(seq 1 20); do newlog | grep -q "Fix reconnect_gmail: started" && break; sleep 0.5; done
newlog | grep -q "Fix reconnect_gmail: started" || fail "step 2: the button didn't start the fix"
newlog | grep -q 'Fix row GmailNotesNotSent: answered Some("fix")\|Fix row GmailNotesNotSent: answered "fix"' \
  || fail "step 2: the row's button didn't answer the row"
grep -q "accounts.google.com" "$OUT/opened-links.txt" 2>/dev/null || fail "step 2: Google's sign-in page wasn't opened"
step "2: one click opened Google's sign-in (made up: the address went to a file)"

# 3. Signed in again: the notes go out by themselves.
for _ in $(seq 1 30); do ls "$OUT"/gmail-*.txt >/dev/null 2>&1 && break; sleep 1; done
mail="$(cat "$OUT"/gmail-*.txt 2>/dev/null)" || fail "step 3: the notes did not go out after the sign-in"
grep -q "Jonas Weber presents the budget" <<<"$mail" || fail "step 3: the mail lacks the summary: $mail"
grep -q "To: mara.lind@example.org" <<<"$mail" || fail "step 3: not to the test address"
newlog | grep -q "Gmail is back: sending the notes of 1 meeting" || fail "step 3: no resend after the sign-in"
python3 - "$DATA/meetings/index.json" "$M1" <<'PY' || fail "step 3: the note doesn't show the notes as sent, or the line stayed"
import json, sys
r = [r for r in json.load(open(sys.argv[1])) if r["id"] == sys.argv[2]][0]
sys.exit(0 if r.get("mailed") and not r["warnings"] and not r.get("warning_fixes") else 1)
PY
if [ "${CLOSED:-0}" != 1 ]; then
  "$ax" "$pid" gone "Notes not sent: Gmail is no longer connected." 10 || fail "step 3: the line still shows on the note"
fi
"$ax" "$pid" gone "Gmail is signed out" 10 || fail "step 3: the row is still up"
step "3: signed in again: the notes went out by themselves $(( $(date +%s) - failed_at )) s after the failure; the line and the row are gone"
newlog | grep -E "Fix reconnect_gmail: done|notes mailed" | sed 's/^/  log| /' | tail -3
echo PASS

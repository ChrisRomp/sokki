#!/bin/bash
# The reminder one minute before a calendar meeting (src-tauri/src/meeting/
# reminder.rs), tested without a person in a test app, which never touches
# Robin's Sokki or calendar. The calendar is a file of made-up events
# (SOKKI_TEST_CALENDAR); the window is built hidden and the call link is
# logged, not opened. The recording takes the test files for the microphone
# and the call side (SOKKI_TEST_MEETING; SOKKI_TEST_AUTO keeps the test mode
# from starting a meeting of its own). For each action the app clicks it in the first row a
# second after it shows:
#
#   join          records (the Zoom row) and would open the call
#   join_screen   the same with the screen (the SOKKI_TEST_SCREEN file)
#   record        records (the in-person row: no link)
#   record_screen the same with the screen
#   join_screen_denied  join_screen without Screen Recording allowed
#             (SOKKI_TEST_SCREEN_FAIL=denied): the meeting records at once,
#             and "Screen video: not recorded" and its notice are logged
#   record_screen_hang  record_screen with a capture that never answers
#             (as ScreenCaptureKit while macOS shows a prompt): the meeting
#             still records at once, the screen gives up after 15 s
#   close     closes the row; nothing records
#   during    back-to-back: a meeting already records when the reminder
#             comes (SOKKI_TEST_REMINDER_DURING). The row shows as always;
#             its "join" ends that recording first, then records the next
#             meeting as its own and would open the call
#   settings  the gear: every row goes, Settings would open
#   google    no Mac calendar; the events come as Google Calendar's
#             events.list answer (SOKKI_TEST_GCAL, made up): the Meet row
#             shows (then closed)
#   shared    the calls plus a colleague's meeting from the colleague's
#             calendar shared into the user's account (2026-12-01): only
#             the user's two rows show (then joined)
#   hover     a made-up mouse (SOKKI_TEST_POINTER) on the second row's
#             screen half, the window off-screen and never key, as with
#             Sokki in the background: the app finds that row and the button from what
#             the page sent, and tells the page (its X shows, the button
#             lights up; then closed)
#   key_join  a Meet call with guests: the meeting key (⌥M, through the
#             shortcut's own handler) presses the row's "Meet": records,
#             would open meet.google.com, and the recording carries the
#             event (its title and guests) from the start
#   key_record  a phone call, no link: the key only records (nothing to
#             open), the row's page is told "phone"
#   key_none  no reminder up: the key starts a meeting, then stops it
#   calendar_error  the calendar fails first ({"error": …}, as when
#             EventKit refuses, 2026-11-30): the log says so; once it reads
#             again the row shows (then closed)
#
#   TEST_ID=org.sokki.test.reminder TEST_NAME="Sokki Test Reminder" scripts/test-dictation.sh --build
#   TEST_ID=org.sokki.test.reminder TEST_NAME="Sokki Test Reminder" scripts/test-meeting-reminder.sh [action …]
#
# Exit code 0 when every action did what it should.
set -euo pipefail

ID="${TEST_ID:-org.sokki.test}"
NAME="${TEST_NAME:-Sokki Test}"
TESTAPP="${TESTAPP:-$HOME/Applications/$NAME.app}"
DATA="$HOME/Library/Application Support/$ID"
LOG="$HOME/Library/Logs/$ID/sokki.log"
REAL_ID="$(defaults read /Applications/Sokki.app/Contents/Info.plist CFBundleIdentifier 2>/dev/null || echo org.sokki.app)"
SOKKI_SETTINGS="${SOKKI_SETTINGS:-$HOME/Library/Application Support/$REAL_ID/settings_store.json}"
ACTIONS=("$@")
[[ ${#ACTIONS[@]} -gt 0 ]] || ACTIONS=(join join_screen join_screen_denied record record_screen record_screen_hang close settings calendar_error google shared hover during key_join key_record key_none)

quit_test_app() {
  pkill -TERM -f "^$TESTAPP/Contents/MacOS/" 2>/dev/null || return 0
  for _ in $(seq 1 10); do
    pgrep -f "^$TESTAPP/Contents/MacOS/" >/dev/null || return 0
    sleep 0.5
  done
  pkill -KILL -f "^$TESTAPP/Contents/MacOS/" 2>/dev/null || true
}

[[ -d "$TESTAPP" ]] || { echo "No test app; run: scripts/test-dictation.sh --build" >&2; exit 1; }
if strings "$TESTAPP/Contents/MacOS/sokki" | grep -q /usr/bin/tccutil; then
  echo "The test app still contains tccutil; rebuild it from current meetings." >&2
  exit 1
fi

WORK="$(mktemp -d)"
ffmpeg -loglevel error -y -f lavfi -i "sine=frequency=220:sample_rate=16000" -t 3 -c:a pcm_s16le "$WORK/mic.wav"
# A made-up screen for "with screen": a test pattern, never the real screen.
ffmpeg -loglevel error -y -f lavfi -i "testsrc=size=640x400:rate=10" -t 10 -pix_fmt yuv420p "$WORK/screen.mp4"
mkdir -p "$WORK/videos"
mkdir -p "$DATA"
jq '.settings.onboarding_completed = true
  | .settings.start_hidden = true
  | .settings.autostart_enabled = false
  | .settings.update_checks_enabled = false
  | .settings.show_tray_icon = false
  | .settings.meetings.detection_enabled = false
  | .settings.meetings.auto_start_enabled = false
  | .settings.meetings.phone_link_enabled = false
  | .settings.meetings.mail_notes_auto = false
  | .settings.meetings.chat_notice = "never"
  | .settings.meetings.slack_post_huddles = false
  | .settings.meetings.summary_enabled = false
  | .settings.meetings.reminders_enabled = true
  | .settings.meetings.own_calendars = []' "$SOKKI_SETTINGS" > "$DATA/settings_store.json"

# The same kind of made-up event as Google Calendar's events.list gives it.
google_events() {
  local now; now=$(date +%s)
  jq -n --argjson now "$now" '
    def t(s): ($now + s | todate);
    {items: [
      {summary: "Wochenplanung Herbstaktion", status: "confirmed",
       start: {dateTime: t(40)}, end: {dateTime: t(1840)},
       hangoutLink: "https://meet.google.com/abc-defg-hij",
       attendees: [{email: "mara@example.com", self: true, responseStatus: "accepted"},
                   {email: "anna@example.com", displayName: "Anna", responseStatus: "accepted"}]},
      {summary: "Urlaub", start: {date: ($now | strftime("%Y-%m-%d"))}, end: {date: ($now + 86400 | strftime("%Y-%m-%d"))}}
    ]}'
}

# Made-up events, relative to now: a Zoom call starting in 40 s with a
# person, a Meet call at the same time, and an in-person coffee. The row
# order is by start, then title.
events() {
  local now; now=$(date +%s)
  local first="$1"
  jq -n --argjson now "$now" --arg first "$first" '
    def person(n): {name: n, email: ("mailto:" + (n|ascii_downcase) + "@example.com"), is_me: false, status: "accepted", kind: "person"};
    def ev(t; s; m; url): {title: t, start: ($now + s), end: ($now + s + m * 60), all_day: false, url: url, location: null, notes: null, attendees: [person("Anna")]};
    def mine: {calendar: "Mara", calendar_owner: "mailto:mara@firma.example", calendar_self: "mara@firma.example"};
    if $first == "in_person" then
      [ev("A Kaffee mit Lena"; 40; 30; null)]
    elif $first == "meet" then
      [ev("B Wochenplanung Herbstaktion"; 40; 30; "https://meet.google.com/abc-defg-hij")
         + {attendees: [person("Anna"), person("Jonas")]}]
    elif $first == "phone" then
      [ev("Rückruf Angebot"; 40; 30; null) + {notes: "Ich rufe dich an: +49 171 2345678"}]
    elif $first == "none" then
      []
    elif $first == "shared" then
      [ev("A Design-Review Website"; 40; 60; "https://zoom.us/j/123456789?pwd=made-up") + mine,
       ev("B Wochenplanung Herbstaktion"; 40; 30; "https://meet.google.com/abc-defg-hij") + mine,
       ev("0 Termin von Tom"; 30; 30; "https://meet.google.com/xyz-abcd-efg")
         + {calendar: "tom@firma.example", calendar_owner: "mailto:tom@firma.example", calendar_self: "mara@firma.example"}]
    else
      [ev("A Design-Review Website"; 40; 60; "https://zoom.us/j/123456789?pwd=made-up"),
       ev("B Wochenplanung Herbstaktion"; 40; 30; "https://meet.google.com/abc-defg-hij"),
       ev("C Fokuszeit"; 40; 60; null) + {attendees: []}]
    end'
}

mkdir -p "$(dirname "$LOG")"
touch "$LOG"
trap 'quit_test_app; rm -rf "$WORK"' EXIT
FAILED=0
for action in "${ACTIONS[@]}"; do
  quit_test_app
  first=calls; [[ "$action" == record* ]] && first=in_person
  click="$action"
  [[ "$action" == shared ]] && { first=shared; click=join; }
  case "$action" in
    key_join) first=meet; click=key ;;
    key_record) first=phone; click=key ;;
    key_none) first=none; click=none ;;
  esac
  fail_env=()
  case "$action" in
    join_screen_denied) click=join_screen; fail_env=(--env SOKKI_TEST_SCREEN_FAIL=denied) ;;
    record_screen_hang) click=record_screen; fail_env=(--env SOKKI_TEST_SCREEN_FAIL=hang) ;;
  esac
  calendar_env=(--env SOKKI_TEST_CALENDAR="$WORK/events.json")
  pointer_env=()
  if [[ "$action" == during ]]; then
    click=join
    pointer_env=(--env SOKKI_TEST_REMINDER_DURING=1)
  fi
  [[ "$action" == key_none ]] && pointer_env=(--env SOKKI_TEST_MEETING_KEY=1)
  if [[ "$action" == hover ]]; then
    click=close
    # Second row: 14 + 56 + 8 = 78 to 134 px down; its screen half at the
    # right end.
    # The window shows off-screen and transparent (SOKKI_TEST_WINDOW), so
    # its page runs as on screen.
    pointer_env=(--env SOKKI_TEST_POINTER="452,106" --env SOKKI_TEST_WINDOW=1)
  fi
  if [[ "$action" == calendar_error ]]; then
    click=close
    echo '{"error":"made-up EventKit failure"}' > "$WORK/events.json"
  elif [[ "$action" == google ]]; then
    click=close
    google_events > "$WORK/google.json"
    calendar_env=(--env SOKKI_TEST_GCAL="$WORK/google.json")
  else
    events "$first" > "$WORK/events.json"
  fi
  : > "$WORK/log.txt"
  tail -F -n0 "$LOG" > "$WORK/log.txt" 2>/dev/null &
  TAILPID=$!
  sleep 1
  open -g --env SOKKI_TEST_MIC="$WORK/mic.wav" "${calendar_env[@]}" \
    --env SOKKI_TEST_REMINDER="$click" --env SOKKI_TEST_MEETING=1 \
    --env SOKKI_TEST_SYSTEM="$WORK/mic.wav" --env SOKKI_TEST_NO_LIVE=1 \
    --env SOKKI_TEST_SCREEN="$WORK/screen.mp4" --env SOKKI_VIDEOS_DIR="$WORK/videos" \
    --env SOKKI_TEST_AUTO=1 ${pointer_env[@]+"${pointer_env[@]}"} ${fail_env[@]+"${fail_env[@]}"} -a "$TESTAPP"
  if [[ "$action" == calendar_error ]]; then
    END=$(( $(date +%s) + 60 ))
    until grep -q "Meeting reminder: idle, the calendar can't be read" "$WORK/log.txt" || (( $(date +%s) > END )); do sleep 1; done
    events "$first" > "$WORK/events.json"
  fi
  END=$(( $(date +%s) + 60 ))
  while (( $(date +%s) < END )); do
    sleep 1
    grep -qE "Test mode: (reminder|meeting key) done" "$WORK/log.txt" || continue
    # A hanging capture gives up 15 s after the click.
    [[ "$action" != record_screen_hang ]] || grep -q "Screen video: not recorded" "$WORK/log.txt" || continue
    break
  done
  { kill $TAILPID; wait $TAILPID; } 2>/dev/null || true
  echo "== $action"
  grep -E "Meeting reminder|reminder mouse|Calendar( unreadable| readable|: [0-9])|Google Calendar|Test mode: (reminder|recording|would open|notice|a problem|the meeting key|meeting key)|Meeting (start|stop) via|Screen video" "$WORK/log.txt" || true
  ok=1
  grep -q "Meeting reminder: watcher started" "$WORK/log.txt" || ok=0
  if [[ "$action" != key_none ]]; then
    grep -q "Meeting reminder shown: " "$WORK/log.txt" || ok=0
    grep -q "Test mode: reminder done, back on screen: false" "$WORK/log.txt" || ok=0
  fi
  case "$action" in
    join)
      grep -q "Meeting reminder shown: 2 row(s): Zoom, Meet" "$WORK/log.txt" || ok=0
      grep -q "Screen video" "$WORK/log.txt" && ok=0
      grep -q "Meeting reminder: join (Zoom) → recording" "$WORK/log.txt" || ok=0
      grep -q "would open the call link (zoom.us)" "$WORK/log.txt" || ok=0
      grep -q "pwd=" "$WORK/log.txt" && ok=0 ;;
    join_screen)
      grep -q "Meeting reminder: join_screen (Zoom) → recording" "$WORK/log.txt" || ok=0
      grep -q "Screen video .*: recording with meeting" "$WORK/log.txt" || ok=0
      grep -q "would open the call link (zoom.us)" "$WORK/log.txt" || ok=0
      grep -q "Screen video: not recorded" "$WORK/log.txt" && ok=0 ;;
    join_screen_denied)
      grep -q "Meeting reminder: join_screen (Zoom) → recording" "$WORK/log.txt" || ok=0
      grep -q "Screen video: not recorded for meeting .* (not_allowed)" "$WORK/log.txt" || ok=0
      grep -q "Test mode: notice ScreenNotRecorded" "$WORK/log.txt" || ok=0
      grep -q "Test mode: a problem report would go now" "$WORK/log.txt" || ok=0
      grep -q "would open the call link (zoom.us)" "$WORK/log.txt" || ok=0 ;;
    record_screen_hang)
      grep -qE "Meeting reminder: record_screen \(in person\) → recording .* in [0-9]{1,3} ms" "$WORK/log.txt" || ok=0
      grep -q "Screen video: not recorded for meeting .* (timeout)" "$WORK/log.txt" || ok=0
      grep -q "Test mode: notice ScreenNotRecorded" "$WORK/log.txt" || ok=0 ;;
    record)
      grep -q "Meeting reminder shown: 1 row(s): in person" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder: record (in person) → recording" "$WORK/log.txt" || ok=0
      grep -q "Screen video" "$WORK/log.txt" && ok=0
      grep -q "would open" "$WORK/log.txt" && ok=0 ;;
    record_screen)
      grep -q "Meeting reminder: record_screen (in person) → recording" "$WORK/log.txt" || ok=0
      grep -q "Screen video .*: recording with meeting" "$WORK/log.txt" || ok=0
      grep -q "would open" "$WORK/log.txt" && ok=0 ;;
    during)
      before=$(grep -o "Test mode: meeting meeting-[0-9-]* records before the reminder" "$WORK/log.txt" | grep -o "meeting-[0-9-]*" | head -1)
      next=$(grep -o "Meeting reminder: join (Zoom) → recording meeting-[0-9-]*" "$WORK/log.txt" | grep -o "meeting-[0-9-]*$" | head -1)
      echo "   before: ${before:-none}, next: ${next:-none}"
      [[ -n "$before" && -n "$next" && "$before" != "$next" ]] || ok=0
      grep -q "Meeting reminder: quiet while a meeting records" "$WORK/log.txt" && ok=0
      grep -q "Meeting reminder shown: 2 row(s): Zoom, Meet" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder: join ended the running recording $before first" "$WORK/log.txt" || ok=0
      grep -q "would open the call link (zoom.us)" "$WORK/log.txt" || ok=0 ;;
    close)
      grep -q "Meeting reminder closed" "$WORK/log.txt" || ok=0
      grep -q "→ recording" "$WORK/log.txt" && ok=0 ;;
    shared)
      grep -q "Calendar: 1 calendar(s) of other people left out" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder shown: 2 row(s): Zoom, Meet" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder shown: 3" "$WORK/log.txt" && ok=0
      grep -q "Meeting reminder: join (Zoom) → recording" "$WORK/log.txt" || ok=0 ;;
    google)
      grep -q "Google Calendar: 2 event(s) read" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder shown: 1 row(s): Meet" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder closed" "$WORK/log.txt" || ok=0 ;;
    hover)
      grep -q "Meeting reminder shown: 2 row(s): Zoom, Meet" "$WORK/log.txt" || ok=0
      grep -q "Test mode: reminder mouse on row Some(1), hand: true" "$WORK/log.txt" || ok=0
      # The page's eighth button (second row: X, gear, join, screen half)
      # lights up (Robin 2026-12-08: no highlight made the banner "seem
      # broken"); tests/banner-hover.spec.ts checks the page draws it.
      grep -q "Test mode: reminder mouse on button Some(7)" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder closed" "$WORK/log.txt" || ok=0 ;;
    key_join)
      grep -q "Meeting reminder shown: 1 row(s): Meet" "$WORK/log.txt" || ok=0
      grep -q "Test mode: the meeting key is pressed" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder answered with the meeting key: join" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder: join (Meet) → recording" "$WORK/log.txt" || ok=0
      grep -q "would open the call link (meet.google.com)" "$WORK/log.txt" || ok=0
      grep -q "carries its event (2 guest(s), title set)" "$WORK/log.txt" || ok=0
      grep -q 'Test mode: recording meeting-[0-9-]*: title Some("B Wochenplanung Herbstaktion"), event kept: true' "$WORK/log.txt" || ok=0
      grep -q "Meeting start via the meeting shortcut" "$WORK/log.txt" && ok=0 ;;
    key_record)
      grep -q "Meeting reminder shown: 1 row(s): in person" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder answered with the meeting key: record" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder: record (in person) → recording" "$WORK/log.txt" || ok=0
      grep -q 'title Some("Rückruf Angebot"), event kept: true' "$WORK/log.txt" || ok=0
      grep -q "would open" "$WORK/log.txt" && ok=0
      grep -q "Meeting start via the meeting shortcut" "$WORK/log.txt" && ok=0 ;;
    key_none)
      grep -q "Test mode: meeting key with 0 reminder row(s) up" "$WORK/log.txt" || ok=0
      grep -q "Meeting start via the meeting shortcut" "$WORK/log.txt" || ok=0
      grep -q "Test mode: recording after the first press: Some" "$WORK/log.txt" || ok=0
      grep -q "Meeting stop via the meeting shortcut" "$WORK/log.txt" || ok=0
      grep -q "Test mode: recording after the second press: None" "$WORK/log.txt" || ok=0
      grep -q "answered with the meeting key" "$WORK/log.txt" && ok=0
      grep -q "would open" "$WORK/log.txt" && ok=0 ;;
    calendar_error)
      grep -q "Calendar unreadable: made-up EventKit failure" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder: idle, the calendar can't be read" "$WORK/log.txt" || ok=0
      grep -q "Calendar readable again" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder: watching the calendar" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder closed" "$WORK/log.txt" || ok=0 ;;
    settings)
      grep -q "Meeting reminder: settings opened" "$WORK/log.txt" || ok=0
      grep -q "Meeting reminder: gone" "$WORK/log.txt" || ok=0
      grep -q "→ recording" "$WORK/log.txt" && ok=0 ;;
  esac
  if (( ok )); then echo "   ok"; else echo "   FAILED"; FAILED=1; fi
done
exit $FAILED

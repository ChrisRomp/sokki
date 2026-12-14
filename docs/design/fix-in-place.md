# Fix it in place (norm, 14 Dec 2026)

When something Sokki needs is missing (a sign-in ran out, a permission is
off, a model isn't there), the place that says so has **one button that
starts exactly the fix**. Sokki never sends the person to Settings to find
it themselves.

Robin, 14 Dec 2026, on a note that said "Notes not sent: Gmail is no
longer connected. Connect it again in Settings.": "this needs to be
handled better. Never do such a flow: The user needs to go manualy in
settings and find the right thing: Terrible. It should right there be a one
click that starts exactly the resetup of the auch. Also: Sokki should tell
the user proactively when a summary cannot be sent because of that, open a
popup and pull the user's attentions to this. within that message: A link /
button that will set this up again."

## The rule

1. **The button does the fix itself.** A sign-in opens the provider's
   sign-in page at once (Google, Slack), not a settings page with a
   "Connect" button on it. A permission opens the exact pane of the
   computer's settings (`x-apple.systempreferences:…?Privacy_Calendars`,
   `ms-settings:privacy-microphone`), not System Settings' start page. A
   choice inside Sokki opens Sokki's window at that page (Models, Sound).
2. **What failed is done again by itself.** After the sign-in comes back,
   Sokki sends the notes that didn't go out, posts the huddle notes that
   weren't posted, and the line goes from the note. The person doesn't
   press "Send" again. A settings pane proves nothing yet: its notice
   stays until the next try works.
3. **The text says what's wrong, not where to go.** "Gmail ist nicht mehr
   verbunden." plus the button "Gmail verbinden", never "Verbinde es in den
   Einstellungen neu." A path ("System Settings › Privacy & Security ›
   Calendars") only where no button can open it (Linux), and then it says so
   in `scripts/check-fix-in-place.ts`.
4. **Something that failed while nobody looked is announced.** When a
   sign-in ran out during something Sokki did by itself (the automatic
   notes mail, the Slack huddle post), Sokki shows the row top right
   (`meeting/prompt.rs`, `Kind::Fix`), also with its window closed, on macOS
   and Windows: "Sokki · Notizen nicht gesendet · Gmail ist abgemeldet ·
   [Gmail verbinden] · X". No bar: it stays until answered, or an hour. It
   never pushes away a question that is up (a call starting); it waits for
   it. The same failure is a notice (toast in the window, which stays until
   answered; a line in the tray menu) and a line with the button on the
   meeting's note.
5. **One button per problem, everywhere it shows.** The row, the notice and
   the note's line carry the same fix and run the same code. Once one of
   them fixed it, the others go.

## How it is built

- `src-tauri/src/fix.rs`: `Fix` (what a button does: `reconnect_gmail`,
  `reconnect_slack`, `reconnect_google_calendar`, `system_settings` with a
  `SystemPane`, `open_section` with an `AppSection`), `run_fix` (the one
  command), `after_fixed` (clears the notices and the row, runs what
  failed again: `mail::retry_after_fix`, `slack::retry_after_fix`).
- A notice carries `fix` (`Notice::with_fix`); codes with a permission get
  theirs by default (`NoticeCode::fix`: microphone, screen recording, a
  model, the microphone choice). A note's line carries one in
  `MeetingRecord::warning_fixes`, keyed by the line.
- `src/lib/fix.tsx`: `FixButton`, the one button: label per fix, "Warte
  auf die Anmeldung …" while a sign-in runs, "Die Anmeldung hat nicht
  geklappt" when it failed. Notices (`NoticePanel.tsx`), note lines
  (`MeetingsSettings.tsx` `Warnings`) and settings rows draw it. The
  dictation overlay runs a notice's fix on the click that dismisses it.
- Test mode never opens Robin's settings or browser: a pane's address goes
  to the log ("Test mode: would open …"), and `SOKKI_TEST_GMAIL=expired`
  fakes Gmail's sign-in (`meeting/gmail_account.rs`, test
  `scripts/night/test-gmail-reconnect.sh`).

## The check

`scripts/check-fix-in-place.ts` (merge gate, `bun run check:fix-in-place`)
fails on an English or German text, or a string in the app's Rust code,
that says "in Settings", "System Settings", "Einstellungen ›" and the like,
unless it is on its list with why (a button label, a text next to a button
that opens the pane, a hint where nothing is broken). A new text that sends
the person to Settings needs its button first.

## What one click can't fix (yet)

- **Linux:** no settings pane Sokki can open for the microphone; the text
  keeps the path (`errors.micPermissionDenied.generic`).
- **A switch only the person may flip:** macOS opens the pane, but turning
  Sokki on there (Microphone, Screen Recording, Calendars, Automation) stays
  the person's click; Apple allows no app to do it. Onboarding and the
  Screen Recording dialog open the pane and wait for the switch.
- **Windows calendar:** Windows has no calendar Sokki asks for; the button
  opens Sokki's Settings, where Outlook or Google is connected.
- **Workflows' "send this mail"** (`mail::send_prepared`): a Gmail sign-in
  that ran out shows as the click's error, without the button yet.
- **The send button's hint** on a meeting ("Sokki darf den Kalender nicht
  lesen.") is a tooltip without a button; the button is in Settings ›
  Meetings › Mail and on the failed send's notice.

Design options and why A: canvas page "Offen · Abmeldung beheben",
`docs/research/fix-in-place-2026-12.md`.

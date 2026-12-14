# Fix in place: a sign-in that ran out (2026-12-14)

**Task** (the release manager's brief, Robin's words on a screenshot of
"Notes not sent: Gmail is no longer connected. Connect it again in
Settings."): "Never do such a flow: The user needs to go manualy in
settings and find the right thing: Terrible. It should right there be a
one click that starts exactly the resetup … Sokki should tell the user
proactively when a summary cannot be sent because of that, open a popup
and pull the user's attentions to this. within that message: A link /
button that will set this up again." Build the fix in place, announce it
proactively (also with the window closed, macOS and Windows), give every
"in Settings" text the same treatment, and make it a rule with a check.

**Result:** norm `docs/design/fix-in-place.md`, check
`scripts/check-fix-in-place.ts` (merge gate), code `src-tauri/src/fix.rs`
and `src/lib/fix.tsx`.

## Four ways to announce it (canvas "Sokki app", page "Offen · Abmeldung beheben")

|                           | Form                                                                                                                                                                                             | Clicks to the sign-in     | Window closed                           | Takes focus                          | Note                                                                                                                                                                                       |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------- | --------------------------------------- | ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **A (Empfehlung, built)** | Sokki's row top right (`meeting/prompt.rs` `Kind::Fix`), the form of the call question and the reminder: "Sokki · Notizen nicht gesendet · Gmail ist abgemeldet · [Gmail verbinden] · X", no bar | 1                         | yes, macOS and Windows (its own window) | no                                   | Same form as every meeting event (meeting-events.md D1–D4), so it reads as Sokki at once                                                                                                   |
| B                         | macOS/Windows banner "Notizen nicht gesendet"; its click opens Sokki on the note, which has the button                                                                                           | 2                         | yes                                     | the click does                       | Banners pile up in Notification Center; Robin dropped "note ready" banners on 1 Dec 2026 for that                                                                                          |
| C                         | Sokki's window comes forward with a dialog (as the Screen Recording dialog, 8 Dec 2026)                                                                                                          | 1                         | yes                                     | **yes**, in the middle of other work | Robin accepted that for setup ("So Setup-Geschichten …"), not for something that can wait an hour                                                                                          |
| D                         | System notification with an action button "Gmail verbinden" (`UNNotificationAction`)                                                                                                             | 1 (when the button shows) | yes                                     | no                                   | On macOS extra actions sit behind the notification's own menu or show only on hover (Electron's docs: "others shown as additional actions (hover)"); a person may have Sokki's banners off |

Why A: it is the only one that is one click, works with the window
closed and never takes focus, and it is the form Sokki already uses for
everything top right. A also lands in the window: the notice (a toast that
stays until answered, plus the tray line) and a line with the same button
on the note.

## Measured (made-up Gmail, test app, 14 Dec 2026)

`scripts/night/test-gmail-reconnect.sh`, Sokki Test Reconnect (fastrelease
build of this branch) on the project Mac, windows off-screen
through Accessibility:

| Run                                        | Failure → row up           | Click → Google's page | Sign-in → notes sent                        | Result |
| ------------------------------------------ | -------------------------- | --------------------- | ------------------------------------------- | ------ |
| Window open, the window's button           | same second (log 11:51:09) | < 0.5 s               | 0.0 s after the made-up 2 s sign-in         | PASS   |
| Window open, the row's button              | same second                | < 0.5 s               | 0.0 s after the sign-in; 3 s failure → sent | PASS   |
| Window closed (close button pressed first) | same second                | < 0.5 s               | 5 s failure → sent                          | PASS   |

Windows: the row is the same window type as the call question, which runs
on Windows since 10 Dec (`docs/windows.md`); this row was not run on a
Windows PC (KNOWN_ISSUES "Fix it in place").

## Sources

- Apple, "Control access to screen and system audio recording on Mac": the
  pane "Screen & System Audio Recording" holds the audio-only list too,
  https://support.apple.com/guide/mac-help/mchl2844ecab/mac
- Apple, `UNNotificationCategory.actions` (buttons after the content,
  before Dismiss),
  https://developer.apple.com/tutorials/data/documentation/usernotifications/unnotificationcategory/actions.md
- Apple Developer Forums, macOS shows a notification's actions under a
  button "Actions", https://developer.apple.com/forums/thread/134147
- Electron, NotificationAction (macOS: the first action primary, others on
  hover), https://www.electronjs.org/docs/api/structures/notification-action
- Apple Developer Forums, no API to ask for System Audio Recording,
  https://developer.apple.com/forums/thread/771864

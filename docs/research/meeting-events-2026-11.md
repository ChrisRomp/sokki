# Meeting events: what shipped and how others do it (29 Nov 2026)

**Task given:** Robin asked for a written norm for how Sokki shows meeting
events (call found, meeting from the calendar, meeting ended), since a
design is converging. Inventory of the shipped surfaces from the code at
`meetings` fbfa86bf, plus desk research. No measurements on people. The norm
that came out of it: `docs/design/meeting-events.md`.

## Shipped surfaces (code, 29 Nov 2026)

| Surface | File | Window | Size (px) | Mark | Buttons | X / gear | Stays |
|---|---|---|---|---|---|---|---|
| Call found | `meeting/prompt.rs`, `src/meeting-prompt/main.tsx` | HUD glass, top right (−16, +40) | 360 × 148; 192 with "Bildschirm auch aufnehmen" | App icon PNG 16 + "Sokki" + "jetzt" | "Nicht jetzt" (outline) + "Aufnehmen" (filled) | none / none | 45 s → no |
| Call ended | same, `Kind::Ended` | same | 360 × 148 | same | "Weiter aufnehmen" + "Beenden" | none / none | 20 s → stop, not shown |
| Auto-Start | same, `Kind::AutoStarted` | clear window, own card | card 345 × 52 (window 380 × 92) | `SokkiMark` 18 | switch "Auto-Start" | X on hover / none | 20 s (`auto::CARD_S`) |
| Calendar reminder (0.2.51) | `meeting/reminder.rs`, `kind=reminder` | clear window, rows | row 400 × 56, gap 8 | `SokkiMark` 18 | one filled, min 104 wide ("Zoom" / "Aufnehmen") | X on hover / gear | −60 s until the event's end |
| Recording pill | `meeting/indicator.rs`, `src/meeting-indicator/` | HUD glass + veil, top centre, draggable | 40 high, width fits | red dot | stop (icon) | – | whole recording |
| Dictation overlay, word pill | `overlay.rs`, `src/overlay/` | top or bottom (setting) | 266 × 50; live 400 × 120/184; word 560 | – | word pill: key on each button | X | notice 4 s (`NOTICE_HOLD`), word 5 s (`WORD_HOLD`) |
| No speech | `RecordBar.tsx` `useNoSpeech` | footer of the window | – | – | – | – | 20 s |
| Note ready, mailed, chat failed, memory | `meeting/notify_macos.rs` via `detect::notify` | macOS banner | macOS | Sokki's app icon (bundle) | – | macOS | macOS |
| Start or stop failed | `notices.rs` | toast, tray, footer | – | – | – | X | toast times out |

Differences found: two forms (card vs. row), two marks (app icon picture
with name vs. bare mark), two button styles (outline + filled pair vs. one
filled), three time-outs (45 s, 20 s, until the end) of which only the
reminder shows its time, no hover-to-keep anywhere, and the "nothing saved"
line only inside the window.

## Guidance (read 29 Nov 2026)

- Apple HIG, Notifications: "Provide concise, informative notifications."
  "Avoid sending multiple notifications for the same thing." "Don't
  include your app name or any extraneous information in the button
  label." "Use an alert — not a notification — to display an error
  message." developer.apple.com/design/human-interface-guidelines/notifications
  (read through its JSON at developer.apple.com/tutorials/data/design/human-interface-guidelines/notifications.json)
- Apple HIG, Alerts: "Use alerts sparingly. Alerts give people important
  information, but they interrupt the current task to do so." "Avoid using
  an alert merely to provide information." developer.apple.com/design/human-interface-guidelines/alerts
- W3C WCAG 2.2, SC 2.2.1 Timing Adjustable: "Let users turn off, adjust,
  or extend time limits." Extend: "warned before time expires and given at
  least 20 seconds to extend the time limit with a simple action."
  www.w3.org/WAI/WCAG22/Understanding/timing-adjustable
- NN/g, Indicators, Validations, and Notifications: "Passive notifications
  are typically not urgent and should be less intrusive." "Action-required
  notifications are often urgent and should be intrusive."
  www.nngroup.com/articles/indicators-validations-notifications/

## Decisions this rests on

- Robin 27.11.: Sokki icon and name in the call prompt (canvas Prompt-Sokki-1, 0.2.35).
- Robin 29.11.: reminder design 1N; "Immer direkt das Meeting recorden. Wer
  das nicht will, kann es dann ja schließen." (`meeting/reminder.rs`)
- Robin 20.11.: pill glass with a dark veil (`meeting/indicator.rs`).
- Robin 29.11.: shortcuts as a `Kbd` chip in the button (`docs/design/shortcuts.md`).

## Not verified

Material 3 snackbar guidance (the page renders only with JavaScript; not
read). How long a macOS banner stays (macOS decides; not measured).
Whether people notice the bar on the reminder (no test with people).

## Decision (30 Nov 2026) and what was dropped

Robin picked the recommended version of each open point; the canvas page
"Normen" was removed afterwards (`.claude/rules/ui-design.md`, "Design canvas: only what is
current"). The versions that weren't picked, and why:

- D1 Form: B (the 360 × 192 card with two buttons and the switch), C (a row
  with a second "Nicht jetzt" button, 460 wide, no X), D (a 40 px pill like
  Popup-Klein 1, no room for a line). Picked A: one row for every question.
  Built with the reminder's screen half instead of the screen switch behind
  the gear, since Robin had picked that half for the reminder (canvas 1U).
- D2 Mark: A (bare mark), C (the app icon tile, no word), D (a sender line
  "Sokki · jetzt", 76 px high). Picked B: "Sokki" small over the title.
- D3 Time: A (nothing shown), B (a text countdown), C (a bar without the
  hover stop). Picked D: the bar, and the mouse stops it.
- D4 Key: B (no key), C (key only on hover), D (key only in a tooltip;
  against `shortcuts.md` rule 2). Picked A: ⌥M answers, chip in the button.
- D5 "Nothing saved": A (footer only), B (a macOS banner), C (a row top
  right). Picked D: the recording pill says it for 4 s.

A night test with the real mouse (`scripts/night/test-meeting-row.sh`, in
its own test app "Sokki Test Night") exists but hasn't run: Robin,
30.11.: "not important enough, I'll see over time."

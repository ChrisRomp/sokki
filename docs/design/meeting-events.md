# Announcing meeting events (norm, decided 30 Nov 2026)

How Sokki tells the person that something happened with a meeting: a call
was found, a calendar meeting is about to start, a call ended, a recording
runs, a meeting held nothing, something failed. Robin, 29 Nov 2026: "ich
glaube hier konvergiert gerade ein Design, was gut ist, das sollte aber auch
entsprechend dokumentiert sein."

Everything below is decided: from a shipped version or a pick of Robin's.
The five points where the shipped surfaces differed (D1–D5) had four
versions each on the design canvas, page "Normen"; Robin picked the
recommended one for all five on 30 Nov 2026: "D1 fide ich gut! A darin.
D2, B. D3 D. D4 A. D5 D. Super vorschläge! Ja bitte so umsetzen! Und
sicherstellen, dass das alle zukünftigen agents wissen, dass das unser
design ist." The code follows since the same day.

Inventory, measurements and sources: `docs/research/meeting-events-2026-11.md`.

## Which event uses which surface (decided)

| Event | Surface | Stays | Source |
|---|---|---|---|
| A call app takes the microphone ("Call in Zoom") | **Meeting row** top right (`meeting/prompt.rs`, `Kind::Started`) | 45 s (bar), then counts as "Nicht jetzt" | Shipped 0.2.30 as a card; a row since D1 (30.11.). Sokki's mark and name since 0.2.35 (Robin 27.11.: "Da muss unbedingt unser Icon rein, und sokki mit Namen, sonst checkt man das nicht!") |
| A calendar meeting starts in three minutes | **Meeting row** top right (`meeting/reminder.rs`), also while another meeting records (7 Dec 2026, "Staying out of the way") | From 180 s before the start (`LEAD_S`; 60 s until Robin 03.12.2026: "lass es uns auf 3 min setzen per default"; since 9.12. 1, 3, 5 or 10 min, `meetings.reminder_lead_s`) until the meeting ends, or a click | Design 1N, Robin's pick 29.11.; ships in 0.2.51 |
| The call ended while Sokki records ("Call beendet") | **Meeting row** top right (`Kind::Ended`), "Beenden" and "Weiter aufnehmen" | 4 s (bar), then stops | Robin's pick 30.11., canvas Call-Ende-1 (`docs/research/call-prompt-and-call-end-2026-11.md`) |
| Sokki records a call it can write in (Zoom, Teams, Meet), chat notice set to "Jedes Mal fragen" (default "Nie": no row, Robin 7.12.: "Wir wollen den User nicht direkt nerven") | **Meeting row** top right (`Kind::ChatNotice`): "Du nimmst auf", one button "Im Chat Bescheid geben" (no app name, Robin 8.12.: "The user knows in what kind of meeting he is"), gear to the choice in Settings | 20 s (bar), then nothing is posted; goes when the recording ends | Robin's picks 6.12. (settings: a list "Jedes Mal fragen · Immer posten · Nie") and 7.12.2026 (canvas Chat-Zeile-3, "mitteilen", not "sagen"; `docs/research/chat-notice-2026-12.md`) |
| A meeting started by itself (Auto-Start) | **Meeting row** top right (`Kind::AutoStarted`) | 20 s (`auto::CARD_S`, bar) | Canvas M2.2, shipped |
| A meeting records | **Recording pill** top centre (`meeting/indicator.rs`) | The whole recording | Shipped; glass under a dark veil since Robin 20.11.: "man sieht gar nichts" with Liquid Glass. On macOS a screen button left of stop adds the screen to the running meeting or takes it out (blue with a red dot while in); without Screen Recording allowed, "Im Sokki-Fenster erlauben" under the pill for 4 s, and Sokki's window comes forward with the Screen Recording dialog (once per meeting; 8.12.2026). Robin's pick A, 7.12.2026 (`docs/research/screen-recording-start-2026-12.md`). What the video shows: every start with the screen opens macOS's own picker (window, app or display), as Google Meet and Loom ask; the pill says "Wähle, was aufgenommen wird …" until the choice, then what was chosen ("Chrome-Fenster", "Zoom", "Bildschirm") left of the screen button; closing the picker leaves the meeting without its screen, no error. Robin's pick 2, 10.12.2026: "It's a known and understood pattern" (`docs/research/screen-picker-2026-12.md`) |
| Screen Recording isn't allowed: once at a launch (never offered before, setup's row counts), or once per meeting that wants its screen | Not a meeting event but setup: **Sokki's window comes forward with a dialog** (`video::ask_for_permission`, `ScreenPermissionDialog.tsx`): "Bildschirmaufnahme erlauben", three steps, "Später" and "Erlauben"; after "Erlauben" it waits for macOS and closes itself | Until answered; "Später" asks nothing more | Robin's pick B, 2026-12-08: "So Setup-Geschichten finde ich besser, wenn Sokki in den Vordergrund kommt mit der Meldung … falls der User die Erlaubnis nicht gibt, dann müssen wir auch Ruhe geben"; `docs/research/screen-recording-start-2026-12.md` |
| Live transcript while recording | In the window's reader, newest line at the bottom, follows like a chat | While recording | Robin 27.11., "1 · Nebeneinander" (MEETINGS.md, Own notes) |
| A meeting held no speech and was dropped | The **recording pill** comes back and says "Keine Sprache, nichts gespeichert." (`indicator.rs` `flash_no_speech`); the window's footer too | Pill 4 s, footer 20 s (`NO_SPEECH_SHOWN_MS`) | Footer shipped 0.2.45 (`736d1221`); pill D5 (30.11.) |
| The note is ready | **Nothing** (no macOS banner; the note appears in the window's list) | – | Robin 01.12.2026: banners piled up in macOS Notification Center ("das brauchts nicht, weg damit") |
| The notes mail waits before it goes out (15 min after the note, so a wrong name can be fixed first) | **One line under the speakers** in the meeting: "Notizen gehen um 14:47 an Lea Brandt, Jonas Weber · Jetzt senden · Nicht senden" (`MailWaiting.tsx`); no banner | Until it goes or is held | Robin 03.12.2026: pick B of four (canvas "Offen"); `docs/research/notes-mail-delay-2026-12.md` |
| Something Sokki did by itself failed and one click fixes it: the notes mail or the Slack huddle post, because Gmail's or Slack's sign-in ran out | **Meeting row** top right (`Kind::Fix`): "Notizen nicht gesendet" over "Gmail ist abgemeldet", one button "Gmail verbinden" that starts the sign-in, X; plus a notice and a line with the same button on the note (`fix-in-place.md`) | No bar: until answered, the fix came another way, or 1 h; waits for a question that is up | Robin 14.12.2026: "open a popup and pull the user's attentions to this. within that message: A link / button that will set this up again"; form A recommended, waits for Robin's pick |
| Notes were mailed or posted to Slack, a chat post failed, mic silence warning | macOS banner under Sokki's name (`meeting/notify_macos.rs`) | macOS decides | Shipped; Apple's notification centre so people can turn it off per app |
| Start or stop failed | Error notice: toast in the window, tray, footer (`notices::raise`) | Toast times out; the notice stays until cleared or dismissed | `.claude/rules/notices.md` |

Rule of thumb: a **question** that only makes sense now (record this call?
keep recording?) gets a Sokki surface top right with buttons. A finished local
note stays quiet (no banner, Robin 01.12.2026). An external action or warning
that can wait (mail sent, Slack post, chat notice failed, mic silent) gets a
macOS banner, which people can silence per app (Apple HIG Notifications:
"Provide concise, informative notifications"). A **failure** goes through
`notices::raise`, never a new popup (`.claude/rules/notices.md`).

## Position, size and window type (decided)

- **Top right, 16 px from the screen's right edge, 40 px from the top**
  (just under the menu bar), on the screen with the mouse pointer. That's
  where macOS puts its own banners, so the eye already looks there.
  Source: `prompt.rs` and `reminder.rs` `position()`.
- **The recording pill alone sits top centre**: it stays the whole meeting
  and must not cover the top right, where questions come.
- **Window:** no frame, transparent, always on top, on every Space, not in
  the Dock or ⌘-Tab, `focused(false)`, `accept_first_mouse(true)`: a click
  works at once even though Sokki isn't the active app. A non-activating
  panel (`floating::keep_focus`): neither showing nor clicking it steals
  focus; the person keeps typing in Zoom or Mail. Source: `prompt.rs`
  `show()`.
- **Several at once** stack downwards with 8 px between rows
  (`reminder.rs`, `ROW_GAP`).
- **Test mode** builds the window hidden (`SOKKI_TEST_MIC`); no test puts a
  window on Robin's screen (`.claude/rules/testing.md`).

## Anatomy (decided; D1, D2, D4)

Every question top right is one **row** (D1): the calendar reminder (1N),
the call, the call's end and the Auto-Start card share one form.

1. **The Sokki app icon** on the left (`SokkiAppIcon`, 28 px; `logo.md`), never an invented icon (Robin 27.11.: the real logo only).
2. **"Sokki", small, over the first line** (D2): 10.5 px, semibold,
   `#A5A6A9`, as macOS shows an app's name. Then at most two short lines:
   what happened, in the person's words ("Call in Zoom"; "10:00 – 10:30"
   over "Wochenplanung"; "Call beendet" over "Endet in 4 s").
3. **One primary button** (filled, `#3567CC`, 30 px high, radius 8, at
   least 104 px wide) that does the likely thing, with the **meeting key
   (⌥M) in a chip** (D4, `shortcuts.md`): the key answers the question. A
   meeting that can be joined or recorded with the screen gets the screen
   half on the right of that button (canvas 1U). "Call beendet" keeps two
   buttons, "Beenden" and "Weiter aufnehmen" (Robin's pick Call-Ende-1).
4. **A gear** (26 px, ghost) to the switch that turns this kind of event
   off, in Settings › Meetings: the reminder's switch, or "Bei Calls
   fragen" for the call. The person stops an annoyance where it shows up.
5. **An X on hover** over the top left corner, 20 px, like a macOS
   banner. Closing is "no" (for the call: "Nicht jetzt") and records
   nothing.
6. **Hover and pressed** on every button (Robin 2026-12-08: "I see no
   button highlighting … that makes the banner seem broken to me"; Robin's
   pick A "Aufhellen" of four, 8.12.: "yep, A.", `docs/research/banner-hover-2026-12.md`):
   the button under the mouse gets lighter, pressed darker, 0.12 s. Primary
   `#3567CC` → `#3D70D6` with a 1 px inner edge of 28 % white (as light as white text allows, 4.7:1; `#4B80E6` from the canvas failed `tests/contrast.spec.ts` at 3.8:1), pressed `#2B55AD`; each half of a split lights up
   on its own. Gear, switch, "Beenden": a 12 % white fill and white ink. X:
   `#5D5E65`. The row itself doesn't change. The window is never key, so
   CSS `:hover` never fires while another app is in front: the app tells
   the page which button the mouse is on (`pointer::BUTTON_EVENT`, the page
   marks it `data-hover`).
7. **A thin bar** along the bottom (3 px, 14 px in, 2 px up) when the
   question answers itself (D3): blue, draining to the default answer. The
   reminder's bar is amber and fills with the meeting's time.

Row: 460 × 56, radius 14, background `rgba(58,59,64,.96)` with a 14 %
white hairline, in a clear window with 14 px around it for the X and the
shadow (Auto-Start: 345 × 52). 460 is the narrowest width at which "seit
10 Min. · noch 31 Min." still fits next to "Zoom ⌥M" and the screen half.

## The meeting key (decided; D4)

While a question is top right, ⌥M (the meeting key as set) answers it
instead of starting or stopping a meeting by itself
(`actions.rs` `MeetingAction`): "Call in Zoom" → record, a calendar
reminder → its first row's button (join or record; during a recording it
ends that one first; the key runs exactly the click's path, so "Meet ⌥M"
opens Meet in front and records, tested in `scripts/test-meeting-reminder.sh
key_join`), "Call beendet" →
"Beenden" (what the key does during a recording anyway). Only the button
the key presses shows the chip: the first reminder row, the call's
"Aufnehmen", none on "Call beendet" (its key goes to the secondary
"Beenden", and rule 2 of `shortcuts.md` keeps chips off secondary buttons).

## A reminder without a call link (built as A on 15.12.2026; Robin's pick open)

Robin 15.12.2026, after ⌥M on a reminder only recorded: "it wasn't clear to
me that it's gonna be via phone". The row was right (the event had no link,
so its button records), but it didn't say so. Since then a row without a
call link says what the event offers, in the place the call's time span
would take, and keeps the button "Aufnehmen ⌥M":

- a phone number (a `tel:` link, or a number in the location, link or
  notes): "10:00 · Telefonat", the title followed by "· +49 171 2345678";
- a location that isn't a link: "10:00 · Vor Ort", the title followed by
  "· Café am Markt";
- nothing: "10:00 · Kein Link".

The title wins the width; the number or place gets what's left and ends in
"…". Once begun: "noch 25 Min. · Telefonat". Same 460 px row, same button,
same key; the kind is in light grey, not a colour, so the row doesn't read
as a warning. Four versions on the canvas page "Offen · Erinnerung ohne
Call-Link" (A this one, B a wider row, C a button "Anrufen", D a hint strip
under the row), A recommended and built; once Robin picks, this section
says which (`docs/research/reminder-without-link-2026-12.md`).

## Timing (decided; D3)

- **Appears at once** when the event happens; the window is built off the
  main thread, so nothing waits for it (AGENTS.md "Every action feels instant").
- **A question that has a default answers itself**, and a bar shows when:
  no answer to "Call in Zoom" is "Nicht jetzt" after 45 s; no answer to
  "Call beendet" is "Beenden" after 4 s; the Auto-Start card goes after
  20 s.
- **The mouse on the row stops the time** (D3; WCAG 2.2.1: "Let users turn
  off, adjust, or extend time limits"): the bar and the countdown stand
  still, and the deadline in Rust moves by as long as the mouse stayed.
  The page can't see the mouse itself (a window that isn't key gets no
  mouse moves, `docs/research/pill-pointer-2026-11.md`), so `prompt.rs`
  `track_hover` checks it ten times a second and tells the page.
  Since 30 Nov 2026 this holds for every surface that goes away by itself,
  and the time goes on with at least 1 s when the mouse leaves:
  `disappearing.md`.
- **A reminder stays as long as it's true**: until the meeting ends.

## A meeting that held nothing (decided; D5)

After a stop, when the meeting had no speech and was dropped, the recording
pill comes back for 4 s with the Sokki mark and "Keine Sprache, nichts
gespeichert." (4 s like a notice on the dictation pill, `overlay.rs`
`NOTICE_HOLD`), then goes. The eye is on the pill after "Beenden". Only when
the pill was up in this run and nothing records; a new recording takes the
pill back at once. The window's footer still says it for 20 s.

## Staying out of the way (decided)

- Never takes focus, never comes in front of the window the person types in
  (`focused(false)`), **also not on a click**: closing or answering a row
  leaves the person where they were (Robin 05.12.2026: "ich will dann
  einfach weitermachen"). Every floating window goes through
  `floating::keep_focus`; only the gear and a click on the recording pill's
  body open Sokki.
- **"Join" ends in the call, not in Sokki** (Robin 10.12.2026: "Dann komme
  ich auf sokki, statt auf den neuen Google meets tab in chrome. Letzteres
  wäre offensichtlich geiler – gleiches für alle OSs und alle Meeting
  platformen"). The recording starts first, then the link opens from inside
  Sokki, and for 4 s after that Sokki hands the front back to the app that
  opened the link whenever Sokki itself is in front (`meeting/join_front.rs`).
  Meet, Zoom, Teams, Webex and any other link work the same: the browser,
  or the call app it starts, ends up in front. The one exception is "Join
  with screen" without Screen Recording allowed: Sokki's window then comes
  forward with the dialog, as decided on 08.12. Today only macOS has the
  reminder; a host that adds one (Windows, Linux `crates/sokki`) keeps the
  same rule. Cause and measurements: `docs/research/join-focus-2026-12.md`.
- No sound, no bounce in the Dock.
- One surface per event; a newer one replaces the older of the same kind
  (`prompt.rs` bumps `round`, so a late click can't answer the next
  question).
- **A reminder comes also while Sokki records** (back-to-back meetings,
  decided 7 Dec 2026). It looks exactly as always, same row, same words,
  same button; Robin: "Ich glaube ich würde es bevorzugen, dass die
  notification … Genua [genau] gleich aussieht wie sonst. Sonst ist man eher
  verwirrt. Sie sollte halt KOMMEN, auch WENN man in nem Meeting ist."
  Its button (and ⌥M) first ends the running recording, which becomes its
  note as after "Beenden", then records the next meeting as its own and
  opens the call in front (`reminder.rs` `act`). Ignored, the row stays
  until the meeting ends, as always; nothing splits by itself. Until then
  (0.2.51–0.2.126) the reminder stayed away during a recording and was
  marked done, so it didn't come back after it either. Four versions
  (a "Wechseln" button, two buttons, a part of the recording pill, a split
  at the start time) were drawn; Robin picked the plain row.
- Apple HIG Alerts: "Use alerts sparingly … they interrupt the current
  task." Sokki uses no modal alert for meeting events.

## Wording (decided)

Brand voice: every word counts (memory `sokki-brand-voice`).

- Title says what happened, not that Sokki noticed: "Call in Zoom", not
  "Zoom meeting started" or "Sokki hat einen Call erkannt" (canvas
  Prompt-Sokki-1, 0.2.35).
- Buttons say the result in one or two words: "Aufnehmen", "Beenden",
  "Weiter aufnehmen", "Zoom" (the button joins Zoom). No "OK", no app name
  in a button (Apple HIG Notifications: "Don't include your app name … in
  the button label"). The call app's name is fine where the button acts
  in that app: "Zoom" joins Zoom. The chat button says "Im Chat
  Bescheid geben" / "Post it to the chat", without the app: the person knows which
  call they're in (Robin's pick 8.12.2026; it was "Im Zoom-Chat mitteilen").
- A second line only when it changes what the person does ("Endet in
  4 s"). The call row dropped "Sag allen, dass du aufnimmst." for "Sokki"
  (D2 B, D4 A had no hint line); the chat notice
  (`meeting/chat_notice.rs`) tells the others. The chat row shows no
  quote of the line either (Robin 6.12.: "zu crowded"); Settings shows it.
- Du, present tense, no exclamation marks.
- Same verb for the same act everywhere: "Beenden" (call row, footer),
  "Aufnahme beenden" (the pill's stop tooltip), "Endet in 4 s". The older
  canvas designs still say "Stoppen"; new designs use "Beenden".

## Decisions (canvas page "Normen", Robin 30 Nov 2026)

| | Where the shipped surfaces differed | Picked |
|---|---|---|
| D1 | **Form.** Call card 360 × 148 with two buttons vs. reminder and Auto-Start rows. | **A:** every question is a row. (The screen option is the button's screen half as in the reminder, canvas 1U, not a gear menu.) |
| D2 | **Mark.** App icon picture + "Sokki" + "jetzt" on the card vs. the bare mark on rows. | **B:** the mark plus a small "Sokki" over the first line of every row. |
| D3 | **Timing shown or not.** Only the reminder showed its time; nothing paused on hover. | **D:** a bar drains for every self-answering question, and the mouse stops it. |
| D4 | **Key on the primary.** ⌥M started a meeting but didn't answer a question. | **A:** ⌥M answers the question top right; the chip is in the button it presses. |
| D5 | **Where "nothing saved" shows.** Footer text only. | **D:** the recording pill says it for 4 s. |

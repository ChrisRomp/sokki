# A reminder one minute before a calendar meeting (Nov 2026)

**Date:** 2026-11-27. **Task:** Robin: "I do like these meeting reminders 1 minute before a meeting starts in order to join the call. Maybe Sokki can do something similar? Let's explore the design for it." Design first, nothing built yet. Find out what Sokki already has, what is missing, how others do it, and draw four versions (Sokki app canvas, page "Offen", row "Erinnerung 1 Minute vor dem Meeting"), drawn as full Mac screens at real size (1512 × 982). Robin then asked for version 1 with the switch above "Beitreten" and variations of it (1A–1D, same row), all with the real Sokki mark (`src/components/icons/SokkiLogo.tsx`), never a made-up icon. Board card `meeting-reminder`.

## What Sokki already has (code, 2026-11-27)

| Piece | Where | What it gives the reminder |
|---|---|---|
| Mac calendar through EventKit | `src-tauri/src/meeting/calendar.rs`, `src-tauri/swift/calendar.swift` | `access()` (never asks), `request()` (macOS prompt, once), `events(from, to)` with title, start, end, URL, location, notes, attendees, account. Test mode `SOKKI_TEST_CALENDAR=<events.json>` replaces the calendar, so the test app never asks. |
| Call links in an event | `crates/meeting-mail/src/calendar.rs`: `meeting_links`, `link_service` | Finds Zoom, Meet, Teams, Webex, Slack, GoTo, Chime and Whereby links in the URL field, the location and the notes. Lookalike hosts (`zoom.us.evil.com`) are refused; tested. |
| Which event a recording belongs to | same file, `find_event` | Picks the overlapping event; with two at once, the one whose link matches the call app. |
| Calendar permission | `Info.plist` (`NSCalendarsFullAccessUsageDescription`) | Already asked on the first "Send to everyone" (mail). Whoever gave it there needs no second prompt. |
| Call detection and the "record this call?" window | `meeting/detect.rs`, `meeting/prompt.rs`, page `src/meeting-prompt/` | When a call app takes the microphone, Sokki asks (45 s). **If a recording is already running, it doesn't ask** (detect.rs, `MeetingEvent::Started`): join-and-record from the reminder causes no second question. |
| Small top-right glass window | `prompt.rs` `Kind::AutoStarted` (canvas M2.2) | Always on top, takes no focus, X over the corner on hover, hand cursor. The reminder card can be a new `Kind` of this window. |
| Recording pill | overlay | Where a started recording shows; version 2 and 4 turn into it. |
| Notifications under Sokki's name | `meeting/notify_macos.rs` (UserNotifications) | Banner with a click handler; no action buttons yet (needs a `UNNotificationCategory`). |
| Starting a meeting | `meeting::start_meeting(app, source_app)` | Measured 31–35 ms click to recording (AGENTS.md, 7c1a1311). |

## Without the calendar: call detection stays the base

Robin (2026-11-27): the prompt that appears when he joins a call worked before any calendar link, and it matters for everyone who doesn't use the Mac calendar or doesn't want to connect it.

How it works (`crates/meeting-detect`): every 2 s Sokki asks Core Audio which processes are using the microphone (`kAudioProcessPropertyIsRunningInput`, the same signal as the orange dot in the menu bar). It matches them against a list of call apps by bundle id and executable path, including browser helper processes that hold the mic for Meet or Teams in a browser. When one starts, Sokki shows "Diesen Call aufnehmen?" (`meeting/detect.rs`); when it lets go, "Call beendet". Linux does the same through PipeWire. It needs no calendar and no permission besides the microphone, which Sokki already has.

So the reminder is only an addition: it comes one minute **before** the call, only with calendar access. Without the calendar nothing changes: joining a call still brings up the record question. With the calendar, the two hand over: a recording started from the reminder means detection doesn't ask again.

## What is missing

1. **A scheduler:** read the next hours of events (EventKit change notification plus a timer), fire one minute before each event's start. Skip all-day events, declined events, and events that ended.
2. **Opening the call:** `open <url>` with the event's link. An `https://zoom.us/j/…` link opens a browser tab first, which then hands over to Zoom; Zoom's own `zoommtg://` scheme and Teams' `msteams:` scheme open the app directly (MeetingBar does this per service; the exact rewrites must be checked when building). Meet and Whereby stay in the browser.
3. **The window itself** (one of the four versions) and its translations.
4. **One opt-in:** a switch "Remind me before meetings" in Settings › Meetings. Switching it on calls `calendar::request()` once (macOS prompt); off by default for everyone, because without calendar access it can't work. Nothing else needs a permission: opening a URL needs none.
5. **No double question:** after "join only" (version 4) the existing call prompt would still ask "record this call?" when Zoom takes the mic. The reminder must tell detection that the user already answered for this event.

## How others do it

| Product | When | How it shows | Click does | Source |
|---|---|---|---|---|
| Granola | 1 min before, only events with 2+ attendees | its own pop-up window, not a macOS notification | opens the event's call link and the note, starts transcribing | docs.granola.ai, "Notifications" |
| The app in Robin's screenshot | 1 min before | dark pop-up: time, title, X, big "Start Meeting", switch "Automatically record" | joins; records if the switch is on | Robin's screenshot, 2026-11-27 |
| MeetingBar (open source) | menu bar shows the next meeting all day; optional notification | menu bar item and notification | joins, opening each service in its own app or a chosen browser; Slack huddles in Slack | github.com/leits/MeetingBar README |
| macOS notifications | any time | banner (gone after ~5 s) or alert (stays), the user picks in System Settings | buttons only on hover | support.apple.com mh40583 |

macOS details that decide version 3: a banner disappears on its own; it only stays if the user switches Sokki to "Alerts" in System Settings. During a Focus, a notification only gets through if it's marked time-sensitive and the user allowed that for Sokki in the Focus; apps can't check whether it got through (Apple developer forum thread 700884; UNNotificationInterruptionLevel.timeSensitive docs).

## How this fits Sokki's rules

- **Never records without an opt-in** (task, and "Meeting startet von selbst"): the reminder only records after a click on a button that says so (versions 2, 3, 4) or with a switch the user turned on (version 1). Ignoring or closing the reminder records nothing.
- **Sokki does the step itself** (AGENTS.md): the click both opens the call and starts the recording; no "now press record". Version 4 does this in one click with consent per meeting.
- **Every action feels instant** (AGENTS.md): on the click, the recording starts first (31–35 ms), the window turns into the pill at once, and the call app opens behind it. Opening Zoom can take seconds; the UI doesn't wait for it.
- **As few rules as possible:** Granola's "2+ attendees" rule is not copied until a real case shows it is needed; a solo focus block with a Meet link would get a reminder, which may turn out to be annoying. Watch for it.

## Edge cases the designs cover

- **1 minute before.**
- **Started, not joined:** the reminder stays and says "läuft seit 3 Min."; it goes away when the call app takes the microphone (call detection) or the event ends.
- **Two events at once:** both in one place, each with its own button.
- **No call link:** an in-person meeting; the button only records.

## Robin's decisions (2026-11-29)

- Size: the compact row from 1D's "two events" state, one row per meeting (drafts 1E–1H).
- Always record: the button joins and records in one click; whoever doesn't want a recording closes the row (X on hover). The button carries the recording dot, so the click is the consent; ignoring or closing records nothing. No switch.
- A running meeting shows how long it still goes ("seit 3 Min. · bis 10:30").
- A gear opens Settings › Meetings at the switch "Vor Meetings erinnern" (board Erinnerung-1E-Einstellungen).

## Built (2026-11-29, design 1N)

Robin's pick: the button names the service ("Zoom", "Meet", "Teams"; he didn't recognise the drawn app logos), a microphone and "Aufnehmen" in person. Code: `crates/meeting-mail/src/reminder.rs` (which events, pure), `src-tauri/src/meeting/reminder.rs` (watcher, window, clicks), page `src/meeting-prompt/` (`kind=reminder`), switch in Settings › Meetings.

- Rule added: an event without a call link needs another person, otherwise a focus block or a lunch would bring a reminder. Events with a link count even alone.
- While a meeting records, no reminders; after "join" the other rows of that minute go too.
- Tests: 7 unit tests (`cargo test -p meeting-mail reminder`), 8 Playwright tests (`tests/meeting-reminder.spec.ts`), Sokki Test headless (`scripts/test-meeting-reminder.sh`, made-up events): join, record, close and gear each do what they should, and the row doesn't come back. Click to recording: 13–14 ms (join), 10 ms (record); one 665 ms on the first run right after a fresh build (opening the test microphone while the app was still starting; not seen again).
- Screen (2026-11-29): Robin noticed the screen recording was missing. Four drafts 1Q–1T, then 1U, which he picked: the button's right half is a screen icon that joins (or records, in person) with the screen in one click, hint on hover. A toggle in the button (1S) was dropped: a split button's right half usually opens a menu, and a state in it is easy to miss. The hint shows below the row; above it would cover the menu bar.
- Not tested by an agent: the window on a real screen (hidden in test mode), a real calendar, a real call opening, and the call's end after "join".

## Where the designs are

- **Built design:** canvas page "Sokki heute", row "Meetings und Aufnahme":
  [Erinnerung-vor-dem-Meeting](https://claude.ai/artifact/11YDPuqYDQYMwLA2bMcTNK#artboard-Erinnerung-vor-dem-Meeting)
  (1N with the screen half 1U: upcoming, running, two at once, in person)
  and [Erinnerung-Einstellungen](https://claude.ai/artifact/11YDPuqYDQYMwLA2bMcTNK#artboard-Erinnerung-Einstellungen)
  (where the gear leads).
- **Screenshots of the built window** (Playwright, made-up events):
  `docs/assets/meeting-reminder/` — `upcoming-de.png`, `running-de.png`,
  `two-de.png`, `in-person-de.png`, `screen-hint-de.png`, `settings-de.png`.
  Regenerate with `bunx playwright test tests/meeting-reminder.spec.ts`
  (writes to `test-results/meeting-reminder/`).
- **Drafts not taken** were removed from the canvas on 2026-11-29 (Robin):
  1–4 (card top right with a remembered switch, pill at the bottom, macOS
  notification, one click; 4 recommended), 1A–1D (switch above "Beitreten",
  in the header, button says it, large like the model), 1E–1H (compact row:
  gear on hover, gear in the row, time bar, button says "record"), 1I–1L
  (mic switch, two lines, camera in the button, Sokki mark in the button),
  1M, 1O, 1P (camera or mic, app logo left, app logo in the button; Robin
  didn't recognise the drawn logos), 1Q–1T (screen button, screen switch,
  screen toggle in the button, two lines). The reasons are under "Robin's
  decisions" and "Built" above; the generator lives only in a session
  scratchpad, so the drafts are not kept elsewhere.

## Open questions for building

- Google Calendar used only in the browser (not added to the Mac's Calendar app) is invisible to EventKit (KNOWN_ISSUES, mail section). Sokki already signs in to Google for `gmail.send`; reading the calendar would need the `calendar.events.readonly` scope (a sensitive scope: Google's verification). Not needed for Robin if his calendar is in Calendar.app.
- Zoom/Teams app-scheme rewrites: verify on a real install, fall back to the https link.
- The minute before: fixed at 1 min, as in Robin's request.

## Sources

- Granola: https://docs.granola.ai/help-center/taking-notes/notifications
- MeetingBar: https://github.com/leits/MeetingBar
- macOS notification settings: https://support.apple.com/guide/mac-help/mh40583/mac
- Time-sensitive interruption level: https://developer.apple.com/documentation/usernotifications/unnotificationinterruptionlevel/timesensitive
- Focus and notifications, no API to check: https://developer.apple.com/forums/thread/700884
- Sokki code as listed above (branch `claude-r/meeting-reminder`, base 225754ae).

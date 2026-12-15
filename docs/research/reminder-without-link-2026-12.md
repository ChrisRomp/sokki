# Reminder without a call link (2026-12-15)

**Task.** Robin, 15.12.2026: with the reminder up, ⌥M "just started a
recording" and didn't open Google Meet. Then: "maybe that was just now,
because the meeting doesn't have a meeting link and he actually wants to
call me via phone", and "it wasn't clear to me that it's gonna be via
phone". Fix ⌥M if it's wrong; make a link-less reminder say what it is.

**What the log showed.** The reminder that morning had one row of kind
"in person" (no call link in the event); ⌥M answered it with "record",
which is that row's button. The key was right, the row was unclear. With a
Meet link, ⌥M takes the click's path: recording first, then the link opens
in front (`scripts/test-meeting-reminder.sh key_join`, test mode logs
"would open the call link (meet.google.com)").

**Found on the way.** A recording started from the reminder had no guests
and the title "<Service>, HH:MM" until the summary: it starts up to 10 min
before the event and the lookup matched by time overlap. Fixed by handing
the reminder's event to the recording (`carry_event`).

**What the row says now (version A, built).** Without a link, the time
line ends in the kind: "Telefonat" (a number from a `tel:` link, the
location, the link or the notes), "Vor Ort" (a location that isn't a URL),
"Kein Link"; the number or place follows the title. The button stays
"Aufnehmen ⌥M". Phone detection (`meeting_mail::reminder::phone_number`):
a run starting with "+", "0" or "(", 7–15 digits, only " -./()" between,
not inside a word. It leaves out dates, "Meeting-ID 123 4567 8901",
"PIN 0815", "Raum 0.12", version numbers (unit tests).

Widths measured in the 460 px row (12 px text): the time line has 161 px
next to the button; "· Telefonat +49 171 2345678" needed 237, "· Vor Ort
Café am Markt" 202, "· Kein Link im Termin" 178. Hence the kind alone in
the time line and the detail after the title, and "Kein Link" short.

**Versions drawn** (Claude Design, canvas "Sokki Erinnerung ohne
Call-Link", https://claude.ai/artifact/CF5bhKpv7RwSj4d5skwqsG, page
"Offen · Erinnerung ohne Call-Link"; the main canvas wasn't reachable from
this session's account):

- **A** (recommended, built): kind in the time line, detail after the
  title. Same row, same width, nothing new to learn.
- **B**: a wider row (540 px) with everything in the time line. Reads in
  one line but is the only row of another width.
- **C**: the phone row's button says "Anrufen" with a phone icon and opens
  `tel:` besides recording. One click more done, but a Mac call by
  `tel:` hands off to FaceTime/iPhone, which not everyone has set up, and
  ⌥M would then start a phone call.
- **D**: a strip under the row ("Kein Call-Link · Telefonat …"). Clearest,
  but a second surface for one fact.

Robin's pick: open. Record it here and in `docs/design/meeting-events.md`.

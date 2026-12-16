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

**Fixed 16.12.2026: German dates were phone numbers.** The second reviewer
found that "Verschoben vom 03.12.2026" in the notes made the row say
"Telefonat · 03.12.2026" (released in 0.2.159; the tests had ISO dates
only). First fix (5d5011751): a "0" start needed a three-digit area code.
The second reviewer then found it dropped two-digit area codes (Vienna 01,
Milan 02, Rome 06, France), still read "KW (49) 03.12.2026", "+1
03.12.2026", "Hotel: 03.12.2026" (the "tel:" in "Hotel:"), "0900-1700" and
"03122026", and lost "0171 2345678 / 03.12.2026" (one run over 15 digits).

Two more reviews (c2129df72, 5d14f753a) found shapes inside a number read
as dates or times: "01.02.03.04.05", "0711-12-34-56", "0800-1234-1200",
"+49 30 12122019", "040 1030-1215" (an extension), "(030) 12-11-56"; a
`tel:` link that ran on into a date; and an overflow (panic in debug) on a
group of 10+ digits after "49-".

Now (`date_or_time`): the start stays "+", "0" or "(" plus a digit. A date
or time at the start of a run is skipped: day and month in either order
with ".", "/" or "-" and a 2- or 4-digit year or none ("03.12."), ISO,
ddmmyyyy, "HHMM-HHMM", "14:00". Inside a run only what no number looks
like ends it: a 4-digit-year date, ISO with a real year, month and day,
"03.12.", "14:00"; the short shapes stay blocks of the number. A year that
goes on with the same separator is no year ("01.02.03.04.05"). `tel:`
counts only as a word of its own and uses the same run. A fourth review
(of 0b34774ba; fix 4e8e3e91a) found the month or year of "12.03.2026" or "2026-12-03"
starting a number ("03.2026 15"): a date is now skipped whole wherever the
scan meets it, and a four-digit block after day and month must be a
19xx/20xx year to count. A fifth review (of 4e8e3e91a; fix da86c98c7):
"0151-1234 5678" was lost as a time range, so "HHMM-HHMM" with a block of
three or more digits after it is a number now, and a `tel:` link holds at
most 15 digits too. A sixth review (of da86c98c7): dotted times ("09.00 -
10.30"), dates with spaces ("03. 12. 2026") and "0830 - 0945 3 Personen"
were numbers; now skipped. The sixth review also said this is many
heuristics for one real case (AGENTS.md "As few rules as possible"); the
release manager asked for each finding to be fixed with a test, and from
here on new rare shapes go to KNOWN_ISSUES unless a real event shows one.
A seventh review (of 553cf6a74) found only such shapes; a two-digit year
after a space ("03.12. 06 1234 5678") was fixed, the rest is in
KNOWN_ISSUES and accepted with REVIEW_ACK. An eighth review (of
ab21416b5): a `tel:` link that looks like a time ("tel:0800-1234") was
dropped; a link's start is now a number whatever it looks like. Accepted on
purpose: "dd.mm." ends a number ("089 1234 12.11." gives "089 1234") so that
"0171 2345678 / 03.12." doesn't take the date in; neither has a real case.
Cases: `phone_numbers_and_what_only_looks_like_one`; open gaps:
KNOWN_ISSUES.md (Calendar).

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

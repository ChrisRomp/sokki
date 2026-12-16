//! Which calendar events get a reminder right now: three minutes before an
//! event starts, until it ends (Robin, 2026-11-27: "these meeting reminders
//! 1 minute before a meeting starts in order to join the call"; design 1N,
//! 2026-11-29; three minutes since Robin, 2026-12-03: "lass es uns auf 3 min
//! setzen per default"), at most until 20 minutes into it ([`LATE_S`]). Pure; the host reads the events and draws the row
//! (`src-tauri/src/meeting/reminder.rs`).

use crate::calendar::{meeting_links, CalendarEvent, Kind, Service, Status};
use serde::Serialize;

/// How long before the start the reminder comes, unless the person set
/// another lead (`meetings.reminder_lead_s`).
pub const LEAD_S: f64 = 180.0;

/// The leads the settings offer, in seconds.
pub const LEADS_S: [f64; 4] = [60.0, 180.0, 300.0, 600.0];

/// How long after the start it may still come. Later, the person is in the
/// meeting or skipped it (Robin 2026-12-08: "don't show the reminder after
/// 20 min into the meeting anymore"; a restart at 81 min had brought it
/// back).
pub const LATE_S: f64 = 1200.0;

/// One row of the reminder.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reminder {
    /// Stays the same for the event's occurrence; closing it remembers this.
    pub key: String,
    pub title: String,
    /// Unix seconds.
    pub start: f64,
    pub end: f64,
    /// The service's short name for the button ("Zoom", "Meet", "Teams").
    /// `None`: no call link, the button only records.
    pub service: Option<String>,
    pub link: Option<String>,
    /// Without a call link: what the event offers instead, so the row says
    /// at a glance that there is nothing to join (Robin 2026-12-15: "it
    /// wasn't clear to me that it's gonna be via phone"). `None` with a link.
    pub place: Option<Place>,
    /// The event itself, so a recording started from the row carries its
    /// title and guests at once (not sent to the page).
    #[serde(skip)]
    pub event: CalendarEvent,
}

/// What an event without a call link offers instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "text", rename_all = "snake_case")]
pub enum Place {
    /// A phone call: the number, as the event wrote it.
    Phone(String),
    /// A place to meet: the event's location.
    InPerson(String),
    /// Neither: no link, no number, no place in the event.
    Nothing,
}

/// What `e` offers when it has no call link: a phone number in its
/// location, URL or notes (the location first), else its location as a
/// place, else nothing. A number beats a place only in the location field,
/// so a meeting room with a number in the notes stays a place.
pub fn place(e: &CalendarEvent) -> Place {
    let location = e
        .location
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty());
    if let Some(n) = location.and_then(phone_number) {
        return Place::Phone(n);
    }
    if let Some(l) = location.filter(|l| !l.contains("://")) {
        return Place::InPerson(l.to_string());
    }
    [&e.url, &e.notes]
        .into_iter()
        .flatten()
        .find_map(|t| phone_number(t))
        .map(Place::Phone)
        .unwrap_or(Place::Nothing)
}

/// The first phone number in `text`: a `tel:` link, or a run of digits that
/// starts like a phone number does ("+", "0" or "(") and holds 7 to 15
/// digits, with only spaces, dashes, dots, slashes and brackets between
/// them. A date or a time is never taken for a number: one at the start of
/// a run is skipped ("03.12.2026", "3.12.26", "0900-1700"), and a run ends
/// before a date that can't be part of a number ("0171 2345678 /
/// 03.12.2026"); see [`date_or_time`]. Meeting IDs, PINs and room numbers
/// start otherwise or are shorter.
pub fn phone_number(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let word_before = |k: usize| k > 0 && chars[k - 1].is_alphanumeric();
    // A `tel:` link, but not the end of "Hotel:".
    for at in 0..chars.len() {
        if !chars[at..].starts_with(&['t', 'e', 'l', ':']) || word_before(at) {
            continue;
        }
        let mut k = at + 4;
        while chars.get(k) == Some(&' ') {
            k += 1;
        }
        if let Run::Number { digits, end, .. } = run_at(&chars, k, true) {
            if (3..=15).contains(&digits) {
                return Some(chars[k..end].iter().collect::<String>().trim().to_string());
            }
        }
    }
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        // A date anywhere is skipped whole, so its month or year never
        // starts a number ("12.03.2026").
        let group_starts = c.is_ascii_digit() && !word_before(i);
        let date = if group_starts {
            date_or_time(&chars, i)
        } else {
            None
        };
        if let Some(date) = date {
            i = date.end;
            continue;
        }
        let starts = (c == '+' || c == '(' || c == '0')
            && chars.get(i + 1).is_some_and(char::is_ascii_digit)
            && !word_before(i);
        if !starts {
            i += 1;
            continue;
        }
        match run_at(&chars, i, false) {
            Run::Date { after } => i = after,
            Run::Number { digits, end, next } => {
                let next_is_word = chars.get(end).is_some_and(|c| c.is_alphanumeric());
                if (7..=15).contains(&digits) && !next_is_word {
                    let n: String = chars[i..end].iter().collect();
                    return Some(n.trim().to_string());
                }
                i = next.max(i + 1);
            }
        }
    }
    None
}

/// What starts at a phone number's first character.
enum Run {
    /// A date or time: go on after it.
    Date { after: usize },
    /// Digits and separators up to `end` (after the last digit); `next` is
    /// where the run stopped.
    Number {
        digits: usize,
        end: usize,
        next: usize,
    },
}

/// The run of digits and " -./()" that starts at `chars[i]` (a "+" only
/// first). It ends at two spaces, at any other character, or before a
/// date or time that can't be part of a number. In a `tel:` link (`link`)
/// the start is a number whatever it looks like.
fn run_at(chars: &[char], i: usize, link: bool) -> Run {
    let mut j = i;
    let mut digits = 0;
    let mut end = i;
    while j < chars.len() {
        let d = chars[j];
        if d.is_ascii_digit() {
            let group_starts = j == 0 || !chars[j - 1].is_ascii_digit();
            let date = if group_starts {
                date_or_time(chars, j)
            } else {
                None
            };
            match date {
                Some(Date { end, .. }) if digits == 0 && !link => return Run::Date { after: end },
                Some(Date { sure: true, .. }) if digits > 0 => break,
                _ => {}
            }
            digits += 1;
            end = j + 1;
        } else if !(d == '+' && j == i) && !" -./()".contains(d) {
            break;
        }
        // Two spaces or a line break end the number.
        if d == ' ' && chars.get(j + 1) == Some(&' ') {
            break;
        }
        j += 1;
    }
    Run::Number {
        digits,
        end,
        next: j,
    }
}

/// A date or time found by [`date_or_time`].
struct Date {
    /// Where it ends.
    end: usize,
    /// No number has this shape: "03.12.2026", "2026-12-03", "03.12.",
    /// "14:00". Otherwise ("3.12.26", "03122026", "0900-1700") it is a date
    /// only at the start of a run; after digits it is a block of the
    /// number ("(030) 12-11-56", "040 1030-1215").
    sure: bool,
}

/// The date or time that starts at `chars[k]`, if one does: day and month
/// in either order with ".", "/" or "-" and a 2- or 4-digit year or none
/// ("03.12."), "2026-12-03", "03122026", "0900-1700", "14:00", "09.30". A year that
/// goes on with the same separator is no year: "01.02.03.04.05" is a
/// French number.
fn date_or_time(chars: &[char], k: usize) -> Option<Date> {
    let run = |k: usize| {
        chars
            .get(k..)
            .map_or(0, |r| r.iter().take_while(|d| d.is_ascii_digit()).count())
    };
    let value = |k: usize, n: usize| -> u32 {
        chars[k..k + n].iter().fold(0u32, |v, d| {
            v.saturating_mul(10)
                .saturating_add(d.to_digit(10).unwrap_or(0))
        })
    };
    let at = |k: usize| chars.get(k).copied();
    let goes_on = |end: usize, sep: char| at(end) == Some(sep) && run(end + 1) > 0;
    let time = |k: usize| run(k) == 4 && value(k, 2) <= 23 && value(k + 2, 2) <= 59;
    let year = |k: usize| matches!(value(k, 2), 19 | 20);
    let found = |end: usize, sure: bool| Some(Date { end, sure });
    let a = run(k);
    // 14:00
    if (1..=2).contains(&a) && at(k + a) == Some(':') && run(k + a + 1) == 2 {
        return found(k + a + 3, true);
    }
    // Day and month (either order), then a year or nothing; "03. 12. 2026"
    // too.
    let sep = at(k + a).filter(|s| ".-/".contains(*s));
    if let Some(sep) = sep.filter(|_| (1..=2).contains(&a)) {
        let space = |p: usize| p + usize::from(sep == '.' && at(p) == Some(' '));
        let m = space(k + a + 1);
        let b = run(m);
        let day_month = (1..=2).contains(&b) && {
            let (x, y) = (value(k, a), value(m, b));
            (1..=31).contains(&x) && (1..=31).contains(&y) && x.min(y) <= 12
        };
        if day_month && at(m + b) == Some(sep) {
            let dot = m + b + 1;
            let y = space(dot);
            let c = run(y);
            let end = y + c;
            let full_year = c == 4 && year(y);
            // After a space only a full year: "03.12. 06 1234 5678".
            let short_year = c == 2 && y == dot;
            if (short_year || full_year) && !goes_on(end, sep) {
                return found(end, full_year);
            }
            if c == 0 && sep == '.' {
                return found(dot, true);
            }
        }
    }
    // 09.30, not in a dotted chain
    if a == 2
        && at(k + 2) == Some('.')
        && run(k + 3) == 2
        && value(k, 2) <= 23
        && value(k + 3, 2) <= 59
        && !goes_on(k + 5, '.')
    {
        return found(k + 5, false);
    }
    // 2026-12-03
    if a == 4
        && year(k)
        && at(k + 4) == Some('-')
        && run(k + 5) == 2
        && (1..=12).contains(&value(k + 5, 2))
        && at(k + 7) == Some('-')
        && run(k + 8) == 2
        && (1..=31).contains(&value(k + 8, 2))
        && !goes_on(k + 10, '-')
    {
        return found(k + 10, true);
    }
    // 03122026
    if a == 8
        && (1..=31).contains(&value(k, 2))
        && (1..=12).contains(&value(k + 2, 2))
        && year(k + 4)
    {
        return found(k + 8, false);
    }
    // 0900-1700, also with spaces around the dash, when no digits follow
    if time(k) {
        let mut m = k + 4;
        while at(m) == Some(' ') {
            m += 1;
        }
        if at(m) == Some('-') {
            m += 1;
            while at(m) == Some(' ') {
                m += 1;
            }
            // "0151-1234 5678" goes on: a number, not a time range.
            let mut q = m + 4;
            while at(q) == Some(' ') {
                q += 1;
            }
            let more = run(q) >= 3 || at(q).is_some_and(|c| "-./".contains(c)) && run(q + 1) > 0;
            if time(m) && !more {
                return found(m + 4, false);
            }
        }
    }
    None
}

/// The short name the button shows.
pub fn service_name(service: Service) -> &'static str {
    match service {
        Service::Zoom => "Zoom",
        Service::Meet => "Meet",
        Service::Teams => "Teams",
        Service::Webex => "Webex",
        Service::Slack => "Slack",
        Service::GoTo => "GoTo",
        Service::Chime => "Chime",
        Service::Whereby => "Whereby",
    }
}

/// The app name a recording started from the reminder carries, so the
/// recording finds its event (`calendar::app_services`) and its call.
pub fn source_app(service: Service) -> &'static str {
    match service {
        Service::Meet => "Google Meet",
        Service::Teams => "Microsoft Teams",
        other => service_name(other),
    }
}

/// The reminders due at `now` (unix seconds), earliest first.
///
/// An event is due from [`LEAD_S`] before its start until its end. Left out:
/// all-day events, events the person declined, and events without a call
/// link that have nobody else in them: a focus block or a lunch in the
/// calendar is no meeting to record. An event with a call link counts even
/// alone (someone may join who isn't invited).
pub fn due(events: &[CalendarEvent], now: f64) -> Vec<Reminder> {
    due_with_lead(events, now, LEAD_S)
}

/// [`due`] with the person's lead in seconds.
pub fn due_with_lead(events: &[CalendarEvent], now: f64, lead_s: f64) -> Vec<Reminder> {
    let mut out: Vec<Reminder> = events
        .iter()
        .filter(|e| !e.all_day && e.start - lead_s <= now && now < e.end && now < e.start + LATE_S)
        .filter(|e| is_meeting(e))
        .map(|e| {
            let link = meeting_links(e).into_iter().next();
            Reminder {
                key: key(e),
                title: e.title.clone(),
                start: e.start,
                end: e.end,
                service: link.as_ref().map(|(s, _)| service_name(*s).to_string()),
                place: link.is_none().then(|| place(e)),
                link: link.map(|(_, l)| l),
                event: e.clone(),
            }
        })
        .collect();
    out.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.title.cmp(&b.title)));
    out.dedup_by(|a, b| a.key == b.key);
    out
}

/// The occurrence's key: the reminder's row and a `calendar.upcoming`
/// hook's run are remembered by it.
pub fn key(e: &CalendarEvent) -> String {
    format!("{}|{}", e.start as i64, e.title)
}

/// A meeting the person goes to: not all-day, not declined, and with a call
/// link or someone else in it.
pub fn is_meeting(e: &CalendarEvent) -> bool {
    !e.all_day && !declined(e) && (!meeting_links(e).is_empty() || has_others(e))
}

/// Meetings a hook with `before_s` runs before now: from `before_s` before
/// the start until the start. Earliest first.
pub fn upcoming(events: &[CalendarEvent], now: f64, before_s: f64) -> Vec<&CalendarEvent> {
    let mut out: Vec<&CalendarEvent> = events
        .iter()
        .filter(|e| e.start - before_s <= now && now < e.start && is_meeting(e))
        .collect();
    out.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.title.cmp(&b.title)));
    out.dedup_by(|a, b| key(a) == key(b));
    out
}

fn declined(e: &CalendarEvent) -> bool {
    e.attendees
        .iter()
        .any(|a| a.is_me && a.status == Status::Declined)
}

fn has_others(e: &CalendarEvent) -> bool {
    e.attendees
        .iter()
        .any(|a| !a.is_me && matches!(a.kind, Kind::Person | Kind::Unknown))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::tests::event;
    use crate::calendar::Attendee;

    const T: f64 = 1_764_000_000.0;

    #[test]
    fn comes_three_minutes_before_and_stays_until_the_end() {
        let e = vec![event("Weekly", T, T + 1800.0, Some("https://zoom.us/j/1"))];
        assert!(due(&e, T - 181.0).is_empty());
        let r = due(&e, T - 180.0);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].service.as_deref(), Some("Zoom"));
        assert_eq!(r[0].link.as_deref(), Some("https://zoom.us/j/1"));
        assert_eq!(due(&e, T + 180.0).len(), 1, "still there while it runs");
        assert_eq!(due(&e, T + 1199.0).len(), 1);
        assert!(due(&e, T + 1200.0).is_empty(), "not 20 min into it");
        let short = vec![event("Kurz", T, T + 600.0, Some("https://zoom.us/j/2"))];
        assert!(due(&short, T + 600.0).is_empty(), "gone at the end");
    }

    #[test]
    fn the_lead_can_be_set() {
        let e = vec![event("Weekly", T, T + 1800.0, Some("https://zoom.us/j/1"))];
        assert!(due_with_lead(&e, T - 301.0, 300.0).is_empty());
        assert_eq!(due_with_lead(&e, T - 300.0, 300.0).len(), 1);
        assert!(due_with_lead(&e, T - 61.0, 60.0).is_empty());
    }

    #[test]
    fn a_hook_runs_from_its_before_until_the_start() {
        let mut focus = event("Fokuszeit", T, T + 3600.0, None);
        focus.attendees.clear();
        let e = vec![
            event("Weekly", T, T + 1800.0, Some("https://zoom.us/j/1")),
            focus,
        ];
        assert!(upcoming(&e, T - 601.0, 600.0).is_empty());
        let u = upcoming(&e, T - 600.0, 600.0);
        assert_eq!(u.len(), 1, "a focus block alone is no meeting");
        assert_eq!(u[0].title, "Weekly");
        assert_eq!(upcoming(&e, T - 1.0, 600.0).len(), 1);
        assert!(upcoming(&e, T, 600.0).is_empty(), "not once it started");
    }

    #[test]
    fn two_events_at_once_come_in_order() {
        let e = vec![
            event(
                "Wochenplanung",
                T,
                T + 1800.0,
                Some("https://meet.google.com/abc-defg-hij"),
            ),
            event("Design-Review", T, T + 3600.0, Some("https://zoom.us/j/1")),
        ];
        let r = due(&e, T - 30.0);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].title, "Design-Review");
        assert_eq!(r[1].service.as_deref(), Some("Meet"));
    }

    #[test]
    fn without_a_link_only_with_other_people() {
        let with_people = event("Kaffee", T, T + 1800.0, None);
        let mut alone = event("Fokuszeit", T, T + 1800.0, None);
        alone.attendees.clear();
        let mut only_room = event("Raum geblockt", T, T + 1800.0, None);
        only_room.attendees = vec![Attendee {
            name: Some("Raum".into()),
            email: None,
            is_me: false,
            status: Status::Accepted,
            kind: Kind::Room,
        }];
        let r = due(&[with_people, alone, only_room], T);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].title, "Kaffee");
        assert_eq!(r[0].service, None, "the button only records");
    }

    #[test]
    fn without_a_link_the_row_says_what_the_event_offers() {
        let mut phone = event("Rückruf", T, T + 1800.0, None);
        phone.notes = Some("Ich rufe dich an: +49 171 2345678. Bis dann".into());
        let mut room = event("Kaffee", T, T + 1800.0, None);
        room.location = Some("Café am Markt, Hauptstr. 1".into());
        room.notes = Some("Notfall: 0171 2345678".into());
        let mut phone_in_location = event("Anruf", T, T + 1800.0, None);
        phone_in_location.location = Some("Tel. (030) 123 45 67".into());
        let nothing = event("Abstimmung", T, T + 1800.0, None);
        let mut moved = event("Planung", T, T + 1800.0, None);
        moved.notes = Some("Verschoben vom 03.12.2026".into());
        let call = event("Weekly", T, T + 1800.0, Some("https://zoom.us/j/1"));
        let r = due(&[phone, room, phone_in_location, nothing, moved, call], T);
        let by = |t: &str| r.iter().find(|x| x.title == t).unwrap().place.clone();
        assert_eq!(by("Rückruf"), Some(Place::Phone("+49 171 2345678".into())));
        assert_eq!(
            by("Kaffee"),
            Some(Place::InPerson("Café am Markt, Hauptstr. 1".into())),
            "a place with a number in the notes stays a place"
        );
        assert_eq!(by("Anruf"), Some(Place::Phone("(030) 123 45 67".into())));
        assert_eq!(by("Abstimmung"), Some(Place::Nothing));
        assert_eq!(
            by("Planung"),
            Some(Place::Nothing),
            "a date in the notes is no phone number"
        );
        assert_eq!(by("Weekly"), None, "a call link needs no place");
    }

    #[test]
    fn phone_numbers_and_what_only_looks_like_one() {
        let mut wrong = Vec::new();
        for (text, want) in [
            ("tel:+4930123456", Some("+4930123456")),
            (
                "<a href=\"tel:+1-555-010-9999\">ruf an</a>",
                Some("+1-555-010-9999"),
            ),
            ("Handy 0171/2345678", Some("0171/2345678")),
            ("(555) 010-9999", Some("(555) 010-9999")),
            ("+44 20 7946 0958 ext", Some("+44 20 7946 0958")),
            ("am 2026-12-15 um 10:00", None),
            ("Meeting-ID 123 4567 8901", None),
            ("PIN 0815", None),
            ("Raum 0.12", None),
            ("Version 0.2.158", None),
            // Real numbers, as people write them.
            ("+49 151 12345678", Some("+49 151 12345678")),
            ("0151 12345678", Some("0151 12345678")),
            ("(089) 123456", Some("(089) 123456")),
            ("+1 (415) 555-0100", Some("+1 (415) 555-0100")),
            ("Tel.: 030-1234567", Some("030-1234567")),
            (
                "Verschoben vom 03.12.2026, ruf an: 0171 2345678",
                Some("0171 2345678"),
            ),
            // Dates in every common form, with times and as ranges.
            ("Verschoben vom 03.12.2026", None),
            ("Verschoben vom 3.12.26", None),
            ("am 03/12/2026", None),
            ("am 12/03/2026", None),
            ("am 2026-12-03", None),
            ("am 2026-01-05", None),
            ("03.12.2026 14:00", None),
            ("03.12.2026 08:30 - 09:15", None),
            ("03.12.2026 - 05.12.2026", None),
            ("vom 03.12. bis 05.12.2026", None),
            ("Termin (03.12.2026) verlegt", None),
            ("03-12-2026", None),
            ("Termin 01.02.2027", None),
            // Two-digit area codes (Vienna, Milan, Rome, France).
            ("Tel. 01 5812345", Some("01 5812345")),
            ("Rückruf 02 1234567", Some("02 1234567")),
            ("06 1234 5678", Some("06 1234 5678")),
            ("01 23 45 67 89", Some("01 23 45 67 89")),
            ("01.23.45.67.89", Some("01.23.45.67.89")),
            // A date after a number's start, or after the number.
            ("KW (49) 03.12.2026", None),
            ("+1 03.12.2026", None),
            ("Rückruf 0171 2345678 / 03.12.2026", Some("0171 2345678")),
            ("030 1234567 03.12.2026", Some("030 1234567")),
            ("0171 2345678 2026-12-03", Some("0171 2345678")),
            ("0171 2345678 / 03.12.", Some("0171 2345678")),
            // "tel:" only as a word of its own.
            ("Hotel: 03.12.2026 bis 05.12.2026", None),
            ("Motel: 0171 2345678", Some("0171 2345678")),
            // Times and dates without separators.
            ("Mo-Fr 0900-1700", None),
            ("Zeit 0830 - 0945", None),
            ("Stichtag 03122026", None),
            ("(555) 010-0100", Some("(555) 010-0100")),
            // Groups that look like a date inside a number's own chain.
            ("Tel 01.02.03.04.05", Some("01.02.03.04.05")),
            ("01-02-03-04-05", Some("01-02-03-04-05")),
            ("Rückruf 0711-12-34-56", Some("0711-12-34-56")),
            ("0800-1234-1200", Some("0800-1234-1200")),
            ("+49 30 12122019", Some("+49 30 12122019")),
            // A tel: link stops at a date too.
            ("tel:+49 171 2345678 / 03.12.2026", Some("+49 171 2345678")),
            ("tel:+1 03.12.2026", None),
            // Long groups, extensions, blocks that only look like a date.
            ("+49-1234567890123", Some("+49-1234567890123")),
            ("Rückruf 040 1030-1215", Some("040 1030-1215")),
            ("(089) 1200-1234", Some("(089) 1200-1234")),
            ("+49 89 1200-1234", Some("+49 89 1200-1234")),
            ("(030) 12-11-56", Some("(030) 12-11-56")),
            ("0711/12-11-56", Some("0711/12-11-56")),
            ("Rückruf 0171 2345678 09:30", Some("0171 2345678")),
            // A date that starts with another digit, then more digits.
            ("Verschoben auf 12.03.2026 15 Teilnehmer", None),
            ("12.03.2026 (3 Teilnehmer)", None),
            ("2026-12-03 0171 2345678", Some("0171 2345678")),
            ("12.03.2026 0171 2345678", Some("0171 2345678")),
            ("12/03/2026 030 1234567", Some("030 1234567")),
            // A block of four after day and month that is no year.
            ("(030) 12-11-5678", Some("(030) 12-11-5678")),
            ("+49 89 12.11.1234", Some("+49 89 12.11.1234")),
            // Two blocks that read as times, then more of the number.
            ("Rückruf 0151-1234 5678", Some("0151-1234 5678")),
            ("tel:+49 1234567890123456", None),
            // Dotted times, dates with spaces, a range then a count.
            ("Verschoben von 09.00 - 10.30 Uhr", None),
            ("08.30-09.15", None),
            ("Termin am 03. 12. 2026 verschoben", None),
            ("Zeit 0830 - 0945 3 Personen", None),
            ("Termin am 03.12. 06 1234 5678", Some("06 1234 5678")),
            // Accepted gap (KNOWN_ISSUES): "dd.mm." ends a number.
            ("089 1234 12.11.", Some("089 1234")),
            // A tel: link is a number even when it looks like a time.
            ("tel:0800-1234", Some("0800-1234")),
        ] {
            let got = phone_number(text);
            if got.as_deref() != want {
                wrong.push(format!("{text:?}: got {got:?}, want {want:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_link_counts_even_alone() {
        let mut e = event(
            "Sprechstunde",
            T,
            T + 1800.0,
            Some("https://meet.google.com/x"),
        );
        e.attendees.clear();
        assert_eq!(due(&[e], T).len(), 1);
    }

    #[test]
    fn all_day_and_declined_events_are_left_out() {
        let mut all_day = event("Urlaub", T, T + 86400.0, Some("https://zoom.us/j/1"));
        all_day.all_day = true;
        let mut declined = event("Abgesagt", T, T + 1800.0, Some("https://zoom.us/j/2"));
        declined.attendees.push(Attendee {
            name: None,
            email: None,
            is_me: true,
            status: Status::Declined,
            kind: Kind::Person,
        });
        assert!(due(&[all_day, declined], T).is_empty());
    }

    #[test]
    fn the_key_stays_the_same_for_an_event() {
        let e = vec![event("Weekly", T, T + 1800.0, Some("https://zoom.us/j/1"))];
        assert_eq!(due(&e, T - 60.0)[0].key, due(&e, T + 600.0)[0].key);
    }

    #[test]
    fn a_recording_from_the_reminder_finds_its_event() {
        use crate::calendar::{app_services, find_event};
        for s in [Service::Zoom, Service::Meet, Service::Teams] {
            let app = source_app(s);
            // `None`: any service (Meet runs in a browser).
            assert!(app_services(app).is_none_or(|l| l.contains(&s)), "{app}");
        }
        let e = vec![
            event("zoom", T, T + 1800.0, Some("https://zoom.us/j/1")),
            event(
                "teams",
                T,
                T + 1800.0,
                Some("https://teams.microsoft.com/l/x"),
            ),
        ];
        assert_eq!(
            find_event(&e, T, T + 900.0, Some(source_app(Service::Teams)))
                .unwrap()
                .title,
            "teams"
        );
    }
}

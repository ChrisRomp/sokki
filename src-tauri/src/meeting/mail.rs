//! Sends a meeting's notes to everyone who was invited, from the person's
//! own mailbox and in their name (board card `notes-to-all`): their Gmail
//! when connected (`meeting/gmail_account.rs`), else their Apple Mail
//! (Windows: classic Outlook, `meeting_mail::outlook`).
//!
//! - **Who:** only people who were there (Robin, 2026-11-26): the meeting's
//!   named speakers with an address, and after a Slack huddle (Slack
//!   connected) everyone else who was in it (`meeting/slack.rs::huddle_event`).
//!   A speaker's address is their own (Sprecher page, name field), else the
//!   matching invitee's from the calendar event (`recipients::address_for`),
//!   which is then kept on their profile. Invitees who didn't speak get
//!   nothing. Never the person: not their own name, not their addresses (the
//!   calendar's "me" mark is not used: in a colleague's shared calendar it
//!   marks the colleague). Minus the objection list.
//! - **What:** the note's summary, decisions and action items, ending with
//!   the note's Sokki line when the note has one, and how to say no ("reply
//!   stop"). The transcript goes along as a text file when
//!   `meetings.mail_transcript` is on (on by default, Robin, 2026-11-29),
//!   and the mail says so; never the person's own notes.
//! - **When:** the note's "Send to everyone" button, or by itself after
//!   each meeting when `meetings.mail_notes_auto` is on (on by default,
//!   Robin, 2026-11-25), 15 minutes after the note is done ([`AUTO_DELAY`],
//!   the record's `mail_at`), so a wrong name can be fixed before it goes
//!   out (Robin, 2026-12-03). The mail is made when it goes, so a rename in
//!   between is in it. "Jetzt senden" sends at once, "Nicht senden" holds
//!   it (`mail_held`); a quit in between sends it after the next start, if
//!   the meeting is still from the last day. By itself only for a meeting from the last day,
//!   once, and never while another meeting records: macOS's calendar and
//!   Mail prompts come up then, after a meeting, not at start. A prompt
//!   declined, no event, nobody to send to: the mail is skipped with one
//!   log line; only a send that failed shows on the meeting's card.
//! - **Again, to some:** [`send_to`] sends the same mail later to people
//!   named after it went out ("Nachsenden"), only to addresses the plan
//!   would send to anyway, and adds them to the record's `mailed.to`.
//! - **Objections:** before each send through Apple Mail, Sokki reads
//!   Mail's inbox for "stop" replies to these mails and adds the senders to
//!   the list (Gmail's `gmail.send` can't read; there the person adds them)
//!   (`mail_objections.json` in the app's data folder); nobody on it gets
//!   mail again.
//!
//! Test mode: nothing is sent unless `SOKKI_TEST_MAIL_TO=<address>` is set,
//! and then every mail goes to that address only, never to the attendees.
//! `SOKKI_TEST_MAIL_DRY=1` instead logs who would get the notes, and with
//! `SOKKI_TEST_MAIL_DRY_OUT=<dir>` writes the mail to `<dir>/<meeting>.txt`.
//! `SOKKI_TEST_MAIL_DELAY_S` shortens the 15-minute wait.
//! `SOKKI_TEST_CALENDAR` (meeting/calendar.rs) supplies the event.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use meeting_mail::calendar::CalendarEvent;
use meeting_mail::objections::{Objections, Source};
use meeting_mail::recipients::{address_for, recipients, with_speakers, Skipped};
use meeting_mail::{compose, Attachment, Mail, MailApp, MailSender, Recipient, SendError};
use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, Manager};

use super::calendar::{self, CalendarAccess};
use super::store::{Mailed, MeetingRecord, MeetingStatus, MeetingStore};
use crate::fix::{self, Fix, SystemPane};
use crate::notices::{Notice, NoticeCode, NoticeSource};

const OBJECTIONS_FILE: &str = "mail_objections.json";

/// The automatic send only goes out for a meeting this recent, so turning
/// the switch on, or a summary added late, never mails about old meetings.
const AUTO_WITHIN: Duration = Duration::from_secs(24 * 3600);

/// How long the automatic mail waits after the note is done (Robin,
/// 2026-12-03: "generell 15 min warten bis die summary verschickt wird,
/// dann kann das vorher auffallen"). Test mode: `SOKKI_TEST_MAIL_DELAY_S`.
const AUTO_DELAY: Duration = Duration::from_secs(15 * 60);

fn auto_delay() -> Duration {
    std::env::var("SOKKI_TEST_MAIL_DELAY_S")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|_| crate::test_mic::active())
        .map(Duration::from_secs)
        .unwrap_or(AUTO_DELAY)
}

/// How often waiting mails are checked.
const DUE_EVERY: Duration = Duration::from_secs(10);

/// How far back Mail's inbox is read for "stop" replies.
const STOP_REPLIES_SINCE: Duration = Duration::from_secs(90 * 24 * 3600);

/// How far around the recording calendar events are looked up.
const EVENT_MARGIN_S: f64 = 3.0 * 3600.0;

/// Meetings being sent right now, so a double click or the button during
/// the automatic send never mails twice.
static SENDING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Why the notes can't go out (yet).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MailProblem {
    /// The note has no summary yet.
    NoSummary,
    /// Sokki has not asked for the calendar yet; sending asks.
    CalendarNotAsked,
    /// The calendar was declined (System Settings › Privacy & Security ›
    /// Calendars).
    CalendarDenied,
    /// No calendar event at the time of the recording.
    NoEvent,
    /// The event has nobody to send to (only the person, or all objected).
    NoRecipients,
    /// Nobody who spoke has a name and an address yet.
    NoPeople,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct MailRecipient {
    pub name: Option<String>,
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct MailSkipped {
    /// The address, or the name when there is none.
    pub who: String,
    /// "me", "declined", "objected", "not_a_person" or "no_address".
    pub why: String,
}

/// What "Send to everyone" would do for one meeting. Reading it never
/// opens Mail or asks for anything.
#[derive(Debug, Clone, Serialize, Type)]
pub struct MailPreview {
    /// The calendar event's title.
    pub event: Option<String>,
    pub to: Vec<MailRecipient>,
    pub skipped: Vec<MailSkipped>,
    pub subject: Option<String>,
    pub body: Option<String>,
    pub problem: Option<MailProblem>,
    /// Sent already.
    pub mailed: Option<Mailed>,
    /// Being sent right now.
    pub sending: bool,
    /// In-person meeting (automatic mail skipped by default; manual send works).
    pub in_person: bool,
}

struct Plan {
    event: Option<CalendarEvent>,
    speakers: Vec<(String, String)>,
    composed: Option<compose::Composed>,
    /// The transcript file, when `meetings.mail_transcript` is on.
    attachment: Option<Attachment>,
    /// The same mail as HTML (sent through Gmail; Apple Mail sends text).
    html: Option<String>,
    problem: Option<MailProblem>,
}

fn data_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok()
}

pub fn objections(app: &AppHandle) -> Objections {
    match data_dir(app) {
        Some(d) => Objections::load(&d.join(OBJECTIONS_FILE)),
        None => Objections::default(),
    }
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

fn test_mail_to() -> Option<String> {
    std::env::var("SOKKI_TEST_MAIL_TO")
        .ok()
        .and_then(|a| meeting_mail::normalize_email(&a))
}

/// Start and end of a recording, unix seconds.
fn span(r: &MeetingRecord) -> Option<(f64, f64)> {
    let start = chrono::DateTime::parse_from_rfc3339(&r.started_at).ok()?;
    let start = start.timestamp_millis() as f64 / 1000.0;
    Some((start, start + r.duration_s.max(0.0)))
}

/// The recording's day, "YYYY-MM-DD", for the transcript's file name.
fn meeting_date(r: &MeetingRecord) -> String {
    chrono::DateTime::parse_from_rfc3339(&r.started_at)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d")
                .to_string()
        })
        .unwrap_or_else(|_| r.started_at.chars().take(10).collect())
}

/// When the meeting was, in local time, for the HTML mail's header.
fn when(r: &MeetingRecord) -> Option<meeting_mail::html::When> {
    use chrono::{Datelike, Timelike};
    let t = chrono::DateTime::parse_from_rfc3339(&r.started_at)
        .ok()?
        .with_timezone(&chrono::Local);
    Some(meeting_mail::html::When {
        weekday: t.weekday().num_days_from_monday(),
        day: t.day(),
        month: t.month(),
        hour: t.hour(),
        minute: t.minute(),
        minutes: (r.duration_s.max(0.0) / 60.0).round().max(1.0) as u32,
    })
}

/// The meeting's calendar event, by time and meeting link. Needs access.
pub(crate) fn find_event(r: &MeetingRecord) -> Option<CalendarEvent> {
    let (start, end) = span(r)?;
    let events = calendar::events(start - EVENT_MARGIN_S, end + EVENT_MARGIN_S);
    meeting_mail::calendar::find_event(&events, start, end, r.source_app.as_deref()).cloned()
}

/// `resolve`: may ask Slack who was in a huddle (blocking; not for the
/// preview, which reads only what is stored).
fn plan(app: &AppHandle, r: &MeetingRecord, resolve: bool) -> Plan {
    let title = r.title.as_deref().unwrap_or("Meeting");
    let md = r
        .note_path
        .as_deref()
        .and_then(|p| std::fs::read_to_string(p).ok());
    let mut composed = md
        .as_deref()
        .and_then(|md| compose::summary_mail(md, title));
    let mut attachment = None;
    let mut html = None;
    if let (Some(md), Some(c)) = (md.as_deref(), composed.take()) {
        attachment = crate::settings::get_settings(app)
            .meetings
            .mail_transcript
            .then(|| compose::transcript_file(md, title, &meeting_date(r), c.language))
            .flatten();
        html = meeting_mail::html::notes_html(
            md,
            title,
            c.language,
            when(r).as_ref(),
            attachment.as_ref().map(|a| a.content.as_str()),
        );
        composed = Some(if attachment.is_some() {
            compose::with_transcript_line(c)
        } else {
            c
        });
    }
    let mut plan = Plan {
        event: None,
        speakers: Vec::new(),
        composed,
        attachment,
        html,
        problem: None,
    };
    if plan.composed.is_none() || r.status != MeetingStatus::Done {
        plan.problem = Some(MailProblem::NoSummary);
        return plan;
    }
    // The sample meeting has invented people and no event: never look one
    // up, so its notes can't reach anyone.
    if r.sample {
        plan.problem = Some(MailProblem::NoEvent);
        return plan;
    }
    // Only people who were there (Robin, 2026-11-26): the meeting's named
    // speakers, and after a Slack huddle everyone in it. The invite is only
    // where a speaker's address is looked up, never a list of recipients.
    let huddle = super::slack::huddle_event(app, r, resolve);
    let start = chrono::DateTime::parse_from_rfc3339(&r.started_at)
        .map(|t| t.timestamp() as f64)
        .unwrap_or(0.0);
    let speakers = speaker_addresses(app, r, resolve);
    plan.event = with_speakers(
        huddle,
        &speakers,
        r.title.as_deref().unwrap_or("Meeting"),
        start,
        start + r.duration_s.max(0.0),
    );
    plan.speakers = speakers;
    if plan.event.is_none() {
        plan.problem = Some(match calendar::access() {
            CalendarAccess::NotDetermined => MailProblem::CalendarNotAsked,
            _ => MailProblem::NoPeople,
        });
    }
    plan
}

/// The meeting's named speakers with an address: (name, address). Not the
/// person using Sokki, not "Speaker 2". The address is the speaker's own
/// (Sprecher page or name field), else the matching invitee's, which is then
/// kept on the speaker's profile when `keep` (a send, not a preview).
fn speaker_addresses(app: &AppHandle, r: &MeetingRecord, keep: bool) -> Vec<(String, String)> {
    let user =
        super::voices::person_name(app, &crate::settings::get_settings(app).meetings.user_name);
    let people = super::voices::people(app);
    let store = app.state::<Arc<MeetingStore>>().inner().clone();
    let invited: Vec<(Option<String>, Option<String>)> = super::voices::invitees(&store, r)
        .unwrap_or_default()
        .into_iter()
        .map(|i| (i.name, i.email))
        .collect();
    let mut out = Vec::new();
    // Those added by hand too: there, but silent (`present.rs`).
    for name in &r.people() {
        if name.trim().is_empty() || sokki_engine::speakers::is_placeholder(name) {
            continue;
        }
        // Any of the user's names ("Mara" for "Mara Lind") is the user.
        let name = &super::voices::person_name(app, name);
        if *name == user {
            continue;
        }
        let own = people
            .iter()
            .find(|p| p.name == *name)
            .and_then(|p| p.emails.first().cloned());
        let email = match own {
            Some(e) => Some(e),
            None => {
                let found = address_for(name, &invited);
                if let (Some(e), true) = (&found, keep) {
                    match super::voices::set_emails(app, name, vec![e.clone()]) {
                        Ok(()) => {
                            log::info!("Meeting {}: a speaker's address came from the invite", r.id)
                        }
                        Err(e) => log::warn!("Keeping a speaker's address failed: {e:#}"),
                    }
                }
                found
            }
        };
        if let Some(e) = email {
            out.push((name.clone(), e));
        }
    }
    out
}

fn skipped_name(s: Skipped) -> &'static str {
    match s {
        Skipped::Me => "me",
        Skipped::Declined => "declined",
        Skipped::Objected => "objected",
        Skipped::NotAPerson => "not_a_person",
        Skipped::NoAddress => "no_address",
    }
}

fn is_sending(id: &str) -> bool {
    SENDING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|s| s.contains(id))
}

/// Whether automatic mail sending should be skipped because the meeting is
/// an in-person meeting and `meetings.mail_notes_in_person` is off.
pub(crate) fn should_skip_auto_in_person(
    auto: bool,
    mail_notes_in_person: bool,
    has_huddle: bool,
    online: Option<bool>,
    source_app: Option<&str>,
    cal_event: Option<&CalendarEvent>,
) -> bool {
    auto && !mail_notes_in_person
        && !has_huddle
        && meeting_mail::calendar::is_in_person(online, source_app, cal_event)
}

/// Combines the file-backed `objections` list with any speaker profiles marked
/// `no_mail` (including addresses discovered from the calendar invite for
/// opted-out speakers). Returns an in-memory `Objections` for recipient filtering.
pub(crate) fn effective_objections(
    base: &Objections,
    profiles: &[diarize::VoiceProfile],
    speakers: &[(String, String)],
) -> Objections {
    let mut combined = Objections::in_memory(base.list().to_vec());
    for p in profiles.iter().filter(|p| p.no_mail) {
        for email in &p.emails {
            let _ = combined.add(email, "", Source::ByHand);
        }
    }
    for (name, email) in speakers {
        if profiles.iter().any(|p| p.no_mail && p.is_called(name)) {
            let _ = combined.add(email, "", Source::ByHand);
        }
    }
    combined
}

/// What "Send to everyone" would do. Never opens Mail.
pub fn preview(app: &AppHandle, id: &str) -> Result<MailPreview, String> {
    let store = app.state::<Arc<MeetingStore>>();
    let r = store.get(id).ok_or("Meeting not found")?;
    let p = plan(app, &r, false);
    let cal_event = super::voices::calendar_event(&store, &r);
    let has_huddle = super::slack::huddle_event(app, &r, false).is_some();
    let in_person = !has_huddle
        && meeting_mail::calendar::is_in_person(
            r.online,
            r.source_app.as_deref(),
            cal_event.as_ref(),
        );
    let mut preview = MailPreview {
        event: p.event.as_ref().map(|e| e.title.clone()),
        to: Vec::new(),
        skipped: Vec::new(),
        subject: p.composed.as_ref().map(|c| c.subject.clone()),
        body: p.composed.as_ref().map(|c| c.body.clone()),
        problem: p.problem,
        mailed: r.mailed.clone(),
        sending: is_sending(id),
        in_person,
    };
    if let Some(event) = &p.event {
        let profiles = super::process::voice_profiles(app)
            .map(|vp| vp.profiles().to_vec())
            .unwrap_or_default();
        let eff = effective_objections(&objections(app), &profiles, &p.speakers);
        let list = recipients(event, &[], &eff);
        preview.to = list
            .to
            .into_iter()
            .map(|r| MailRecipient {
                name: r.name,
                email: r.email,
            })
            .collect();
        preview.skipped = list
            .skipped
            .into_iter()
            .map(|(who, why)| MailSkipped {
                who,
                why: skipped_name(why).into(),
            })
            .collect();
        if preview.to.is_empty() {
            preview.problem = Some(MailProblem::NoRecipients);
        }
    }
    Ok(preview)
}

/// Marks `id` as being sent; false when it already is.
struct SendingGuard(String);

impl SendingGuard {
    fn take(id: &str) -> Option<Self> {
        let mut s = SENDING.lock().unwrap_or_else(|e| e.into_inner());
        let set = s.get_or_insert_with(HashSet::new);
        set.insert(id.to_string()).then(|| Self(id.to_string()))
    }
}

impl Drop for SendingGuard {
    fn drop(&mut self) {
        if let Some(set) = SENDING.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            set.remove(&self.0);
        }
    }
}

/// One line for the person, in the app's language.
fn say(app: &AppHandle, de: &str, en: &str) -> String {
    let lang = crate::settings::get_settings(app).app_language;
    if lang.to_lowercase().starts_with("de") {
        de
    } else {
        en
    }
    .to_string()
}

/// The computer's own mail app, as the person knows it.
#[cfg(windows)]
const MAIL_APP: &str = "Outlook";
#[cfg(not(windows))]
const MAIL_APP: &str = "Apple Mail";

#[cfg(windows)]
fn send_error_text(app: &AppHandle, e: &SendError) -> String {
    match e {
        SendError::NoAccount => say(
            app,
            "In Outlook ist kein Konto eingerichtet.",
            "Outlook has no account set up.",
        ),
        SendError::NotAllowed => say(
            app,
            "Outlook hat Sokki das Senden nicht erlaubt. Vielleicht sperrt deine IT das für andere Apps.",
            "Outlook didn't let Sokki send. Your IT may block other apps from sending through it.",
        ),
        SendError::Timeout => say(app, "Outlook hat nicht geantwortet.", "Outlook did not answer."),
        SendError::Failed(m) => format!("{} {m}", say(app, "Outlook konnte nicht senden:", "Outlook could not send:")),
        SendError::Unsupported => say(
            app,
            "Sokki sendet über das klassische Outlook oder Gmail. Auf diesem PC ist keins davon eingerichtet.",
            "Sokki sends through classic Outlook or Gmail. Neither is set up on this PC.",
        ),
        SendError::SignIn => say(
            app,
            "Gmail ist nicht mehr verbunden.",
            "Gmail is no longer connected.",
        ),
    }
}

#[cfg(not(windows))]
fn send_error_text(app: &AppHandle, e: &SendError) -> String {
    match e {
        SendError::NoAccount => say(
            app,
            "In Mail ist kein Konto eingerichtet.",
            "Mail has no account set up.",
        ),
        SendError::NotAllowed => say(
            app,
            "Sokki darf Mail nicht steuern.",
            "Sokki may not control Mail.",
        ),
        SendError::Timeout => say(app, "Mail hat nicht geantwortet.", "Mail did not answer."),
        SendError::Failed(m) => format!(
            "{} {m}",
            say(app, "Mail konnte nicht senden:", "Mail could not send:")
        ),
        SendError::Unsupported => say(
            app,
            "Senden geht hier nicht.",
            "Sending is not available here.",
        ),
        SendError::SignIn => say(
            app,
            "Gmail ist nicht mehr verbunden.",
            "Gmail is no longer connected.",
        ),
    }
}

fn problem_text(app: &AppHandle, p: MailProblem) -> String {
    match p {
        MailProblem::NoSummary => say(
            app,
            "Die Notiz hat noch keine Zusammenfassung.",
            "The note has no summary yet.",
        ),
        MailProblem::CalendarNotAsked | MailProblem::CalendarDenied if cfg!(windows) => say(
            app,
            "Sokki liest noch keinen Kalender. Verbinde Outlook oder Google.",
            "Sokki doesn't read a calendar yet. Connect Outlook or Google.",
        ),
        MailProblem::CalendarNotAsked | MailProblem::CalendarDenied => say(
            app,
            "Sokki darf den Kalender nicht lesen.",
            "Sokki may not read the calendar.",
        ),
        MailProblem::NoEvent => say(
            app,
            "Kein Kalendertermin zu diesem Meeting.",
            "No calendar event for this meeting.",
        ),
        MailProblem::NoPeople => say(
            app,
            "Noch hat niemand, der gesprochen hat, Namen und Adresse. Benenne die Sprecher.",
            "Nobody who spoke has a name and an address yet. Name the speakers.",
        ),
        MailProblem::NoRecipients => say(
            app,
            "Niemand zum Anschreiben im Termin.",
            "Nobody in the event to send to.",
        ),
    }
}

/// Sends the notes of meeting `id` to its attendees. Blocks (Mail, the
/// calendar prompt): call it off the main thread. `auto`: the automatic
/// setting, which never asks for anything and never sends twice.
pub fn send(app: &AppHandle, id: &str, auto: bool) -> Result<Mailed, String> {
    // "Jetzt senden" (or the button): nothing waits any more.
    if !auto {
        let store = app.state::<Arc<MeetingStore>>().inner().clone();
        if store.get(id).is_some_and(|r| r.mail_at.is_some()) {
            let _ = store.update(id, |r| r.mail_at = None);
            super::emit_changed(app, id);
        }
    }
    send_inner(app, id, auto, None).map_err(|f| match f.fix {
        // A sign-in ran out: the line with its button on the note, the
        // notice with the same button in the window.
        Some(_) => {
            failed_with_fix(app, id, &f);
            SHOWN_AS_NOTICE.to_string()
        }
        _ => f.text,
    })
}

/// "Nicht senden": the automatic mail of meeting `id` doesn't go out. The
/// button "An alle senden" still sends it.
pub fn hold(app: &AppHandle, id: &str) -> Result<(), String> {
    let store = app.state::<Arc<MeetingStore>>().inner().clone();
    store
        .update(id, |r| {
            r.mail_at = None;
            r.mail_held = true;
        })
        .map_err(|e| e.to_string())?;
    log::info!("Meeting {id}: the automatic mail is held");
    super::emit_changed(app, id);
    Ok(())
}

/// Sends the notes of meeting `id` again, only to `emails` ("Nachsenden":
/// people named after the notes went out). The button's path: the same
/// checks, test-mode rules and objection list as [`send`], never to the
/// person. Every address must be one [`send`] would mail now (compared
/// without case); any other refuses the whole send, so Sokki never mails an
/// address the plan doesn't hold. Afterwards the record's `mailed.to` holds
/// the earlier and the new addresses, `mailed.at` stays the first send's.
/// Blocks: call it off the main thread.
pub fn send_to(app: &AppHandle, id: &str, emails: &[String]) -> Result<Mailed, String> {
    send_inner(app, id, false, Some(emails)).map_err(|f| f.text)
}

/// Sends one mail the person approved on the Workflows page (a draft the
/// "Aufgaben abarbeiten lassen" agent prepared), from their Gmail when
/// connected, else Apple Mail (Windows: Outlook), as the notes mail does. Test mode: only to
/// `SOKKI_TEST_MAIL_TO`, or nowhere with `SOKKI_TEST_MAIL_DRY`. Returns
/// how it went out ("Gmail", "Apple Mail", "Outlook"). Blocks: call it off the main
/// thread.
pub fn send_prepared(
    app: &AppHandle,
    to: &[String],
    subject: &str,
    body: &str,
) -> Result<String, String> {
    let mut recipients: Vec<Recipient> = Vec::new();
    for t in to {
        let Some(email) = meeting_mail::normalize_email(t) else {
            return Err(say(
                app,
                "Das ist keine Mailadresse.",
                "That is not an e-mail address.",
            ));
        };
        recipients.push(Recipient { name: None, email });
    }
    if recipients.is_empty() {
        return Err(say(app, "Niemand als Empfänger.", "No recipient."));
    }
    let test = crate::test_mic::active() || std::env::var_os("SOKKI_TEST_CALENDAR").is_some();
    if test {
        if std::env::var_os("SOKKI_TEST_MAIL_DRY").is_some() {
            log::info!(
                "Test mode: prepared mail to {} address(es), dry",
                recipients.len()
            );
            return Ok("test".into());
        }
        let Some(addr) = test_mail_to() else {
            return Err("Test mode: set SOKKI_TEST_MAIL_TO to send".into());
        };
        recipients = vec![Recipient {
            name: None,
            email: addr,
        }];
    }
    let mail = Mail {
        from: None,
        to: recipients,
        subject: subject.to_string(),
        body: body.to_string(),
        html: None,
        attachments: Vec::new(),
    };
    let gmail = super::gmail_account::sender(app);
    let via = if gmail.is_some() { "Gmail" } else { MAIL_APP };
    match &gmail {
        Some(g) => g.send(&mail),
        None => MailApp.send(&mail),
    }
    .map_err(|e| send_error_text(app, &e))?;
    log::info!(
        "Workflows: prepared mail sent through {via} to {} address(es)",
        mail.to.len()
    );
    Ok(via.into())
}

/// Why a send didn't happen. `skip`: nothing to send or not allowed (a
/// declined prompt, no event); quiet for the automatic send. `fix`: the
/// one button that ends it (docs/design/fix-in-place.md).
struct Fail {
    skip: bool,
    text: String,
    fix: Option<Fix>,
}

impl Fail {
    fn skip(text: impl Into<String>) -> Self {
        Self {
            skip: true,
            text: text.into(),
            fix: None,
        }
    }
    fn error(text: impl Into<String>) -> Self {
        Self {
            skip: false,
            text: text.into(),
            fix: None,
        }
    }
    fn send(app: &AppHandle, e: &SendError) -> Self {
        let skip = matches!(
            e,
            SendError::NotAllowed | SendError::NoAccount | SendError::Unsupported
        );
        Self {
            skip,
            text: send_error_text(app, e),
            fix: send_error_fix(app, e),
        }
    }
    fn problem(app: &AppHandle, p: MailProblem) -> Self {
        Self {
            fix: problem_fix(app, p),
            ..Self::skip(problem_text(app, p))
        }
    }
}

/// The button for a failed send: Google's sign-in when Gmail's ran out,
/// the Automation pane when macOS keeps Sokki from Mail.
fn send_error_fix(app: &AppHandle, e: &SendError) -> Option<Fix> {
    match e {
        SendError::SignIn => fix::doable(app, Fix::ReconnectGmail),
        SendError::NotAllowed if cfg!(target_os = "macos") => fix::doable(
            app,
            Fix::SystemSettings {
                pane: SystemPane::Automation,
            },
        ),
        _ => None,
    }
}

/// The button for a problem: the Calendars pane when the calendar was
/// declined (macOS); on Windows, which has no calendar of its own to allow,
/// Sokki's settings, where Outlook or Google is connected.
fn problem_fix(app: &AppHandle, p: MailProblem) -> Option<Fix> {
    match p {
        MailProblem::CalendarNotAsked | MailProblem::CalendarDenied if cfg!(windows) => {
            fix::doable(
                app,
                Fix::OpenSection {
                    section: fix::AppSection::Settings,
                },
            )
        }
        MailProblem::CalendarNotAsked | MailProblem::CalendarDenied
            if cfg!(target_os = "macos") =>
        {
            fix::doable(
                app,
                Fix::SystemSettings {
                    pane: SystemPane::Calendars,
                },
            )
        }
        _ => None,
    }
}

/// What a command returns when the failure is already on screen as a
/// notice with its button: the window shows no second toast for it.
pub const SHOWN_AS_NOTICE: &str = "shown_as_notice";

/// `only`: send to these addresses alone ([`send_to`]).
fn send_inner(
    app: &AppHandle,
    id: &str,
    auto: bool,
    only: Option<&[String]>,
) -> Result<Mailed, Fail> {
    let started = Instant::now();
    let only: Option<Vec<String>> = match only {
        None => None,
        Some(list) => {
            let mut wanted: Vec<String> = Vec::new();
            for e in list {
                let Some(e) = meeting_mail::normalize_email(e) else {
                    return Err(Fail::error(say(
                        app,
                        "Das ist keine Mailadresse.",
                        "That is not an e-mail address.",
                    )));
                };
                if !wanted.contains(&e) {
                    wanted.push(e);
                }
            }
            if wanted.is_empty() {
                return Err(Fail::skip(say(
                    app,
                    "Niemand ausgewählt.",
                    "Nobody selected.",
                )));
            }
            Some(wanted)
        }
    };
    let test = crate::test_mic::active() || std::env::var_os("SOKKI_TEST_CALENDAR").is_some();
    let test_to = test_mail_to();
    let dry = test && std::env::var_os("SOKKI_TEST_MAIL_DRY").is_some();
    if test && test_to.is_none() && !dry {
        return Err(Fail::skip("Test mode: set SOKKI_TEST_MAIL_TO to send"));
    }
    let _guard = SendingGuard::take(id)
        .ok_or_else(|| Fail::skip(say(app, "Wird schon gesendet.", "Already sending.")))?;
    let store = app.state::<Arc<MeetingStore>>().inner().clone();
    let r = store
        .get(id)
        .ok_or_else(|| Fail::skip("Meeting not found"))?;
    if let Some(m) = &r.mailed {
        if auto {
            return Ok(m.clone());
        }
    }
    let has_huddle = super::slack::huddle_event(app, &r, false).is_some();
    if auto {
        let mail_notes_in_person = crate::settings::get_settings(app)
            .meetings
            .mail_notes_in_person;
        let cal_event = super::voices::calendar_event(&store, &r);
        if should_skip_auto_in_person(
            auto,
            mail_notes_in_person,
            has_huddle,
            r.online,
            r.source_app.as_deref(),
            cal_event.as_ref(),
        ) {
            return Err(Fail::skip(say(
                app,
                "Präsenz-Meeting (automatischer Versand übersprungen).",
                "In-person meeting (automatic sending skipped).",
            )));
        }
    }
    if calendar::access() == CalendarAccess::NotDetermined && !has_huddle {
        // The button, or the first automatic send after a meeting (never
        // during one, see `after_note`): the moment to ask.
        calendar::request();
    }
    let p = plan(app, &r, true);
    if let Some(problem) = p.problem {
        return Err(Fail::problem(app, problem));
    }
    let (Some(event), Some(composed)) = (p.event, p.composed) else {
        return Err(Fail::skip(problem_text(app, MailProblem::NoEvent)));
    };
    let attachments: Vec<Attachment> = p.attachment.into_iter().collect();
    let html = p.html;
    let profiles = super::process::voice_profiles(app)
        .map(|vp| vp.profiles().to_vec())
        .unwrap_or_default();

    // Test mode, dry: who would get the notes (made-up addresses), no mail
    // app touched.
    if dry {
        let eff = effective_objections(&objections(app), &profiles, &p.speakers);
        let mut list = recipients(&event, &[], &eff);
        if let Some(only) = &only {
            list.to = only_these(list.to, only).map_err(|n| not_planned(app, n))?;
        }
        log::info!(
            "Test mode: notes would go to {:?}; left out {:?}",
            list.to.iter().map(|r| r.email.as_str()).collect::<Vec<_>>(),
            list.skipped
        );
        // `SOKKI_TEST_MAIL_DRY_OUT=<dir>`: the mail as it would go, for a
        // test to read (made-up meetings only).
        if let Some(dir) = std::env::var_os("SOKKI_TEST_MAIL_DRY_OUT") {
            let to: Vec<&str> = list.to.iter().map(|r| r.email.as_str()).collect();
            let _ = std::fs::write(
                std::path::Path::new(&dir).join(format!("{id}.txt")),
                format!(
                    "To: {}\nSubject: {}\n\n{}",
                    to.join(", "),
                    composed.subject,
                    composed.body
                ),
            );
        }
        return Err(Fail::skip("Test mode: dry run, nothing sent"));
    }
    let mut objections = objections(app);
    // Gmail when it is connected, else the computer's mail app (Apple
    // Mail, Outlook).
    let gmail = super::gmail_account::sender(app);
    let (own, from, via): (Vec<String>, Option<String>, &str) = match &gmail {
        Some(g) => (g.own_addresses().unwrap_or_default(), None, "Gmail"),
        None => {
            let accounts = MailApp.accounts().map_err(|e| Fail::send(app, &e))?;
            if accounts.is_empty() {
                return Err(Fail::send(app, &SendError::NoAccount));
            }
            // The mail app can read "stop" replies; Gmail (gmail.send) can't.
            match MailApp.stop_replies(STOP_REPLIES_SINCE) {
                Ok(senders) => {
                    for s in senders {
                        if let Ok(true) = objections.add(&s, &today(), Source::Reply) {
                            log::info!(
                                "Mail: a stop reply put one more address on the objection list"
                            );
                        }
                    }
                }
                Err(e) => log::warn!("Mail: reading stop replies failed: {e}"),
            }
            // Send from the account the calendar event belongs to, when the
            // mail app has it.
            let from = event
                .account
                .as_deref()
                .and_then(meeting_mail::normalize_email)
                .and_then(|e| accounts.iter().find(|a| a.email == e))
                .map(|a| {
                    if a.full_name.is_empty() {
                        a.email.clone()
                    } else {
                        format!("{} <{}>", a.full_name, a.email)
                    }
                });
            (
                accounts.into_iter().map(|a| a.email).collect(),
                from,
                MAIL_APP,
            )
        }
    };
    let eff = effective_objections(&objections, &profiles, &p.speakers);
    let mut list = recipients(&event, &own, &eff);
    if list.to.is_empty() {
        return Err(Fail::skip(problem_text(app, MailProblem::NoRecipients)));
    }
    if let Some(only) = &only {
        list.to = only_these(list.to, only).map_err(|n| not_planned(app, n))?;
    }
    let to: Vec<Recipient> = match &test_to {
        Some(addr) => vec![Recipient {
            name: None,
            email: addr.clone(),
        }],
        None => list.to.clone(),
    };
    let mail = Mail {
        from,
        to,
        subject: composed.subject,
        body: composed.body,
        html,
        attachments,
    };
    match &gmail {
        Some(g) => g.send(&mail),
        None => MailApp.send(&mail),
    }
    .map_err(|e| Fail::send(app, &e))?;

    let sent_to: Vec<String> = mail.to.iter().map(|r| r.email.clone()).collect();
    let mailed = match (&only, &r.mailed) {
        // Sent again to some: the first send's time, everyone so far.
        (Some(_), Some(before)) => {
            let mut to = before.to.clone();
            for e in &sent_to {
                if !to.iter().any(|t| t.eq_ignore_ascii_case(e)) {
                    to.push(e.clone());
                }
            }
            Mailed {
                at: before.at.clone(),
                to,
                auto: before.auto,
            }
        }
        _ => Mailed {
            at: chrono::Local::now().to_rfc3339(),
            to: sent_to.clone(),
            auto,
        },
    };
    let _ = store.update(id, |r| r.mailed = Some(mailed.clone()));
    super::emit_changed(app, id);
    crate::notices::clear(app, NoticeSource::Mail);
    // Counts and reasons only: attendees' addresses stay out of the log.
    log::info!(
        "Meeting {id}: notes mailed{} through {via} to {} address(es){}{} in {:.1} s ({} in the event, left out: {})",
        if only.is_some() { " again" } else { "" },
        sent_to.len(),
        if test_to.is_some() { ", the test address" } else { "" },
        if mail.attachments.is_empty() { "" } else { ", transcript attached" },
        started.elapsed().as_secs_f32(),
        list.to.len(),
        list.skipped
            .iter()
            .map(|(_, why)| skipped_name(*why))
            .collect::<Vec<_>>()
            .join(", ")
    );
    Ok(mailed)
}

/// The planned recipients that are in `only` (compared without case).
/// `Err(n)`: `n` addresses of `only` aren't planned recipients.
fn only_these(planned: Vec<Recipient>, only: &[String]) -> Result<Vec<Recipient>, usize> {
    let missing = only
        .iter()
        .filter(|o| !planned.iter().any(|p| p.email.eq_ignore_ascii_case(o)))
        .count();
    if missing > 0 {
        return Err(missing);
    }
    Ok(planned
        .into_iter()
        .filter(|p| only.iter().any(|o| p.email.eq_ignore_ascii_case(o)))
        .collect())
}

fn not_planned(app: &AppHandle, n: usize) -> Fail {
    // Count only: the addresses stay out of logs and errors.
    log::warn!("Notes not sent again: {n} address(es) are not among the meeting's recipients");
    Fail::error(say(
        app,
        "Nur an Leute aus diesem Meeting, die Sokki anschreiben darf.",
        "Only to people from this meeting whom Sokki may write to.",
    ))
}

/// After a meeting's note is done (or its summary added): plans the
/// automatic mail [`AUTO_DELAY`] from now when the setting is on, once, for
/// a recent meeting. [`start`] sends it when it's due.
pub fn after_note(app: &AppHandle, id: &str) {
    let settings = crate::settings::get_settings(app);
    if !settings.meetings.mail_notes_auto {
        return;
    }
    let store = app.state::<Arc<MeetingStore>>().inner().clone();
    let Some(r) = store.get(id) else { return };
    if r.sample
        || r.mailed.is_some()
        || r.mail_held
        || r.mail_at.is_some()
        || r.summary_missing.is_some()
        || r.status != MeetingStatus::Done
        || !recent(&r)
    {
        return;
    }
    let at = chrono::Local::now()
        + chrono::Duration::from_std(auto_delay()).unwrap_or(chrono::Duration::minutes(15));
    let _ = store.update(id, |r| r.mail_at = Some(at.to_rfc3339()));
    log::info!(
        "Meeting {id}: the notes go out by mail at {}",
        at.format("%H:%M:%S")
    );
    super::emit_changed(app, id);
    start(app);
}

/// The meeting ended within [`AUTO_WITHIN`].
fn recent(r: &MeetingRecord) -> bool {
    span(r).is_some_and(|(_, end)| {
        let now = chrono::Utc::now().timestamp() as f64;
        now - end < AUTO_WITHIN.as_secs_f64()
    })
}

static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sends the planned mails when they're due, in the background, from app
/// start on (a mail planned before a quit goes after the next start).
pub fn start(app: &AppHandle) {
    if STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("mail-due".into())
        .spawn(move || loop {
            send_due(&app);
            std::thread::sleep(DUE_EVERY);
        });
}

/// Sends every planned mail that is due, one after the other. Waits while
/// a meeting records (macOS's prompts would come up mid-meeting) and while
/// a renamed speaker's summary is being brought along.
fn send_due(app: &AppHandle) {
    let store = app.state::<Arc<MeetingStore>>().inner().clone();
    let now = chrono::Utc::now();
    let due: Vec<MeetingRecord> = store
        .list()
        .into_iter()
        .filter(|r| {
            r.mail_at
                .as_deref()
                .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
                .is_some_and(|t| t <= now)
        })
        .collect();
    if due.is_empty() {
        return;
    }
    let manager = app.state::<Arc<super::MeetingManager>>().inner().clone();
    if manager.is_recording() {
        return;
    }
    for r in due {
        let id = r.id.clone();
        if r.summary_updating || r.summary_redo == Some(super::store::SummaryRedo::Running) {
            continue;
        }
        let _ = store.update(&id, |r| r.mail_at = None);
        super::emit_changed(app, &id);
        if r.mailed.is_some() || r.mail_held {
            continue;
        }
        if !recent(&r) {
            log::info!("Meeting {id}: notes not mailed: the meeting is older than a day now");
            continue;
        }
        if !crate::settings::get_settings(app).meetings.mail_notes_auto {
            log::info!("Meeting {id}: notes not mailed: automatic sending was turned off");
            continue;
        }
        send_auto(app, &id);
    }
}

/// The automatic send of meeting `id`: a banner when it went, a line on
/// the card when it failed.
fn send_auto(app: &AppHandle, id: &str) {
    match send_inner(app, id, true, None) {
        Ok(m) => {
            let names = m.to.join(", ");
            super::detect::notify(
                &say(app, "Notizen gesendet", "Notes sent"),
                &format!("{} {names}", say(app, "An", "To")),
            );
        }
        // Nothing to send or not allowed: one line, nothing on screen.
        Err(f) if f.skip => {
            log::info!("Meeting {id}: notes not mailed: {}", f.text);
        }
        Err(f) => {
            log::warn!("Meeting {id}: notes not mailed: {}", f.text);
            failed_with_fix(app, id, &f);
        }
    }
}

/// The line "Notes not sent: …" on the note, with its button when there is
/// one; and, for a button, the notice and the row top right, so the person
/// learns of it at once, also with the window closed (Robin, 2026-12-14:
/// "Sokki should tell the user proactively when a summary cannot be sent
/// … open a popup and pull the user's attentions to this").
fn failed_with_fix(app: &AppHandle, id: &str, f: &Fail) {
    let line = format!(
        "{} {}",
        say(app, "Notizen nicht gesendet:", "Notes not sent:"),
        f.text
    );
    let store = app.state::<Arc<MeetingStore>>().inner().clone();
    let _ = store.update(id, |r| {
        if !r.warnings.contains(&line) {
            r.warnings.push(line.clone());
        }
        match &f.fix {
            Some(fix) => {
                r.warning_fixes.insert(line.clone(), fix.clone());
            }
            None => {
                r.warning_fixes.remove(&line);
            }
        }
    });
    super::emit_changed(app, id);
    let Some(fix) = f.fix.clone() else { return };
    let title = store.get(id).and_then(|r| r.title);
    crate::notices::raise_without_overlay(
        app,
        Notice::new(NoticeCode::NotesNotSent, NoticeSource::Mail)
            .with_detail(title)
            .with_fix(app, Some(fix.clone())),
    );
    if matches!(fix, Fix::ReconnectGmail) {
        let app = app.clone();
        std::thread::spawn(move || {
            super::prompt::ask_fix(&app, super::prompt::FixRow::GmailNotesNotSent)
        });
    }
}

/// Gmail's sign-in is back ([`crate::fix::after_fixed`]): the lines that
/// waited for it go, and every recent meeting whose notes didn't go out
/// because of it is sent now, one after the other, in the background.
pub fn retry_after_fix(app: &AppHandle, fix: &Fix) {
    let store = app.state::<Arc<MeetingStore>>().inner().clone();
    let mut waiting = Vec::new();
    for r in store.list() {
        let lines: Vec<String> = r
            .warning_fixes
            .iter()
            .filter(|(_, f)| *f == fix)
            .map(|(l, _)| l.clone())
            .collect();
        if lines.is_empty() {
            continue;
        }
        let _ = store.update(&r.id, |r| {
            r.warnings.retain(|w| !lines.contains(w));
            for l in &lines {
                r.warning_fixes.remove(l);
            }
        });
        super::emit_changed(app, &r.id);
        if r.mailed.is_none() && !r.mail_held {
            waiting.push(r.id.clone());
        }
    }
    if waiting.is_empty() {
        return;
    }
    log::info!(
        "Gmail is back: sending the notes of {} meeting(s) that waited for it",
        waiting.len()
    );
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("mail-retry".into())
        .spawn(move || {
            for id in waiting {
                send_auto(&app, &id);
            }
        });
}

/// Where sending stands, for Settings: calendar access and Mail's accounts.
#[derive(Debug, Clone, Serialize, Type)]
pub struct MailSetup {
    pub calendar: CalendarAccess,
    /// Mail's sending addresses.
    pub accounts: Vec<String>,
    /// Why Mail can't send, in the app's language.
    pub error: Option<String>,
}

/// Asks for what sending needs (the calendar prompt, then Mail's
/// Automation prompt by reading its accounts) and says where it stands.
/// Only after the person's own action: turning the switch on.
pub fn setup(app: &AppHandle) -> MailSetup {
    let calendar = match calendar::access() {
        CalendarAccess::NotDetermined => calendar::request(),
        a => a,
    };
    if let Some(address) = super::gmail_account::connected(app) {
        return MailSetup {
            calendar,
            accounts: vec![address],
            error: None,
        };
    }
    let (accounts, error) = match MailApp.accounts() {
        Ok(a) if a.is_empty() => (
            Vec::new(),
            Some(send_error_text(app, &SendError::NoAccount)),
        ),
        Ok(a) => (a.into_iter().map(|a| a.email).collect(), None),
        Err(e) => (Vec::new(), Some(send_error_text(app, &e))),
    };
    MailSetup {
        calendar,
        accounts,
        error,
    }
}

/// Adds or removes an email in `mail_objections.json` without touching
/// `VoiceProfiles` (used by `voices::set_mail_opt_out` to avoid recursion).
pub(crate) fn set_email_objection(
    app: &AppHandle,
    email: &str,
    blocked: bool,
) -> Result<bool, String> {
    if blocked {
        objections(app)
            .add(email, &today(), Source::ByHand)
            .map_err(|e| e.to_string())
    } else {
        objections(app).remove(email).map_err(|e| e.to_string())
    }
}

pub fn add_objection(app: &AppHandle, email: &str) -> Result<bool, String> {
    let added = objections(app)
        .add(email, &today(), Source::ByHand)
        .map_err(|e| e.to_string())?;
    if let Some(norm) = meeting_mail::normalize_email(email) {
        if let Some(mut profiles) = super::process::voice_profiles(app) {
            if let Some(name) = profiles.name_for_email(&norm).map(str::to_string) {
                let _ = profiles.update(&name, |p| p.no_mail = true);
            }
        }
    }
    super::emit_changed(app, "");
    Ok(added)
}

pub fn remove_objection(app: &AppHandle, email: &str) -> Result<bool, String> {
    let removed = objections(app).remove(email).map_err(|e| e.to_string())?;
    if let Some(norm) = meeting_mail::normalize_email(email) {
        if let Some(mut profiles) = super::process::voice_profiles(app) {
            if let Some(name) = profiles.name_for_email(&norm).map(str::to_string) {
                let _ = profiles.update(&name, |p| p.no_mail = false);
            }
        }
    }
    super::emit_changed(app, "");
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(email: &str) -> Recipient {
        Recipient {
            name: None,
            email: email.into(),
        }
    }

    #[test]
    fn only_planned_addresses_are_sent_again() {
        let planned = vec![r("anna@example.com"), r("ben@example.com")];
        let got = only_these(planned.clone(), &["ben@example.com".into()]).unwrap();
        assert_eq!(got, vec![r("ben@example.com")]);
        // Case does not matter.
        let got = only_these(planned.clone(), &["ANNA@example.com".into()]).unwrap();
        assert_eq!(got, vec![r("anna@example.com")]);
        // An address the plan doesn't hold refuses the whole send.
        assert_eq!(
            only_these(
                planned,
                &["ben@example.com".into(), "eve@example.com".into()]
            ),
            Err(1)
        );
    }

    fn cal_event(title: &str, url: Option<&str>, location: Option<&str>) -> CalendarEvent {
        CalendarEvent {
            title: title.into(),
            start: 0.0,
            end: 1800.0,
            all_day: false,
            url: url.map(Into::into),
            location: location.map(Into::into),
            notes: None,
            organizer: None,
            attendees: Vec::new(),
            account: None,
            series_id: None,
            calendar_owner: None,
            calendar_self: None,
            calendar: None,
        }
    }

    #[test]
    fn in_person_meeting_is_skipped_by_default_on_auto_mail_while_online_is_sent() {
        let office = cal_event("Kaffee", None, Some("Büro Raum 2"));
        let meet = cal_event("Sync", Some("https://meet.google.com/abc-defg-hij"), None);

        // In-person meeting (no system audio, no call app, physical location): skipped on auto.
        assert!(should_skip_auto_in_person(
            true,
            false,
            false,
            Some(false),
            None,
            Some(&office)
        ));
        // Phone recording: skipped on auto, even with a calendar Meet link.
        assert!(should_skip_auto_in_person(
            true,
            false,
            false,
            Some(false),
            Some("Phone"),
            Some(&meet)
        ));
        // Manual send on in-person meeting: NOT skipped.
        assert!(!should_skip_auto_in_person(
            false,
            false,
            false,
            Some(false),
            None,
            Some(&office)
        ));
        // Setting `mail_notes_in_person = true`: auto-mail NOT skipped.
        assert!(!should_skip_auto_in_person(
            true,
            true,
            false,
            Some(false),
            None,
            Some(&office)
        ));
        // Online call (system audio speech): NOT skipped.
        assert!(!should_skip_auto_in_person(
            true,
            false,
            false,
            Some(true),
            None,
            None
        ));
        // Online call (call app detected): NOT skipped.
        assert!(!should_skip_auto_in_person(
            true,
            false,
            false,
            Some(false),
            Some("Zoom"),
            None
        ));
        // Online meeting in calendar with Meet link: NOT skipped.
        assert!(!should_skip_auto_in_person(
            true,
            false,
            false,
            Some(false),
            None,
            Some(&meet)
        ));
        // Slack huddle: NOT skipped.
        assert!(!should_skip_auto_in_person(
            true,
            false,
            true,
            Some(false),
            None,
            None
        ));
    }

    #[test]
    fn opted_out_speaker_is_filtered_out_and_included_again_when_re_enabled() {
        let mut profiles = vec![
            // Opted-out speaker with no email on profile yet (email comes from calendar invite).
            diarize::VoiceProfile {
                name: "Olaf Kurz".into(),
                embeddings: vec![],
                emails: vec![],
                consent_at: None,
                last_heard: None,
                aliases: vec!["Olaf".into()],
                no_mail: true,
                tags: vec![],
            },
            // Normal speaker.
            diarize::VoiceProfile {
                name: "Lea Brandt".into(),
                embeddings: vec![],
                emails: vec!["lea@example.com".into()],
                consent_at: None,
                last_heard: None,
                aliases: vec![],
                no_mail: false,
                tags: vec![],
            },
        ];
        let speakers = vec![
            ("Olaf Kurz".to_string(), "olaf@kunde.example".to_string()),
            ("Lea Brandt".to_string(), "lea@example.com".to_string()),
        ];
        let event = with_speakers(None, &speakers, "Sync", 0.0, 1800.0).unwrap();
        let base = Objections::default();

        // Opt-out active: Olaf is filtered out as Objected, Lea stays.
        let eff = effective_objections(&base, &profiles, &speakers);
        let list = recipients(&event, &[], &eff);
        let to: Vec<&str> = list.to.iter().map(|r| r.email.as_str()).collect();
        assert_eq!(to, ["lea@example.com"]);
        assert_eq!(
            list.skipped,
            vec![("olaf@kunde.example".to_string(), Skipped::Objected)]
        );

        // Opt-out removed: Olaf is included again.
        profiles[0].no_mail = false;
        let eff = effective_objections(&base, &profiles, &speakers);
        let list = recipients(&event, &[], &eff);
        let to: Vec<&str> = list.to.iter().map(|r| r.email.as_str()).collect();
        assert_eq!(to, ["olaf@kunde.example", "lea@example.com"]);
        assert!(list.skipped.is_empty());
    }
}

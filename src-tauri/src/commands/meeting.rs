//! Tauri commands for meeting notes. Meeting recording is macOS only. On
//! other platforms the same commands exist (so the generated bindings match)
//! and report that the feature is unavailable.

#[cfg(meetings)]
use crate::meeting::{
    self,
    store::{MeetingRecord, MeetingStatus, MeetingStore},
    MeetingManager,
};
use crate::settings::MeetingSettings;
#[cfg(meetings)]
use std::sync::Arc;
use tauri::AppHandle;

/// A meeting's note, split for the app: summary (Markdown) and transcript
/// (plain "[00:03] Speaker 2: Hi." lines, ready to copy).
#[derive(Clone, Debug, serde::Serialize, specta::Type)]
pub struct MeetingNoteParts {
    pub summary: String,
    pub transcript: String,
    /// The person's own lines with Sokki's additions under them (the
    /// note's "Meine Notizen" section, Markdown), empty without notes.
    pub combined: String,
    /// Where each point of `summary` was said: the transcript lines it
    /// comes from, found by word matching (`meeting_core::cite`). Points
    /// with no match are left out.
    pub cites: Vec<SummaryCite>,
}

/// One point of the summary and the transcript lines it comes from.
#[derive(Clone, Debug, serde::Serialize, specta::Type)]
pub struct SummaryCite {
    /// The point's line in `summary` (0-based, split on newlines).
    pub line: u32,
    /// The cited lines' indexes in `transcript` (split on newlines).
    pub lines: Vec<u32>,
    /// Their start times in seconds, as in their "[mm:ss]" stamps.
    pub start_s: Vec<f64>,
}

/// A QR code (SVG) for a link the app hands out, e.g. sokki.org/get.
#[tauri::command]
#[specta::specta]
pub fn qr_code_svg(text: String) -> Result<String, String> {
    qrcode::QrCode::new(text.as_bytes())
        .map(|c| {
            c.render::<qrcode::render::svg::Color>()
                .min_dimensions(160, 160)
                .quiet_zone(true)
                .build()
        })
        .map_err(|e| e.to_string())
}

/// Asks macOS for "System Audio Recording" by opening the system-sound tap
/// for a moment (that shows macOS's prompt the first time). macOS has no way
/// to read the answer, so this only asks.
#[tauri::command]
#[specta::specta]
pub async fn request_system_audio_permission() -> Result<(), String> {
    #[cfg(meetings)]
    {
        return tokio::task::spawn_blocking(|| {
            let path = std::env::temp_dir().join(format!("sokki-ask-{}.flac", std::process::id()));
            let capture = crate::meeting::system_tap::SystemAudioCapture::start(path.clone(), None)
                .map_err(|e| e.to_string())?;
            std::thread::sleep(std::time::Duration::from_millis(500));
            let _ = capture.stop();
            let _ = std::fs::remove_file(&path);
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    #[cfg(not(meetings))]
    Err("System sound needs macOS.".into())
}

/// The answer from the call window (`meeting/prompt.rs`): "not_now",
/// "record", "record_screen", "keep" or "stop".
#[tauri::command]
#[specta::specta]
pub fn meeting_prompt_answer(answer: String) -> Result<(), String> {
    crate::meeting::prompt::answer(answer);
    Ok(())
}

/// A click in the meeting reminder (`meeting/reminder.rs`): "join",
/// "record", "close" or "settings" for the row `key`. Off the main thread:
/// starting the recording must never wait for the window.
#[tauri::command]
#[specta::specta]
pub async fn meeting_reminder_action(
    app: AppHandle,
    key: String,
    action: String,
) -> Result<(), String> {
    #[cfg(meetings)]
    {
        tokio::task::spawn_blocking(move || meeting::reminder::act(&app, &key, &action))
            .await
            .map_err(|e| e.to_string())?
    }
    #[cfg(not(meetings))]
    {
        let _ = (app, key, action);
        Err("meeting reminders need the Mac calendar".into())
    }
}

/// The Mac calendar access for the reminder switch: "allowed",
/// "not_determined", "denied", "restricted" or "write_only". `ask`: show
/// macOS's prompt when never asked (after the person turned the switch on).
#[tauri::command]
#[specta::specta]
pub async fn meeting_calendar_access(ask: bool) -> Result<String, String> {
    #[cfg(meetings)]
    {
        use meeting::calendar::{self, CalendarAccess};
        let access = tokio::task::spawn_blocking(move || match calendar::eventkit_access() {
            CalendarAccess::NotDetermined if ask => calendar::request(),
            other => other,
        })
        .await
        .map_err(|e| e.to_string())?;
        Ok(match access {
            CalendarAccess::Allowed => "allowed",
            CalendarAccess::NotDetermined => "not_determined",
            CalendarAccess::Denied => "denied",
            CalendarAccess::Restricted => "restricted",
            CalendarAccess::WriteOnly => "write_only",
        }
        .into())
    }
    #[cfg(not(meetings))]
    {
        let _ = ask;
        Ok("restricted".into())
    }
}

/// Phone link pairing details for the settings page.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn get_phone_link_info(app: AppHandle) -> Result<meeting::phone_link::PhoneLinkInfo, String> {
    Ok(meeting::phone_link::info(&app))
}

/// A new pairing code; stops new pairings with the old one (paired phones
/// keep working).
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn renew_phone_link_code(app: AppHandle) -> Result<String, String> {
    Ok(meeting::phone_link::renew_code(&app))
}

/// Forgets a paired phone.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn remove_paired_phone(app: AppHandle, id: String) -> Result<(), String> {
    meeting::phone_link::remove_phone(&app, &id);
    Ok(())
}

/// Sent whenever a meeting record changes (recording, progress, done, failed).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, specta::Type, tauri_specta::Event)]
pub struct MeetingChanged {
    pub id: String,
}
#[cfg(meetings)]
use tauri::{Manager, State};

/// Off the main thread, like the shortcut's path: opening and closing the
/// captures must never freeze the window or the recording pill.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn start_meeting_recording(app: AppHandle) -> Result<String, String> {
    log::info!("Meeting start via the Sokki window");
    tokio::task::spawn_blocking(move || meeting::start_meeting(&app, None))
        .await
        .map_err(|e| e.to_string())?
}

/// Stops the meeting and starts turning it into a note. Returns its id.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn stop_meeting_recording(app: AppHandle) -> Result<String, String> {
    log::info!("Meeting stop via the recording pill or the Sokki window");
    tokio::task::spawn_blocking(move || meeting::stop_meeting(&app))
        .await
        .map_err(|e| e.to_string())?
}

/// A click on the recording pill: Sokki's window comes forward on the
/// meeting's page (the one recording, else the newest).
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn open_meeting_from_pill(app: AppHandle) {
    meeting::indicator::open_meeting(&app, "pill");
}

/// The page reports that it shows what `open-meeting` asked for: logs the
/// time from the click to the page on screen, and what is on screen
/// (`section`, the meeting `shown`), so a test can check it. Over 300 ms
/// is slow (AGENTS.md, "Every action feels instant").
#[tauri::command]
#[specta::specta]
pub fn meeting_page_shown(
    source: String,
    asked: Option<String>,
    section: String,
    shown: Option<String>,
    ms: f64,
) {
    let what = format!(
        "Meeting page on screen {ms:.0} ms after the {source} click: section {section}, \
         meeting {} (asked for {})",
        shown.as_deref().unwrap_or("none"),
        asked.as_deref().unwrap_or("none")
    );
    if ms > 300.0 || shown != asked {
        log::warn!("{what}");
    } else {
        log::info!("{what}");
    }
}

#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn is_meeting_recording(meetings: State<'_, Arc<MeetingManager>>) -> bool {
    meetings.is_recording()
}

/// Moves the running meeting to another microphone ("Sokki hears nothing"
/// hint in the recording bar). `name` as `get_available_microphones` lists it.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn switch_meeting_microphone(
    meetings: State<'_, Arc<MeetingManager>>,
    name: String,
) -> Result<(), String> {
    meetings.switch_mic(&name).map_err(|e| e.to_string())
}

/// Meetings, newest first.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn list_meetings(store: State<'_, Arc<MeetingStore>>) -> Result<Vec<MeetingRecord>, String> {
    Ok(store.list())
}

/// The last meetings that started by themselves (at most 3), newest first,
/// with their titles, for Settings › Meetings.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn auto_meeting_recent(
    app: AppHandle,
    store: State<'_, Arc<MeetingStore>>,
) -> Vec<crate::meeting::auto::AutoStart> {
    let records = store.list();
    let mut list = crate::meeting::auto::recent(&app);
    for e in &mut list {
        e.title = records
            .iter()
            .find(|r| r.id == e.meeting_id)
            .and_then(|r| r.title.clone());
    }
    list
}

/// Opens the meeting's note: in Obsidian when the notes folder is inside a
/// vault, otherwise with the default app for Markdown.
/// Summary and transcript of a meeting, read from its note (so edits made
/// in the note show up here).
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn get_meeting_note(
    store: State<'_, Arc<MeetingStore>>,
    id: String,
) -> Result<MeetingNoteParts, String> {
    let record = store.get(&id).ok_or("Meeting not found")?;
    let path = record.note_path.ok_or("This meeting has no note yet")?;
    let md = std::fs::read_to_string(&path)
        .map_err(|e| format!("The note could not be read ({path}): {e}"))?;
    let p = meeting_core::note::split_note(&md);
    let t0 = std::time::Instant::now();
    let cites = meeting_core::cite::cite_note(&p.summary, &p.transcript)
        .into_iter()
        .map(|c| SummaryCite {
            line: c.line,
            lines: c.lines,
            start_s: c.start_s,
        })
        .collect::<Vec<_>>();
    log::debug!("summary citations: {} in {:?}", cites.len(), t0.elapsed());
    Ok(MeetingNoteParts {
        summary: p.summary,
        transcript: p.transcript,
        combined: p.own_notes,
        cites,
    })
}

/// What the person typed into the meeting's notes, as typed.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn get_meeting_notes(store: State<'_, Arc<MeetingStore>>, id: String) -> String {
    crate::meeting::own_notes::text(&store, &id)
}

/// Saves the meeting's notes; called as the person types.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn set_meeting_notes(
    app: AppHandle,
    store: State<'_, Arc<MeetingStore>>,
    id: String,
    text: String,
) -> Result<(), String> {
    let record = store.get(&id).ok_or("Meeting not found")?;
    crate::meeting::own_notes::save(&store, &record, &text).map_err(|e| format!("{e:#}"))?;
    // A note's first line is its title: the list shows the new one.
    if record.note_only && store.get(&id).map(|r| r.title) != Some(record.title) {
        meeting::emit_changed(&app, &id);
    }
    Ok(())
}

/// "+ Notiz": a new, empty note without a recording. Returns its id.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn new_note(app: AppHandle) -> Result<String, String> {
    let store = app.state::<Arc<MeetingStore>>();
    let r = crate::meeting::own_notes::new_note(&store).map_err(|e| format!("{e:#}"))?;
    log::info!("New note {}", r.id);
    meeting::emit_changed(&app, &r.id);
    Ok(r.id)
}

/// "Aufnahme starten" in a note: a meeting starts, the note's lines move
/// into it. Off the main thread, like every start. Returns the meeting's id.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn start_meeting_from_note(app: AppHandle, id: String) -> Result<String, String> {
    log::info!("Meeting start from note {id}");
    tokio::task::spawn_blocking(move || meeting::start_meeting_from_note(&app, &id))
        .await
        .map_err(|e| e.to_string())?
}

/// Saves the meeting's note as one web page (title, date, summary; no
/// transcript) that opens in any browser, then shows it in Finder.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn save_meeting_page(
    app: AppHandle,
    store: State<'_, Arc<MeetingStore>>,
    id: String,
    path: String,
    date: String,
) -> Result<(), String> {
    let record = store.get(&id).ok_or("Meeting not found")?;
    let note = record.note_path.ok_or("This meeting has no note yet")?;
    let md = std::fs::read_to_string(&note)
        .map_err(|e| format!("The note could not be read ({note}): {e}"))?;
    let lang = crate::settings::get_settings(&app).app_language;
    let lang = lang.split('-').next().unwrap_or("en").to_string();
    let title = record.title.unwrap_or_else(|| "Meeting".to_string());
    let html = meeting_core::share::note_html(&md, &title, &date, &lang);
    std::fs::write(&path, html)
        .map_err(|e| format!("The page could not be saved ({path}): {e}"))?;
    // Shown in Finder (Explorer on Windows), selected.
    let _ = tauri_plugin_opener::reveal_item_in_dir(&path);
    Ok(())
}

/// What "Send to everyone" would do for a meeting: the calendar event,
/// who gets the mail and who is left out, and the mail itself. Never opens
/// Mail or asks for anything.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn meeting_mail_preview(
    app: AppHandle,
    id: String,
) -> Result<crate::meeting::mail::MailPreview, String> {
    crate::meeting::mail::preview(&app, &id)
}

/// Sends the meeting's notes to everyone in its calendar event, from the
/// person's Apple Mail. Asks for the calendar first if it never did.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn meeting_mail_send(
    app: AppHandle,
    id: String,
) -> Result<crate::meeting::store::Mailed, String> {
    tokio::task::spawn_blocking(move || crate::meeting::mail::send(&app, &id, false))
        .await
        .map_err(|e| e.to_string())?
}

/// "Nicht senden": the meeting's automatic mail, waiting to go out, doesn't.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn meeting_mail_hold(app: AppHandle, id: String) -> Result<(), String> {
    crate::meeting::mail::hold(&app, &id)
}

/// Sends the meeting's notes to these addresses only: people named after
/// the notes went out ("Nachsenden").
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn meeting_mail_send_to(
    app: AppHandle,
    id: String,
    emails: Vec<String>,
) -> Result<crate::meeting::store::Mailed, String> {
    tokio::task::spawn_blocking(move || crate::meeting::mail::send_to(&app, &id, &emails))
        .await
        .map_err(|e| e.to_string())?
}

/// Asks for what sending needs (calendar, then control of Mail) and says
/// where it stands. Called when the person turns automatic sending on.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn mail_setup(app: AppHandle) -> Result<crate::meeting::mail::MailSetup, String> {
    tokio::task::spawn_blocking(move || crate::meeting::mail::setup(&app))
        .await
        .map_err(|e| e.to_string())
}

/// Whether this build can send through Gmail, and the connected address.
#[cfg(meetings)]
#[derive(serde::Serialize, specta::Type)]
pub struct GmailStatus {
    pub available: bool,
    pub connected: Option<String>,
}

#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn gmail_status(app: AppHandle) -> GmailStatus {
    GmailStatus {
        available: crate::meeting::gmail_account::offered(&app),
        connected: crate::meeting::gmail_account::connected(&app),
    }
}

/// Opens Google's consent page (only `gmail.send`) and waits for the
/// answer, up to 5 minutes. Returns the connected address.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn gmail_connect(app: AppHandle) -> Result<String, String> {
    tokio::task::spawn_blocking(move || crate::meeting::gmail_account::connect(&app))
        .await
        .map_err(|e| e.to_string())?
}

/// Google Calendar for Settings › Meetings: offered at all, and the
/// connected accounts with their last read.
#[cfg(meetings)]
#[derive(serde::Serialize, specta::Type)]
pub struct GoogleCalendarStatus {
    pub available: bool,
    pub accounts: Vec<crate::meeting::gcal_account::AccountState>,
}

#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn google_calendar_status(app: AppHandle) -> GoogleCalendarStatus {
    GoogleCalendarStatus {
        available: crate::meeting::gcal_account::offered(&app),
        accounts: crate::meeting::gcal_account::states(&app),
    }
}

/// Opens Google's consent page (calendar, read only) and waits for the
/// answer, up to 5 minutes. Returns the connected address.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn google_calendar_connect(app: AppHandle) -> Result<String, String> {
    tokio::task::spawn_blocking(move || crate::meeting::gcal_account::connect(&app))
        .await
        .map_err(|e| e.to_string())?
}

/// Revokes the account's calendar access at Google and forgets it.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn google_calendar_disconnect(app: AppHandle, email: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || crate::meeting::gcal_account::disconnect(&app, &email))
        .await
        .map_err(|e| e.to_string())?
}

/// Revokes Sokki's access at Google and forgets the token.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn gmail_disconnect(app: AppHandle) -> Result<(), String> {
    tokio::task::spawn_blocking(move || crate::meeting::gmail_account::disconnect(&app))
        .await
        .map_err(|e| e.to_string())?
}

/// The people who asked for no more mail, lower case.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn mail_objections(app: AppHandle) -> Vec<String> {
    crate::meeting::mail::objections(&app)
        .list()
        .iter()
        .map(|o| o.email.clone())
        .collect()
}

/// Puts an address on the no-more-mail list. False: no address, or listed.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn mail_objection_add(app: AppHandle, email: String) -> Result<bool, String> {
    crate::meeting::mail::add_objection(&app, &email)
}

/// Takes an address off the no-more-mail list.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn mail_objection_remove(app: AppHandle, email: String) -> Result<bool, String> {
    crate::meeting::mail::remove_objection(&app, &email)
}

#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn open_meeting_note(store: State<'_, Arc<MeetingStore>>, id: String) -> Result<(), String> {
    let record = store.get(&id).ok_or("Meeting not found")?;
    let path = record.note_path.ok_or("This meeting has no note yet")?;
    let path = std::path::PathBuf::from(path);
    if !path.exists() {
        return Err(format!("The note was moved or deleted: {}", path.display()));
    }
    let target = match obsidian_url(&path) {
        Some(url) => url,
        None => path.to_string_lossy().into_owned(),
    };
    meeting::open_link(&target).map_err(|e| format!("Opening the note failed: {e}"))?;
    Ok(())
}

/// `obsidian://open?path=…` when the file sits inside an Obsidian vault.
#[cfg(meetings)]
fn obsidian_url(path: &std::path::Path) -> Option<String> {
    let in_vault = path
        .ancestors()
        .skip(1)
        .any(|dir| dir.join(".obsidian").is_dir());
    if !in_vault {
        return None;
    }
    let encoded: String = path
        .to_string_lossy()
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    Some(format!("obsidian://open?path={encoded}"))
}

/// Processes a meeting again from its audio (e.g. after changing the model).
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn reprocess_meeting(app: AppHandle, id: String) -> Result<(), String> {
    let store = app.state::<Arc<MeetingStore>>();
    let record = store.get(&id).ok_or("Meeting not found")?;
    if record.audio_deleted {
        return Err("The audio of this meeting was already deleted.".into());
    }
    if matches!(
        record.status,
        MeetingStatus::Recording | MeetingStatus::Processing { .. }
    ) {
        return Err("This meeting is still being recorded or processed.".into());
    }
    store
        .update(&id, |r| {
            r.status = MeetingStatus::Processing {
                stage: "waiting".into(),
                progress: None,
            };
            r.warnings.clear();
            r.summary_missing = None;
            r.summary_redo = None;
        })
        .map_err(|e| e.to_string())?;
    meeting::emit_changed(&app, &id);
    meeting::process::spawn(app.clone(), id, None);
    Ok(())
}

/// Adds the missing summary to a done meeting's note, from the note itself
/// (works after the audio is deleted). Starts Ollama first if it isn't
/// running. The card follows through `emit_changed`.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn summarize_meeting(app: AppHandle, id: String) -> Result<(), String> {
    let store = app.state::<Arc<MeetingStore>>();
    let record = store.get(&id).ok_or("Meeting not found")?;
    if record.status != MeetingStatus::Done || record.note_path.is_none() {
        return Err("This meeting has no note yet.".into());
    }
    meeting::process::spawn_summarize(app.clone(), id, true);
    Ok(())
}

/// "Neu zusammenfassen": writes the summary again with the prompt and model
/// set now, from the note's transcript. Returns at once.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn rewrite_meeting_summary(app: AppHandle, id: String) -> Result<(), String> {
    meeting::summary_redo::start(&app, &id)
}

/// "Vorherige zurück": the summary from before the last rewrite.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn restore_meeting_summary(app: AppHandle, id: String) -> Result<(), String> {
    meeting::summary_redo::restore(&app, &id)
}

/// Writes a waiting summary now with the person's signed-in CLI
/// ("claude_cli", "codex_cli" or "copilot_cli"), once, leaving the chosen
/// model as it is: the meeting card's way out while the model on this Mac waits.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn summarize_meeting_with(app: AppHandle, id: String, provider: String) -> Result<(), String> {
    if !matches!(
        provider.as_str(),
        "claude_cli" | "codex_cli" | "copilot_cli"
    ) {
        return Err(format!("Not a CLI: {provider}"));
    }
    let store = app.state::<Arc<MeetingStore>>();
    let record = store.get(&id).ok_or("Meeting not found")?;
    if record.status != MeetingStatus::Done || record.note_path.is_none() {
        return Err("This meeting has no note yet.".into());
    }
    meeting::process::spawn_summarize_with(app.clone(), id, true, Some(provider));
    Ok(())
}

/// Why waiting summaries haven't come yet (memory, or the model not ready),
/// for the meeting card.
#[tauri::command]
#[specta::specta]
pub fn summary_wait() -> crate::meeting::process::SummaryWait {
    crate::meeting::process::summary_wait()
}

/// The locale dates and times follow: the Mac's region and clock setting
/// (System Settings → General → Language & Region), not the app language.
/// "en_DE" → "en-DE" (24.11., 15:20); the 24-hour switch, when set, as a
/// Unicode extension ("en-US-u-hc-h23"). `None` where the system gives none.
#[tauri::command]
#[specta::specta]
pub fn date_format_locale() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        // Region settings: the format's locale ("de-DE") and its short
        // time ("HH:mm" is 24-hour, "h:mm tt" 12-hour).
        let intl = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(r"Control Panel\International")
            .ok()?;
        let id: String = intl.get_value("LocaleName").ok()?;
        let time: String = intl.get_value("sShortTime").unwrap_or_default();
        let cycle = if time.contains('H') {
            Some("h23")
        } else if time.contains('h') {
            Some("h12")
        } else {
            None
        };
        return bcp47(&id, cycle);
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSLocale, NSString, NSUserDefaults};
        let id = NSLocale::currentLocale().localeIdentifier().to_string();
        let defaults = NSUserDefaults::standardUserDefaults();
        let force = |key: &str| defaults.boolForKey(&NSString::from_str(key));
        let cycle = if force("AppleICUForce24HourTime") {
            Some("h23")
        } else if force("AppleICUForce12HourTime") {
            Some("h12")
        } else {
            None
        };
        return bcp47(&id, cycle);
    }
    #[cfg(not(meetings))]
    None
}

/// "en_DE@calendar=gregorian" → "en-DE", with `-u-hc-<cycle>` when given.
#[cfg_attr(not(meetings), allow(dead_code))]
fn bcp47(id: &str, cycle: Option<&str>) -> Option<String> {
    let base = id.split('@').next()?.replace('_', "-");
    if base.is_empty() {
        return None;
    }
    Some(match cycle {
        Some(c) => format!("{base}-u-hc-{c}"),
        None => base,
    })
}

#[cfg(test)]
mod locale_tests {
    #[test]
    fn mac_locale_ids_become_bcp47() {
        assert_eq!(super::bcp47("en_DE", None).as_deref(), Some("en-DE"));
        assert_eq!(
            super::bcp47("en_US@calendar=gregorian", Some("h23")).as_deref(),
            Some("en-US-u-hc-h23")
        );
        assert_eq!(super::bcp47("", None), None);
    }
}

/// Sets the title the person typed; nothing replaces it later. It goes into
/// the note's title heading too (once there is a note).
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn set_meeting_title(app: AppHandle, id: String, title: String) -> Result<(), String> {
    let store = app.state::<Arc<MeetingStore>>();
    let mut typed = false;
    let r = store
        .update(&id, |r| typed = meeting::title::set_typed(r, &title))
        .map_err(|e| e.to_string())?;
    if !typed {
        return Err("The title is empty.".into());
    }
    meeting::title::write_typed_into_note(&r);
    meeting::emit_changed(&app, &id);
    crate::local_index::refresh(&app);
    Ok(())
}

/// Deletes the meeting record and its audio. The note stays in the notes folder.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn delete_meeting(app: AppHandle, id: String) -> Result<(), String> {
    let store = app.state::<Arc<MeetingStore>>();
    let record = store.get(&id);
    if let Some(r) = &record {
        if matches!(
            r.status,
            MeetingStatus::Recording | MeetingStatus::Processing { .. }
        ) {
            return Err("Stop the recording or wait for processing to finish first.".into());
        }
    }
    store.remove(&id).map_err(|e| e.to_string())?;
    #[cfg(meetings)]
    crate::video::delete_for_meeting(&id);
    meeting::emit_changed(&app, &id);
    // Its rows leave the index too (secure_delete).
    crate::local_index::refresh(&app);
    if let Some(r) = &record {
        crate::hooks::meeting_event_for(sokki_engine::hooks::event::MEETING_DELETED, r);
    }
    Ok(())
}

#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn set_meeting_settings(app: AppHandle, settings: MeetingSettings) -> Result<(), String> {
    let mut all = crate::settings::get_settings(&app);
    let was = all.meetings.clone();
    all.meetings = settings;
    let now = all.meetings.clone();
    crate::settings::write_settings(&app, all);
    meeting::detect::sync_with_settings(&app);
    meeting::phone_link::sync_with_settings(&app);
    meeting::voices::privacy_changed(&app, &was, &now);
    Ok(())
}

/// The language model's state for the settings page. `probe` makes a tiny
/// real request to a cloud provider.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn meeting_llm_status(
    app: AppHandle,
    probe: bool,
) -> Result<meeting::process::LlmStatus, String> {
    let all = crate::settings::get_settings(&app);
    let keys: std::collections::HashMap<String, String> = (*all.post_process_api_keys).clone();
    tauri::async_runtime::spawn_blocking(move || {
        meeting::process::llm_status(&all.meetings, &keys, probe)
    })
    .await
    .map_err(|e| e.to_string())
}

/// A coding CLI found on this Mac ("claude_cli", "codex_cli", or "copilot_cli"),
/// for the hint that Sokki can use it and for Settings › Models.
#[derive(serde::Serialize, specta::Type, Clone, Debug)]
pub struct FoundLlmCli {
    pub provider: String,
    pub path: String,
    /// Signed in (asked without spending tokens); null: couldn't ask.
    pub logged_in: Option<bool>,
}

/// The coding CLIs installed here, each with its login state. About a
/// second per CLI, off the main thread. Honors `meetings.cli_path` for its
/// matching provider so Settings disclosure matches runtime resolution.
#[tauri::command]
#[specta::specta]
pub async fn find_llm_clis(app: AppHandle) -> Result<Vec<FoundLlmCli>, String> {
    let settings = crate::settings::get_settings(&app);
    let llm_provider = settings.meetings.llm_provider;
    let cli_path = settings.meetings.cli_path;
    tauri::async_runtime::spawn_blocking(move || {
        sokki_engine::llm::found_clis_with_hint(&llm_provider, &cli_path)
            .into_iter()
            .map(|c| FoundLlmCli {
                provider: c.provider,
                path: c.path,
                logged_in: c.logged_in,
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

/// One Claude Code login on this Mac (a subscription), for Settings ›
/// Models: whether it is signed in, under which address and plan, whether
/// it is at its usage limit, and whether it writes next.
#[derive(serde::Serialize, specta::Type, Clone, Debug)]
pub struct ClaudeLogin {
    /// Its config folder; null: the default (`~/.claude`).
    pub dir: Option<String>,
    /// "default", "t3", "env" or "settings".
    pub source: String,
    pub logged_in: Option<bool>,
    pub email: Option<String>,
    /// "max", "pro", …
    pub plan: Option<String>,
    /// At its usage limit until then (Unix seconds).
    pub limited_until: Option<i64>,
    /// The next request runs under it.
    pub writing: bool,
}

/// Claude Code's logins on this Mac: `~/.claude`, T3 Code's Claude
/// instances and `meetings.cli_claude_config_dirs`. About a second, off the
/// main thread; spends no tokens.
#[tauri::command]
#[specta::specta]
pub async fn claude_logins(app: AppHandle) -> Result<Vec<ClaudeLogin>, String> {
    let s = crate::settings::get_settings(&app);
    let llm = sokki_engine::llm::LlmSettings {
        cli_path: s.meetings.cli_path.clone(),
        claude_config_dirs: s.meetings.cli_claude_config_dirs.clone(),
        ..Default::default()
    };
    tauri::async_runtime::spawn_blocking(move || {
        sokki_engine::llm::claude_accounts(&llm)
            .into_iter()
            .map(|a| ClaudeLogin {
                dir: a.dir,
                source: serde_json::to_value(a.source)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_default(),
                logged_in: a.logged_in,
                email: a.email,
                plan: a.plan,
                limited_until: a.limited_until,
                writing: a.writing,
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

/// A GitHub Copilot model returned by `models.list()` for Settings › Models.
#[derive(serde::Serialize, specta::Type, Clone, Debug)]
pub struct CopilotModelChoice {
    pub id: String,
    pub name: String,
    pub is_auto: bool,
}

/// Lists the models available under the signed-in GitHub Copilot account
/// via JSON-RPC without spending tokens. Cached for 5 minutes unless
/// `force` is true.
#[tauri::command]
#[specta::specta]
pub async fn list_copilot_models(
    app: AppHandle,
    force: Option<bool>,
) -> Result<Vec<CopilotModelChoice>, String> {
    let s = crate::settings::get_settings(&app);
    let llm = sokki_engine::llm::LlmSettings {
        provider: s.meetings.llm_provider.clone(),
        cli_path: s.meetings.cli_path.clone(),
        ..Default::default()
    };
    let force = force.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        sokki_engine::llm::copilot_models(&llm, force).map(|models| {
            models
                .into_iter()
                .map(|m| CopilotModelChoice {
                    id: m.id,
                    name: m.name,
                    is_auto: m.is_auto,
                })
                .collect()
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

/// Opens Terminal with the CLI's own sign-in (`claude auth login`,
/// `codex login`, `copilot login`): the person signs in through the vendor's
/// flow; Sokki never sees the login. The one window this opens is the click's result.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn open_cli_login(app: AppHandle, provider: String) -> Result<(), String> {
    let m = crate::settings::get_settings(&app).meetings;
    let kind = sokki_engine::llm::cli_kind(&provider).ok_or("not a CLI provider")?;
    if kind == meeting_core::cli_llm::CliKind::Copilot {
        sokki_engine::llm::forget_copilot_models();
    }
    let path = tauri::async_runtime::spawn_blocking(move || {
        sokki_engine::llm::find_cli(kind, &m.cli_path)
    })
    .await
    .map_err(|e| e.to_string())?
    .ok_or_else(|| format!("{} not found", kind.label()))?;
    let login = match kind {
        meeting_core::cli_llm::CliKind::Claude => "auth login",
        meeting_core::cli_llm::CliKind::Codex | meeting_core::cli_llm::CliKind::Copilot => "login",
        meeting_core::cli_llm::CliKind::OpenCode => "auth login",
    };
    // Windows: the CLI in a console window of its own.
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        log::info!("Opening a console for the {} sign-in", kind.label());
        std::process::Command::new(&path)
            .args(login.split(' '))
            .creation_flags(CREATE_NEW_CONSOLE)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    // Quoted for the shell inside Terminal, then for AppleScript.
    #[cfg(target_os = "macos")]
    {
        let cmd = format!(
            "'{}' {login}",
            path.to_string_lossy().replace('\'', "'\\''")
        );
        let script = format!(
            "tell application \"Terminal\"\n activate\n do script \"{}\"\nend tell",
            cmd.replace('\\', "\\\\").replace('"', "\\\"")
        );
        log::info!("Opening Terminal for the {} sign-in", kind.label());
        std::process::Command::new("/usr/bin/osascript")
            .args(["-e", &script])
            .status()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn open_cli_login(provider: String) -> Result<(), String> {
    let _ = provider;
    Err(UNAVAILABLE.to_string())
}

/// How far Sokki got setting up a CLI for the person, sent as the event
/// `llm-cli-setup` while [`set_up_llm_cli`] runs.
#[derive(serde::Serialize, specta::Type, Clone, Debug)]
pub struct LlmCliSetup {
    pub provider: String,
    /// "installing", "signing_in", "done" or "failed".
    pub step: String,
    /// The sign-in address the CLI printed ("browser didn't open?").
    pub url: Option<String>,
    /// What went wrong ("failed").
    pub error: Option<String>,
}

/// Sets up Claude Code or Codex for the person in one click: installs it
/// with the vendor's own installer if it isn't here, then runs its own
/// sign-in (the browser opens; Sokki never sees the login). Reports each
/// step as `llm-cli-setup`; returns the CLI as found afterwards. With
/// `use_model` ("sonnet", "" for the CLI's default), the notes use it once
/// it is signed in.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn set_up_llm_cli(
    app: AppHandle,
    provider: String,
    use_model: Option<String>,
) -> Result<FoundLlmCli, String> {
    use tauri::Emitter;
    let kind = sokki_engine::llm::cli_kind(&provider).ok_or("not a CLI provider")?;
    let send = {
        let app = app.clone();
        let provider = provider.clone();
        move |step: &str, url: Option<String>, error: Option<String>| {
            let _ = app.emit(
                "llm-cli-setup",
                LlmCliSetup {
                    provider: provider.clone(),
                    step: step.into(),
                    url,
                    error,
                },
            );
        }
    };
    let started = std::time::Instant::now();
    let result = tauri::async_runtime::spawn_blocking({
        let send = send.clone();
        move || -> anyhow::Result<FoundLlmCli> {
            let path = match sokki_engine::llm::find_cli(kind, "") {
                Some(p) => p,
                None => {
                    send("installing", None, None);
                    sokki_engine::cli_install::install(kind, &|_| {})?
                }
            };
            let mut logged_in = meeting_core::cli_llm::logged_in(kind, &path);
            if logged_in != Some(true) {
                send("signing_in", None, None);
                sokki_engine::cli_install::sign_in(kind, &path, &|u| {
                    send("signing_in", Some(u.to_string()), None)
                })?;
                logged_in = meeting_core::cli_llm::logged_in(kind, &path);
            }
            Ok(FoundLlmCli {
                provider: sokki_engine::llm::cli_provider(kind).to_string(),
                path: path.to_string_lossy().into_owned(),
                logged_in,
            })
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    match result {
        Ok(found) => {
            log::info!(
                "{} set up in {:.0} s",
                kind.label(),
                started.elapsed().as_secs_f64()
            );
            // The person picked this model for their notes: it writes them
            // from now on, also when the window that asked is gone.
            if let Some(model) = use_model {
                let mut all = crate::settings::get_settings(&app);
                all.meetings.summary_enabled = true;
                all.meetings.llm_provider = provider.clone();
                all.meetings.cli_model = model;
                crate::settings::write_settings(&app, all);
                log::info!("Notes now written by {} ({})", kind.label(), provider);
            }
            send("done", None, None);
            Ok(found)
        }
        Err(e) => {
            log::warn!("Setting up {} failed: {e:#}", kind.label());
            send("failed", None, Some(format!("{e:#}")));
            Err(format!("{e:#}"))
        }
    }
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn set_up_llm_cli(
    provider: String,
    use_model: Option<String>,
) -> Result<FoundLlmCli, String> {
    let _ = (provider, use_model);
    Err(UNAVAILABLE.to_string())
}

/// Forgets the CLI's used-up usage limit, so the next job asks it again
/// instead of waiting for the reset ("Try now" in Settings › Models).
/// The limit's notice goes too; a limit that still holds raises it anew.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn retry_cli_now(app: AppHandle) -> Result<bool, String> {
    let s = crate::settings::get_settings(&app);
    let llm = meeting::process::engine_settings(&s).llm;
    let cleared =
        tauri::async_runtime::spawn_blocking(move || sokki_engine::llm::retry_cli_now(&llm))
            .await
            .map_err(|e| e.to_string())?;
    crate::notices::clear_matching(
        &app,
        crate::notices::NoticeSource::Model,
        Some(crate::notices::NoticeCode::CliLimitReached),
    );
    log::info!("Language model: try the CLI now (a limit was held: {cleared})");
    Ok(cleared)
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn retry_cli_now() -> Result<bool, String> {
    Err(UNAVAILABLE.to_string())
}

/// Starts Ollama when it is installed but not running.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn start_ollama(app: AppHandle) -> Result<(), String> {
    let settings = crate::settings::get_settings(&app).meetings;
    tauri::async_runtime::spawn_blocking(move || meeting::process::start_ollama(&settings))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

/// Downloads the local language model (built in, or through Ollama).
/// Progress arrives as "meeting-llm-pull" events ({status, completed,
/// total}). While a download runs, waits for it instead of starting another
/// (`meeting::pull`).
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn pull_meeting_llm(app: AppHandle) -> Result<(), String> {
    use tauri::Emitter;
    let settings = crate::settings::get_settings(&app).meetings;
    tauri::async_runtime::spawn_blocking(move || {
        if settings.llm_provider.trim() == sokki_engine::llm::BUILTIN {
            wait_for_speech_downloads(&app);
            return meeting::process::download_builtin(&app);
        }
        meeting::pull::LLM.run(|note| {
            meeting::process::pull_model(&settings, |p| {
                note(p.clone());
                let _ = app.emit("meeting-llm-pull", p);
            })
            .map_err(|e| format!("{e:#}"))
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Setup starts the speech model's and the notes model's downloads with
/// one click. The first dictation waits only for the speech model (0.7 GB),
/// so Gemma's 5 GB shouldn't share the line with it: measured in a fresh
/// install, the speech model was on disk after 99 s beside Gemma and after
/// 89–93 s alone (docs/research/first-impression-2026-12.md). So the notes
/// model starts once no speech model downloads, after at most 15 min.
#[cfg(meetings)]
fn wait_for_speech_downloads(app: &AppHandle) {
    use crate::managers::model::ModelManager;
    let downloading = || {
        app.state::<Arc<ModelManager>>()
            .get_available_models()
            .iter()
            .any(|m| m.is_downloading)
    };
    // Test mode: both at once, as before 3.12.2026, to compare
    // (scripts/test-first-run.sh with PARALLEL=1).
    if crate::test_mic::active() && std::env::var_os("SOKKI_TEST_PARALLEL_DOWNLOADS").is_some() {
        log::info!("Test mode: the notes model downloads beside the speech model");
        return;
    }
    // Setup asks for both at the same moment: give the speech model's
    // download a moment to register.
    std::thread::sleep(std::time::Duration::from_secs(2));
    let started = std::time::Instant::now();
    if !downloading() {
        return;
    }
    log::info!("The notes model waits for the speech model's download");
    while downloading() && started.elapsed() < std::time::Duration::from_secs(15 * 60) {
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    log::info!(
        "The notes model's download starts, {:.0} s after it was asked for",
        started.elapsed().as_secs_f64() + 2.0
    );
}

/// A running download of the language model.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct LlmDownload {
    /// "starting", "downloading" or "verifying" (Ollama: its own words).
    pub status: String,
    pub completed: u64,
    /// 0 until known.
    pub total: u64,
}

/// What setup needs to offer the summary model.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct SummarySetup {
    /// The Mac's memory, in bytes; 0 when unknown.
    pub memory_bytes: u64,
    /// The built-in model: "ready" (on disk), "missing" (can be
    /// downloaded) or "unavailable" (this build or Mac has none).
    pub builtin: String,
    /// The download running now, if any.
    pub download: Option<LlmDownload>,
}

/// The computer's memory in bytes, 0 when it can't be read.
#[cfg(meetings)]
fn memory_bytes() -> u64 {
    crate::machine_profile::memory_bytes()
}

/// Memory, the built-in summary model's state, and its download, for
/// setup's summary screen. Cheap: no model is loaded.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn summary_model_setup(app: AppHandle) -> Result<SummarySetup, String> {
    let all = crate::settings::get_settings(&app);
    let builtin = MeetingSettings {
        llm_provider: sokki_engine::llm::BUILTIN.to_string(),
        ..all.meetings.clone()
    };
    let keys: std::collections::HashMap<String, String> = (*all.post_process_api_keys).clone();
    let state = tauri::async_runtime::spawn_blocking(move || {
        meeting::process::llm_status(&builtin, &keys, false).state
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(SummarySetup {
        memory_bytes: memory_bytes(),
        builtin: match state.as_str() {
            "ready" => "ready",
            "model_missing" => "missing",
            _ => "unavailable",
        }
        .into(),
        download: meeting::pull::LLM.progress().map(|p| LlmDownload {
            status: p.status,
            completed: p.completed,
            total: p.total,
        }),
    })
}

/// Starts the sample meeting (`meeting::sample`): a two-minute call of
/// invented people, played and recorded in real time, then processed.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn start_sample_meeting(app: AppHandle) -> Result<String, String> {
    meeting::sample::start(&app)
}

/// Stops the sample meeting and deletes it. Does nothing to a real meeting.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn stop_sample_meeting(app: AppHandle) -> Result<(), String> {
    if meeting::sample::active_id().is_some() {
        meeting::discard_meeting(&app)?;
    }
    Ok(())
}

/// A line the live transcript has heard.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct LiveLine {
    /// Seconds from the recording's start.
    pub start_s: f64,
    pub text: String,
}

/// What meeting `id`'s live transcript has heard so far, in order. Empty
/// unless `id` is the meeting recording now.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn meeting_live_transcript(app: AppHandle, id: String) -> Vec<LiveLine> {
    app.state::<Arc<MeetingManager>>()
        .heard_for(&id)
        .map(|h| {
            h.lines()
                .into_iter()
                .map(|(start_s, text)| LiveLine { start_s, text })
                .collect()
        })
        .unwrap_or_default()
}

/// Where a word stands in this meeting and in the others, for the
/// correction card.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn meeting_word_places(
    app: AppHandle,
    id: String,
    word: String,
) -> Result<meeting::fix_word::WordPlaces, String> {
    tauri::async_runtime::spawn_blocking(move || meeting::fix_word::places(&app, &id, &word))
        .await
        .map_err(|e| e.to_string())?
}

/// Writes a misheard word right in this meeting (and the ones asked for),
/// and teaches it to the Wörterbuch.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn fix_meeting_word(
    app: AppHandle,
    fix: meeting::fix_word::FixWord,
) -> Result<meeting::fix_word::FixedWord, String> {
    tauri::async_runtime::spawn_blocking(move || meeting::fix_word::fix(&app, fix))
        .await
        .map_err(|e| e.to_string())?
}

/// Takes a word correction back.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn undo_fix_meeting_word(app: AppHandle, undo: u32) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || meeting::fix_word::undo(&app, undo))
        .await
        .map_err(|e| e.to_string())?
}

/// Renames a speaker of a processed meeting in its note. With `remember`,
/// the voice is saved under the new name so later meetings recognise it.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn rename_meeting_speaker(
    app: AppHandle,
    id: String,
    from: String,
    to: String,
    remember: bool,
) -> Result<(), String> {
    let to = to.trim().to_string();
    if to.is_empty() {
        return Err("The new name is empty.".into());
    }
    let store = app.state::<Arc<MeetingStore>>();
    let record = store.get(&id).ok_or("Meeting not found")?;
    if let Some(path) = record.note_path.as_deref() {
        let md =
            std::fs::read_to_string(path).map_err(|e| format!("Reading the note failed: {e}"))?;
        let renamed = meeting_core::note::rename_speaker_in_markdown(&md, &from, &to);
        sokki_engine::speakers::write_note_keeping_mark(
            &store.audio_dir(&id),
            std::path::Path::new(path),
            &md,
            &renamed,
        )
        .map_err(|e| format!("Saving the note failed: {e}"))?;
    }
    let merge = record.speakers.iter().any(|s| *s == to);
    let dir = store.audio_dir(&id);
    let mut speakers = meeting::process::load_speakers(&dir);
    let embedding = speakers
        .iter()
        .find(|s| s.name == from)
        .and_then(|s| s.embedding.clone());
    for s in &mut speakers {
        if s.name == from {
            s.name = to.clone();
        }
    }
    let _ = std::fs::write(
        dir.join(meeting::process::SPEAKERS_FILE),
        serde_json::to_string(&speakers).unwrap_or_default(),
    );
    if remember && !meeting::voices::may_remember(&app, &to) {
        log::info!("Only my voice: {to}'s voice is not remembered");
    } else if remember {
        let embedding = embedding.ok_or("This speaker has no voice sample to remember.")?;
        let mut profiles =
            meeting::process::voice_profiles(&app).ok_or("Voice profiles unavailable")?;
        profiles
            .enroll(&to, &embedding)
            .map_err(|e| format!("{e:#}"))?;
    }
    store
        .update(&id, |r| {
            for s in &mut r.speakers {
                if *s == from {
                    *s = to.clone();
                }
            }
        })
        .map_err(|e| e.to_string())?;
    meeting::emit_changed(&app, &id);
    crate::local_index::refresh(&app);
    meeting::summary_names::after_rename(&app, &id, &from, &to, merge);
    crate::hooks::meeting_event(
        &app,
        sokki_engine::hooks::event::MEETING_SPEAKERS_NAMED,
        &id,
    );
    Ok(())
}

/// Names of remembered voices.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn list_voice_profiles(app: AppHandle) -> Result<Vec<String>, String> {
    Ok(meeting::process::voice_profiles(&app)
        .map(|p| p.names())
        .unwrap_or_default())
}

#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn delete_voice_profile(app: AppHandle, name: String) -> Result<(), String> {
    let mut profiles =
        meeting::process::voice_profiles(&app).ok_or("Voice profiles unavailable")?;
    profiles.remove(&name).map_err(|e| format!("{e:#}"))?;
    Ok(())
}

/// Every voice across meetings, for the Sprecher page.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn list_voices(app: AppHandle) -> Result<meeting::voices::VoicesPage, String> {
    tauri::async_runtime::spawn_blocking(move || meeting::voices::page(&app))
        .await
        .map_err(|e| e.to_string())
}

/// Names Sokki proposes for the unnamed speakers of a meeting.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn meeting_speaker_proposals(
    app: AppHandle,
    id: String,
) -> Result<Vec<meeting::voices::SpeakerProposal>, String> {
    tauri::async_runtime::spawn_blocking(move || meeting::voices::speaker_proposals(&app, &id))
        .await
        .map_err(|e| e.to_string())
}

/// Whom Sokki may ask, once all speakers of a meeting are named, whether
/// it may keep their voice.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn meeting_voice_offer(app: AppHandle, id: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || meeting::voices::voice_offer(&app, &id))
        .await
        .map_err(|e| e.to_string())
}

/// The voice question of a meeting was answered ("Merken" or "Nicht jetzt").
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn voice_offer_done(app: AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || meeting::voices::voice_offer_done(&app, &id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

/// Gives speakers of one or more meetings a name. With `consent`, the
/// person agreed and Sokki keeps their voice. Returns how many meetings
/// changed.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn name_voice(
    app: AppHandle,
    members: Vec<meeting::voices::VoiceMember>,
    name: String,
    emails: Vec<String>,
    consent: bool,
) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || {
        meeting::voices::name_voice(&app, &members, &name, &emails, consent)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

/// Before a speaker is given to someone Sokki knows: keeps the meeting for
/// "Rückgängig", checks the voice against everyone else Sokki knows, and
/// adds it to the person only when it can't be mistaken for anyone else.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn learn_voice_sample(
    app: AppHandle,
    id: String,
    speaker: String,
    name: String,
) -> Result<crate::meeting::voice_types::VoiceSampleCheck, String> {
    tokio::task::spawn_blocking(move || {
        meeting::voices::learn_voice_sample(&app, &id, &speaker, &name)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

/// Undoes the last naming of `speaker` as `name` in meeting `id`: the note
/// and the speakers as they were, and the voice sample it added.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn undo_naming(
    app: AppHandle,
    id: String,
    speaker: String,
    name: String,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || meeting::voices::undo_naming(&app, &id, &speaker, &name))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

/// Speaker `speaker` of meeting `id` is no person (the call's echo, noise):
/// their lines leave the transcript. Returns how many went; `undo_naming`
/// puts them back.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn not_a_speaker(app: AppHandle, id: String, speaker: String) -> Result<u32, String> {
    tokio::task::spawn_blocking(move || meeting::voices::not_a_speaker(&app, &id, &speaker))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

/// Someone who was in meeting `id` but said nothing is added to it by hand,
/// with their addresses when given: in the note's participants and the
/// notes mail, not a speaker (`meeting/present.rs`).
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn add_meeting_person(
    app: AppHandle,
    id: String,
    name: String,
    emails: Vec<String>,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || meeting::present::add(&app, &id, &name, emails))
        .await
        .map_err(|e| e.to_string())?
        .map(|_| ())
        .map_err(|e| format!("{e:#}"))
}

/// Takes someone added by hand out of meeting `id` again.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn remove_meeting_person(app: AppHandle, id: String, name: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || meeting::present::remove(&app, &id, &name))
        .await
        .map_err(|e| e.to_string())?
        .map(|_| ())
        .map_err(|e| format!("{e:#}"))
}

/// Meeting `id`'s invitees who are neither a speaker nor added yet, to
/// suggest when adding someone.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn meeting_invited(app: AppHandle, id: String) -> Vec<meeting::present::Invited> {
    meeting::present::invited(&app, &id)
}

/// A person's email addresses (empty when Sokki knows none).
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn person_emails(app: AppHandle, name: String) -> Vec<String> {
    meeting::voices::emails(&app, &name)
}

/// Sets a person's email addresses.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn set_person_emails(app: AppHandle, name: String, emails: Vec<String>) -> Result<(), String> {
    meeting::voices::set_emails(&app, &name, emails).map_err(|e| format!("{e:#}"))
}

/// Whether `name` is opted out of receiving meeting summaries by mail.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn person_mail_opt_out(app: AppHandle, name: String) -> bool {
    meeting::voices::mail_opt_out(&app, &name)
}

/// Sets whether `name` is opted out of receiving meeting summaries by mail.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn set_person_mail_opt_out(app: AppHandle, name: String, no_mail: bool) -> Result<(), String> {
    meeting::voices::set_mail_opt_out(&app, &name, no_mail).map_err(|e| format!("{e:#}"))
}

/// A person's tags (automatic, their own, their domain's).
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn person_tags(
    app: AppHandle,
    name: String,
) -> Vec<crate::meeting::voice_types::PersonTagInfo> {
    meeting::people_tags::person(&app, &name)
}

/// Every tag in use, most used first.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn known_tags(app: AppHandle) -> Vec<crate::meeting::voice_types::KnownTag> {
    meeting::people_tags::known(&app)
}

/// Sets the tags the user gave a person; asks about their domain for a new one.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn set_person_tags(
    app: AppHandle,
    name: String,
    tags: Vec<String>,
) -> Result<crate::meeting::voice_types::TagChange, String> {
    meeting::people_tags::set_person_tags(&app, &name, tags).map_err(|e| format!("{e:#}"))
}

/// The answer to "`tag` for everyone @`domain`?".
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn answer_domain_tag(
    app: AppHandle,
    domain: String,
    tag: String,
    yes: bool,
) -> Result<(), String> {
    meeting::people_tags::answer_domain(&app, &domain, &tag, yes).map_err(|e| format!("{e:#}"))
}

/// Takes a tag off a whole domain.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn remove_domain_tag(app: AppHandle, domain: String, tag: String) -> Result<(), String> {
    meeting::people_tags::remove_domain_tag(&app, &domain, &tag).map_err(|e| format!("{e:#}"))
}

/// A few seconds of a speaker, as a WAV data URL.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn speaker_clip(
    app: AppHandle,
    id: String,
    speaker: String,
    start_s: Option<f64>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        meeting::voices::clip(&app, &id, &speaker, start_s)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

/// The meeting from `start_s` to `end_s`, all tracks mixed, as a WAV data
/// URL ("listen" on a summary point's quote).
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn meeting_clip(
    app: AppHandle,
    id: String,
    start_s: f64,
    end_s: f64,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || meeting::voices::span(&app, &id, start_s, end_s))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

// ------------------------------------------------------------ other OSes

#[cfg(not(meetings))]
const UNAVAILABLE: &str = "Meeting notes are only available on macOS.";

// Mail, Gmail, Google Calendar, auto-start and people are macOS-only for
// now: these answer "unavailable" (or nothing) so the frontend's calls
// still resolve.

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn meeting_mail_preview() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn meeting_mail_send() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn meeting_mail_send_to() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn meeting_mail_hold() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn mail_setup() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn gmail_connect() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn gmail_disconnect() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn google_calendar_connect() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn google_calendar_disconnect() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn mail_objection_add() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn mail_objection_remove() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn add_meeting_person() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn remove_meeting_person() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn mail_objections() -> Vec<String> {
    Vec::new()
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn auto_meeting_recent() -> Vec<String> {
    Vec::new()
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn meeting_invited() -> Vec<String> {
    Vec::new()
}

#[cfg(not(meetings))]
#[derive(serde::Serialize, specta::Type)]
pub struct GmailStatus {
    pub available: bool,
    pub connected: Option<String>,
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn gmail_status() -> GmailStatus {
    GmailStatus {
        available: false,
        connected: None,
    }
}

#[cfg(not(meetings))]
#[derive(serde::Serialize, specta::Type)]
pub struct GoogleCalendarStatus {
    pub available: bool,
    pub accounts: Vec<String>,
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn google_calendar_status() -> GoogleCalendarStatus {
    GoogleCalendarStatus {
        available: false,
        accounts: Vec::new(),
    }
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn start_meeting_recording() -> Result<String, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn stop_meeting_recording() -> Result<String, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn open_meeting_from_pill() {}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn is_meeting_recording() -> bool {
    false
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn switch_meeting_microphone(_name: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn list_meetings() -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

#[cfg(not(meetings))]
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct PairedPhone {
    pub id: String,
    pub name: String,
    pub paired_at: String,
}

#[cfg(not(meetings))]
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct PhoneLinkInfo {
    pub enabled: bool,
    pub running: bool,
    pub ticket: String,
    pub qr_svg: String,
    pub code: String,
    pub phones: Vec<PairedPhone>,
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn get_phone_link_info() -> Result<PhoneLinkInfo, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn renew_phone_link_code() -> Result<String, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn remove_paired_phone(_id: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn get_meeting_note(_id: String) -> Result<MeetingNoteParts, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn get_meeting_notes(_id: String) -> String {
    String::new()
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn set_meeting_notes(_id: String, _text: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn new_note() -> Result<String, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn start_meeting_from_note(_id: String) -> Result<String, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn save_meeting_page(_id: String, _path: String, _date: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn open_meeting_note(_id: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn reprocess_meeting(_id: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn rewrite_meeting_summary(_id: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn restore_meeting_summary(_id: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn summarize_meeting(_id: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn summarize_meeting_with(_id: String, _provider: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn set_meeting_title(_id: String, _title: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn delete_meeting(_id: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn set_meeting_settings(app: AppHandle, settings: MeetingSettings) -> Result<(), String> {
    let mut all = crate::settings::get_settings(&app);
    all.meetings = settings;
    crate::settings::write_settings(&app, all);
    Ok(())
}

#[cfg(not(meetings))]
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct LlmStatus {
    pub state: String,
    pub detail: String,
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn meeting_llm_status(probe: bool) -> Result<LlmStatus, String> {
    let _ = probe;
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn start_ollama() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn pull_meeting_llm() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn summary_model_setup() -> Result<SummarySetup, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn start_sample_meeting() -> Result<String, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn stop_sample_meeting() -> Result<(), String> {
    Ok(())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn meeting_live_transcript(id: String) -> Vec<LiveLine> {
    let _ = id;
    Vec::new()
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn meeting_word_places(_id: String, _word: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn fix_meeting_word() -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn undo_fix_meeting_word(_undo: u32) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn rename_meeting_speaker(
    _id: String,
    _from: String,
    _to: String,
    _remember: bool,
) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn list_voice_profiles() -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn delete_voice_profile(_name: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn list_voices() -> Result<crate::meeting::voice_types::VoicesPage, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn meeting_speaker_proposals(
    _id: String,
) -> Result<Vec<crate::meeting::voice_types::SpeakerProposal>, String> {
    Ok(Vec::new())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn meeting_voice_offer(_id: String) -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn voice_offer_done(_id: String) -> Result<(), String> {
    Ok(())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn name_voice(
    _members: Vec<crate::meeting::voice_types::VoiceMember>,
    _name: String,
    _emails: Vec<String>,
    _consent: bool,
) -> Result<u32, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn learn_voice_sample(
    _id: String,
    _speaker: String,
    _name: String,
) -> Result<crate::meeting::voice_types::VoiceSampleCheck, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn undo_naming(_id: String, _speaker: String, _name: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn not_a_speaker(_id: String, _speaker: String) -> Result<u32, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn person_emails(_name: String) -> Vec<String> {
    Vec::new()
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn set_person_emails(_name: String, _emails: Vec<String>) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn person_mail_opt_out(_name: String) -> bool {
    false
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn person_tags(_name: String) -> Vec<crate::meeting::voice_types::PersonTagInfo> {
    Vec::new()
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn known_tags() -> Vec<crate::meeting::voice_types::KnownTag> {
    Vec::new()
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn set_person_tags(
    _name: String,
    _tags: Vec<String>,
) -> Result<crate::meeting::voice_types::TagChange, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn answer_domain_tag(_domain: String, _tag: String, _yes: bool) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn remove_domain_tag(_domain: String, _tag: String) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn set_person_mail_opt_out(_name: String, _no_mail: bool) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn meeting_clip(_id: String, _start_s: f64, _end_s: f64) -> Result<String, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn speaker_clip(
    _id: String,
    _speaker: String,
    _start_s: Option<f64>,
) -> Result<String, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(all(test, meetings))]
mod tests {
    use super::obsidian_url;

    #[test]
    fn obsidian_url_only_inside_a_vault() {
        let vault = std::env::temp_dir().join(format!("hm-vault-{}", std::process::id()));
        std::fs::create_dir_all(vault.join(".obsidian")).unwrap();
        std::fs::create_dir_all(vault.join("Meetings")).unwrap();
        let note = vault.join("Meetings/2026-11-17 1000 Kick-off ä.md");
        let url = obsidian_url(&note).unwrap();
        assert!(url.starts_with("obsidian://open?path=/"));
        assert!(url.contains("Kick-off%20%C3%A4.md"));
        assert!(obsidian_url(&std::env::temp_dir().join("x.md")).is_none());
    }
}

/// Whether `code` is a valid supporter code (a supporter licence, from €15), so the
/// settings can unlock the Sokki line's switch. Processing checks the
/// stored code again on its own.
#[tauri::command]
#[specta::specta]
pub fn is_supporter_code(code: String) -> bool {
    sokki_engine::supporter::verify(&code).is_some()
}

/// Where "Join us on Slack" leads. With a Community or Patron code in the
/// settings: Sokki Slack's join link, which sokki.org hands out only for such
/// a code (the link is never in the app). Otherwise `Err("not_community")`,
/// and the sidebar opens the sponsor page instead.
#[tauri::command]
#[specta::specta]
pub async fn supporter_slack_url(app: AppHandle) -> Result<String, String> {
    let code = crate::settings::get_settings(&app).meetings.supporter_code;
    let ok = sokki_engine::supporter::verify(&code).is_some_and(|s| s.is_community());
    if !ok {
        return Err("not_community".into());
    }
    let res = reqwest::Client::new()
        .post("https://sokki.org/api/supporter/slack")
        .json(&serde_json::json!({ "code": code }))
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !res.status().is_success() {
        log::warn!("Slack link: sokki.org answered {}", res.status());
        return Err(format!("status {}", res.status().as_u16()));
    }
    let body: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;
    body["url"]
        .as_str()
        .filter(|u| u.starts_with("https://"))
        .map(str::to_owned)
        .ok_or_else(|| "no url".into())
}

/// Sokki's own line for the meeting chat, German or English (`german`):
/// what the settings show when the user wrote none
/// (`meeting/chat_notice.rs`).
#[tauri::command]
#[specta::specta]
pub fn chat_notice_default_line(german: bool) -> String {
    crate::meeting::chat_notice::texts(if german { "de" } else { "en" })
        .notice
        .to_string()
}

/// The Sokki line as it will stand under the next summary, for the
/// settings preview: German or English (`german`), and without "local,
/// free" when a cloud model writes the summary.
#[tauri::command]
#[specta::specta]
pub fn sokki_line(app: AppHandle, german: bool) -> String {
    let settings = crate::meeting::process::engine_settings(&crate::settings::get_settings(&app));
    let language = if german {
        meeting_core::lang::Language::German
    } else {
        meeting_core::lang::Language::English
    };
    meeting_core::note::sokki_line(language, settings.note_options().cloud_summary).to_string()
}

// ------------------------------------------------------------------ Slack

/// Slack's state for Settings › Meetings (`meeting/slack.rs`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct SlackStatus {
    /// Slack is set up in this build (the Slack app's client id is in).
    pub available: bool,
    pub connected: bool,
    /// The workspace's name, when connected.
    pub team: Option<String>,
}

#[cfg(not(meetings))]
const NO_SLACK: SlackStatus = SlackStatus {
    available: false,
    connected: false,
    team: None,
};

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn slack_status() -> SlackStatus {
    NO_SLACK
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn slack_connect() -> Result<SlackStatus, String> {
    Err(UNAVAILABLE.to_string())
}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub fn slack_cancel_connect() {}

#[cfg(not(meetings))]
#[tauri::command]
#[specta::specta]
pub async fn slack_disconnect() -> Result<SlackStatus, String> {
    Ok(NO_SLACK)
}

/// Whether Slack is connected, for Settings › Meetings.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn slack_status(app: AppHandle) -> meeting::slack::SlackStatus {
    meeting::slack::status(&app)
}

/// Signs in with Slack in the browser; returns once the person allowed it
/// (or after five minutes, or when cancelled).
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn slack_connect(app: AppHandle) -> Result<meeting::slack::SlackStatus, String> {
    tokio::task::spawn_blocking(move || meeting::slack::connect(&app).map_err(|e| format!("{e:#}")))
        .await
        .map_err(|e| e.to_string())?
}

/// Stops a running Slack sign-in.
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub fn slack_cancel_connect(app: AppHandle) {
    meeting::slack::cancel_connect(&app);
}

/// Forgets the Slack sign-in (and revokes it at Slack).
#[cfg(meetings)]
#[tauri::command]
#[specta::specta]
pub async fn slack_disconnect(app: AppHandle) -> Result<meeting::slack::SlackStatus, String> {
    tokio::task::spawn_blocking(move || meeting::slack::disconnect(&app))
        .await
        .map_err(|e| e.to_string())
}

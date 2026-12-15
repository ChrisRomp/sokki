//! The reminder three minutes before a calendar meeting (design 1N, Robin
//! 2026-11-29): a compact row per meeting, top right, with the Sokki mark,
//! time and title, a gear, and one button. With a call link the button names
//! the service ("Zoom", "Meet", "Teams"); one click starts the recording and
//! opens the call. Without one (in person) it says "Record". Robin: "Immer
//! direkt das Meeting recorden. Wer das nicht will, kann es dann ja
//! schließen." So the click is the consent; closing or ignoring the row
//! records nothing.
//!
//! Which events are due is `meeting_mail::reminder::due`. Here: a watcher
//! that reads the calendar every few seconds (only with calendar access the
//! person already gave; it never asks), the window (page
//! `src/meeting-prompt/`, `kind=reminder`) and the clicks.
//!
//! Call detection stays the base and needs no calendar: when a call app
//! takes the microphone, the rows go ([`call_started`]); a recording started
//! here means detection doesn't ask again (`detect.rs`).
//!
//! Test mode: `SOKKI_TEST_REMINDER=<join|record|join_screen|record_screen|close|settings|key>` with
//! `SOKKI_TEST_CALENDAR` clicks that in the first row once it shows (`key`
//! presses the meeting key through the shortcut's own handler instead);
//! `SOKKI_TEST_MEETING_KEY=1` presses the key twice with no row up; the
//! window is built hidden and the link is logged, not opened
//! (`scripts/test-meeting-reminder.sh`; `SOKKI_TEST_OPEN_LINK=1` opens it,
//! for the night run's front-app check).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use meeting_mail::reminder::{due_with_lead, Place, Reminder};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use super::calendar::{self, CalendarAccess};
use super::MeetingManager;

const LABEL: &str = "meeting_reminder";
/// The row's width; the window adds room for the X over the corner and the
/// shadow.
const ROW_WIDTH: f64 = 460.0;
const ROW_HEIGHT: f64 = 56.0;
const ROW_GAP: f64 = 8.0;
const MARGIN: f64 = 14.0;
/// Room below the last row for the screen half's hint ("Mit Bildschirm
/// beitreten"); above it would cover the menu bar.
const HINT_ROOM: f64 = 24.0;
const TICK: Duration = Duration::from_secs(5);

#[derive(Default)]
struct State {
    /// Rows on screen, as last drawn.
    shown: Vec<Reminder>,
    /// Shown once, closed, joined or recorded: key → the event's end, so
    /// the set only holds events that haven't ended. A row comes once per
    /// event (Robin 2026-12-08: "If a meeting has been shown like this,
    /// don't show it again"); kept on disk ([`DONE_FILE`]) so a restart,
    /// such as an update, doesn't bring it back.
    done: HashMap<String, f64>,
}

const DONE_FILE: &str = "meeting_reminders_done.json";

fn done_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join(DONE_FILE))
}

/// Reads what was shown or done before the last start.
fn load_done(app: &AppHandle) {
    let Some(done) = done_path(app)
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<HashMap<String, f64>>(&b).ok())
    else {
        return;
    };
    let now = now_s();
    with_state(|s| {
        s.done
            .extend(done.into_iter().filter(|(_, end)| *end > now))
    });
}

fn save_done(app: &AppHandle) {
    let Some(path) = done_path(app) else { return };
    let done = with_state(|s| s.done.clone());
    match serde_json::to_vec(&done) {
        Ok(b) => {
            if let Err(e) = std::fs::write(&path, b) {
                log::warn!("Meeting reminder: can't save what was shown: {e}");
            }
        }
        Err(e) => log::warn!("Meeting reminder: can't save what was shown: {e}"),
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// The recording the last "join" started, so call detection can treat it as
/// its own when the call app takes the microphone: the "call ended" question
/// then comes as for a recording started from the call prompt.
static JOINED: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// Whether `meeting_id` was started by "join" in the last ten minutes (a
/// call app takes a while to open). Asked once by `detect.rs`.
pub fn take_joined(meeting_id: &str) -> bool {
    let mut j = JOINED.lock().unwrap_or_else(|e| e.into_inner());
    match j.take() {
        Some((id, at)) if id == meeting_id && at.elapsed() < Duration::from_secs(600) => true,
        other => {
            *j = other;
            false
        }
    }
}

fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(State::default))
}

pub(crate) fn now_s() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// Starts the watcher. It checks the setting and the calendar access on
/// every tick, so turning the switch on or off needs no restart.
pub fn spawn(app: &AppHandle) {
    log::info!("Meeting reminder: watcher started");
    load_done(app);
    let app = app.clone();
    std::thread::Builder::new()
        .name("meeting-reminder".into())
        .spawn({
            let app = app.clone();
            move || {
                test_meeting_before(&app);
                test_meeting_key(&app);
                loop {
                    tick(&app);
                    std::thread::sleep(TICK);
                }
            }
        })
        .ok();
    #[cfg(meetings)]
    std::thread::Builder::new()
        .name("meeting-reminder-pointer".into())
        .spawn(move || track_pointer(&app))
        .ok();
}

/// The row and the button the page was last told the mouse is on.
#[cfg(meetings)]
static HOVER_ROW: Mutex<Option<usize>> = Mutex::new(None);
#[cfg(meetings)]
static HOVER_BUTTON: Mutex<Option<usize>> = Mutex::new(None);

/// While rows show, about 30 times a second: which row the mouse is on
/// (`meeting-reminder-hover`, the page shows that row's X) and the pointing
/// hand over a button. The window is never key, so its page gets no mouse
/// moves and CSS `:hover` and `cursor` don't work while another app is in
/// front (Robin 2026-12-01: "I have to click on the notification first, and
/// then the x appears on hover"; `crate::pointer`). Where the rows and
/// buttons are, the page sends (`crate::pointer::pointer_areas`).
#[cfg(meetings)]
fn track_pointer(app: &AppHandle) {
    static POINTER: Mutex<crate::pointer::Tracker> = Mutex::new(crate::pointer::Tracker::new());
    let mut active = false;
    loop {
        std::thread::sleep(Duration::from_millis(33));
        let any = with_state(|s| !s.shown.is_empty());
        // One more pass after the rows went, to drop the hand.
        if !any && !active {
            continue;
        }
        active = any;
        let h = app.clone();
        let _ = app.run_on_main_thread(move || {
            let (button, row) = h
                .get_webview_window(LABEL)
                .and_then(|w| match test_pointer() {
                    // Test mode: a made-up mouse in the hidden window.
                    Some(p) => Some(p),
                    None => w
                        .is_visible()
                        .unwrap_or(false)
                        .then(|| crate::pointer::mouse_in_page(&w))
                        .flatten(),
                })
                .map(|p| crate::pointer::areas(LABEL).hit(p))
                .unwrap_or((None, None));
            let hand = button.is_some();
            if let Ok(mut pointer) = POINTER.lock() {
                pointer.update("meeting reminder", hand);
            }
            let mut last_button = HOVER_BUTTON.lock().unwrap_or_else(|e| e.into_inner());
            if *last_button != button {
                *last_button = button;
                let _ = h.emit_to(LABEL, crate::pointer::BUTTON_EVENT, button);
                if test_pointer().is_some() {
                    log::info!("Test mode: reminder mouse on button {button:?}");
                }
            }
            let mut last = HOVER_ROW.lock().unwrap_or_else(|e| e.into_inner());
            if *last != row {
                *last = row;
                let _ = h.emit_to(LABEL, "meeting-reminder-hover", row);
                if test_pointer().is_some() {
                    log::info!("Test mode: reminder mouse on row {row:?}, hand: {hand}");
                }
            }
        });
    }
}

/// Test mode: `SOKKI_TEST_POINTER="x,y"` puts the mouse there in the
/// reminder's page (CSS pixels from its top left), so the X and the hand can
/// be tested in the background (`scripts/test-meeting-reminder.sh`).
#[cfg(meetings)]
fn test_pointer() -> Option<(f64, f64)> {
    if !crate::test_mic::active() {
        return None;
    }
    let v = std::env::var("SOKKI_TEST_POINTER").ok()?;
    let (x, y) = v.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// A new page (or none): it knows of no row under the mouse yet, and its
/// rows aren't known until it sends them.
fn reset_pointer() {
    crate::pointer::forget_areas(LABEL);
    #[cfg(meetings)]
    {
        *HOVER_ROW.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *HOVER_BUTTON.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Why the watcher shows nothing, or "watching": logged when it changes,
/// so a reminder that never came can be traced in the log (2026-11-30: none
/// came for a day and the log said nothing).
static WHY: Mutex<String> = Mutex::new(String::new());

fn note(why: &str) {
    let mut last = WHY.lock().unwrap_or_else(|e| e.into_inner());
    if *last != why {
        log::info!("Meeting reminder: {why}");
        *last = why.to_string();
    }
}

/// The lead in seconds: one the settings offer, else the default (a hand-
/// edited settings file can say anything).
pub fn lead_s(setting: u32) -> f64 {
    let s = f64::from(setting);
    if meeting_mail::reminder::LEADS_S.contains(&s) {
        s
    } else {
        meeting_mail::reminder::LEAD_S
    }
}

/// Rows that should be on screen now.
fn wanted(app: &AppHandle) -> Vec<Reminder> {
    let meetings = crate::settings::get_settings(app).meetings;
    let lead = lead_s(meetings.reminder_lead_s);
    if !meetings.reminders_enabled {
        note("off (switched off in the settings)");
        return Vec::new();
    }
    let access = calendar::access();
    if access != CalendarAccess::Allowed {
        note(&format!("idle, no calendar access ({access:?})"));
        return Vec::new();
    }
    let now = now_s();
    let events = match calendar::fetch(now - 6.0 * 3600.0, now + lead + 10.0) {
        Ok(events) => events,
        Err(_) => {
            // `calendar::fetch` logged the error itself.
            note("idle, the calendar can't be read");
            return Vec::new();
        }
    };
    let rows = due_with_lead(&events, now, lead);
    // Also while a meeting records: back-to-back meetings (Robin
    // 2026-12-07: "Ich krieg keinen neuen ‚Meeting startet' reminder
    // angezeigt"). Until then the rows stayed away during a recording and
    // were marked done, so they didn't come back after it either. The row
    // looks as always ("sonst ist man eher verwirrt"); its click ends the
    // running recording first (`act`).
    note("watching the calendar");
    with_state(|s| {
        s.done.retain(|_, end| *end > now);
        // A row on screen stays until it's closed, used or over; once gone
        // it doesn't come back.
        rows.into_iter()
            .filter(|r| !s.done.contains_key(&r.key) || s.shown.iter().any(|x| x.key == r.key))
            .collect()
    })
}

/// Draws what's due, when it changed. A row that is no longer due stays
/// while the mouse is on the rows, and goes on the next tick after it left
/// (Robin 2026-11-30: "Hovering on disappearing boxes should always freeze
/// the timer").
fn tick(app: &AppHandle) {
    let rows = wanted(app);
    // Asked outside the lock: the answer comes from the main thread.
    let drops = with_state(|s| s.shown.iter().any(|a| !rows.iter().any(|b| b.key == a.key)));
    let held = drops && mouse_on_rows(app) == Some(true);
    let changed = with_state(|s| {
        let same =
            s.shown.len() == rows.len() && s.shown.iter().zip(&rows).all(|(a, b)| a.key == b.key);
        if same {
            return false;
        }
        if held {
            log::info!("Meeting reminder: held under the mouse");
            return false;
        }
        s.shown = rows.clone();
        true
    });
    if !changed {
        return;
    }
    if rows.is_empty() {
        destroy(app);
        log::info!("Meeting reminder: gone");
        return;
    }
    if show(app, &rows) {
        with_state(|s| {
            for r in &rows {
                s.done.insert(r.key.clone(), r.end);
            }
        });
        save_done(app);
        log::info!(
            "Meeting reminder shown: {} row(s): {}",
            rows.len(),
            rows.iter()
                .map(|r| r.service.as_deref().unwrap_or("in person"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        if crate::test_mic::active() {
            test_click(app, &rows[0]);
        }
    } else {
        // Not drawn: try again on the next tick instead of never.
        with_state(|s| s.shown.clear());
    }
}

/// Whether the mouse is on the reminder window, asked on the main thread
/// (the window is never key, so its page gets no mouse moves;
/// `crate::pointer`). `None`: can't tell.
fn mouse_on_rows(app: &AppHandle) -> Option<bool> {
    #[cfg(meetings)]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        let h = app.clone();
        app.run_on_main_thread(move || {
            let on = h
                .get_webview_window(LABEL)
                .filter(|w| w.is_visible().unwrap_or(false))
                .and_then(|w| {
                    let (x, y) = crate::pointer::mouse_in_page(&w)?;
                    let scale = w.scale_factor().ok()?;
                    let size = w.inner_size().ok()?.to_logical::<f64>(scale);
                    Some((0.0..size.width).contains(&x) && (0.0..size.height).contains(&y))
                });
            let _ = tx.send(on);
        })
        .ok()?;
        rx.recv_timeout(Duration::from_secs(1)).ok().flatten()
    }
    #[cfg(not(meetings))]
    {
        let _ = app;
        None
    }
}

/// A call app took the microphone: the person is in a call, the rows go.
/// From call detection (`detect.rs`).
pub fn call_started(app: &AppHandle) {
    let had = with_state(|s| {
        let had = !s.shown.is_empty();
        for r in s.shown.drain(..) {
            s.done.insert(r.key, r.end);
        }
        had
    });
    if had {
        destroy(app);
        log::info!("Meeting reminder: a call started, gone");
    }
}

/// One row's click: "join", "record", "join_screen", "record_screen",
/// "close" or "settings". The `_screen` ones (the screen half of the
/// button, canvas 1U) also record the screen ("Meeting with screen",
/// `crate::video`); without Screen Recording permission the meeting is
/// still recorded, without the screen, as from the call prompt.
pub fn act(app: &AppHandle, key: &str, action: &str) -> Result<(), String> {
    let begun = Instant::now();
    let row = with_state(|s| s.shown.iter().find(|r| r.key == key).cloned())
        .ok_or_else(|| "this reminder is gone".to_string())?;
    let forget = |keys: Vec<(String, f64)>| {
        with_state(|s| {
            for (k, end) in keys {
                s.shown.retain(|r| r.key != k);
                s.done.insert(k, end);
            }
        })
    };
    match action {
        "close" => {
            forget(vec![(row.key.clone(), row.end)]);
            log::info!("Meeting reminder closed");
        }
        "settings" => {
            // The gear closes every row and opens the switch in Settings.
            let all = with_state(|s| s.shown.iter().map(|r| (r.key.clone(), r.end)).collect());
            forget(all);
            open_settings(app);
            log::info!("Meeting reminder: settings opened");
        }
        "join" | "record" | "join_screen" | "record_screen" => {
            forget(vec![(row.key.clone(), row.end)]);
            let screen = action.ends_with("_screen");
            #[cfg(not(target_os = "macos"))]
            let _ = screen;
            let join = action.starts_with("join");
            // Back-to-back: the meeting before still records. It ends and
            // becomes its note, as after "Beenden"; the next one records
            // from here as its own meeting (Robin 2026-12-07).
            let running = app
                .state::<Arc<MeetingManager>>()
                .active_id()
                // The sample meeting goes by itself in `start_meeting`.
                .filter(|id| super::sample::active_id().as_deref() != Some(id.as_str()));
            if let Some(running) = running {
                match super::stop_meeting(app) {
                    Ok(_) => log::info!(
                        "Meeting reminder: {action} ended the running recording {running} first"
                    ),
                    Err(e) => log::warn!(
                        "Meeting reminder: ending the running recording {running} failed: {e}"
                    ),
                }
            }
            // Recording first (instant), then the call opens and stays in front
            // (`join_front`).
            let source =
                service_of(&row).map(|s| meeting_mail::reminder::source_app(s).to_string());
            // The meeting records even if the screen can't
            // (`video::add_to_meeting` says why).
            let started = if screen {
                crate::video::start(app, source)
            } else {
                super::start_meeting(app, source)
            };
            match &started {
                Ok(id) => {
                    log::info!(
                        "Meeting reminder: {action} ({}) → recording {id} in {} ms",
                        row.service.as_deref().unwrap_or("in person"),
                        begun.elapsed().as_millis()
                    );
                    carry_event(app, id, &row);
                    if join {
                        *JOINED.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some((id.clone(), Instant::now()));
                    }
                }
                Err(e) => log::warn!("Meeting reminder: recording didn't start: {e}"),
            }
            if join {
                if let Some(link) = &row.link {
                    open_link(app, link);
                }
            }
            started?;
        }
        other => return Err(format!("unknown reminder action {other}")),
    }
    redraw(app);
    Ok(())
}

/// The meeting key (⌥M) while a reminder is on screen: the first row's
/// button, as if clicked (norm D4, Robin 2026-11-30). False without a row;
/// the key then does what it always does. The click runs on its own thread,
/// as the window is rebuilt on the main thread.
pub fn answer_by_key(app: &AppHandle) -> bool {
    let Some(row) = with_state(|s| s.shown.first().cloned()) else {
        return false;
    };
    let action = if row.service.is_some() {
        "join"
    } else {
        "record"
    };
    log::info!("Meeting reminder answered with the meeting key: {action}");
    let handle = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = act(&handle, &row.key, action) {
            log::warn!("Meeting reminder: the meeting key's {action} failed: {e}");
        }
    });
    true
}

/// Brings Sokki forward on Meetings › Settings at the call question's
/// switch ("Offer to record calls"), from that row's gear.
pub fn open_call_settings(app: &AppHandle) {
    open_settings_at(app, "calls");
}

/// Brings Sokki forward on Meetings › Settings at the chat notice choice,
/// from the chat row's gear (`super::chat_notice`).
pub fn open_chat_settings(app: &AppHandle) {
    open_settings_at(app, "chat");
}

/// The recording started from a row belongs to that row's event: it gets
/// the event's title at once and keeps the event, so its guests are known
/// while it records. Without this the event was matched only by time, which
/// a recording started three minutes early doesn't overlap: the list said
/// "Google Meet, 09:57" and named no guests until the meeting was processed.
fn carry_event(app: &AppHandle, id: &str, row: &Reminder) {
    let store = app.state::<Arc<super::store::MeetingStore>>();
    let guests = super::voices::keep_event(&store, id, &row.event);
    let mut titled = false;
    let _ = store.update(id, |r| {
        titled = super::title::set_provisional(r, &row.event.title)
    });
    super::emit_changed(app, id);
    log::info!(
        "Meeting reminder: recording {id} carries its event ({guests} guest(s), title {})",
        if titled { "set" } else { "not set" }
    );
}

fn service_of(row: &Reminder) -> Option<meeting_mail::calendar::Service> {
    row.link
        .as_deref()
        .and_then(meeting_mail::calendar::link_service)
}

/// After a click: the rows left, or nothing.
fn redraw(app: &AppHandle) {
    let rows = with_state(|s| s.shown.clone());
    if rows.is_empty() {
        destroy(app);
        log::info!("Meeting reminder: gone");
    } else {
        show(app, &rows);
    }
}

fn open_link(app: &AppHandle, link: &str) {
    // The night run (`scripts/night/test-popup-focus.sh`) opens it for real
    // with SOKKI_TEST_OPEN_LINK, to see what ends up in front.
    if crate::test_mic::active() && std::env::var_os("SOKKI_TEST_OPEN_LINK").is_none() {
        log::info!("Test mode: would open the call link ({})", link_host(link));
        return;
    }
    // From inside Sokki, and the call stays in front (not `/usr/bin/open`,
    // after which macOS put Sokki in front; Robin 2026-12-10).
    super::join_front::open(app, link, link_host(link));
}

/// The link's host, for the log (the rest can hold a meeting password).
fn link_host(link: &str) -> &str {
    link.split_once("://")
        .map(|(_, r)| r)
        .unwrap_or(link)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
}

#[derive(Clone, Serialize)]
struct OpenMeetingSettings {
    focus: &'static str,
}

/// Brings Sokki forward on Meetings › Settings at the reminder switch.
fn open_settings(app: &AppHandle) {
    open_settings_at(app, "reminders");
}

/// `focus`: "reminders" or "calls", the switch the page marks.
fn open_settings_at(app: &AppHandle, focus: &'static str) {
    let _ = app.emit_to(
        "main",
        "open-meeting-settings",
        OpenMeetingSettings { focus },
    );
    if crate::test_mic::active() {
        return;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || crate::show_main_window(&handle));
}

/// Test mode: clicks `SOKKI_TEST_REMINDER` in the first row, a second
/// after it shows, as a person would.
fn test_click(app: &AppHandle, row: &Reminder) {
    let Ok(action) = std::env::var("SOKKI_TEST_REMINDER") else {
        return;
    };
    let (app, key) = (app.clone(), row.key.clone());
    std::thread::spawn(move || {
        // With a made-up mouse, time for the page to send its rows first.
        let wait = if std::env::var_os("SOKKI_TEST_POINTER").is_some() {
            4
        } else {
            1
        };
        std::thread::sleep(Duration::from_secs(wait));
        if action == "key" {
            // The meeting key, through the shortcut's own handler: what ⌥M
            // does with the row up (D4).
            press_meeting_key(&app);
        } else {
            let result = act(&app, &key, &action);
            log::info!("Test mode: reminder {action}: {result:?}");
        }
        if action == "key" || action.starts_with("join") || action.starts_with("record") {
            std::thread::sleep(Duration::from_secs(3));
            let recording = app.state::<Arc<MeetingManager>>().active_id();
            log::info!("Test mode: recording after the reminder: {recording:?}");
            if let Some(id) = &recording {
                let store = app.state::<Arc<super::store::MeetingStore>>();
                let title = store.get(id).and_then(|r| r.title);
                let event = store
                    .audio_dir(id)
                    .join(super::voices::EVENT_FILE)
                    .is_file();
                log::info!("Test mode: recording {id}: title {title:?}, event kept: {event}");
                let _ = super::stop_meeting(&app);
            }
        }
        // Nothing comes back for the same event.
        std::thread::sleep(TICK * 2);
        let back = with_state(|s| s.shown.iter().any(|r| r.key == key));
        log::info!("Test mode: reminder done, back on screen: {back}");
    });
}

/// The meeting key as the global shortcut fires it (`actions.rs`).
fn press_meeting_key(app: &AppHandle) {
    match crate::actions::ACTION_MAP.get("meeting") {
        Some(a) => {
            log::info!("Test mode: the meeting key is pressed");
            a.start(app, "meeting", "test");
            a.stop(app, "meeting", "test");
        }
        None => log::warn!("Test mode: no meeting action"),
    }
}

/// Test mode: `SOKKI_TEST_MEETING_KEY=1` presses the meeting key with no
/// reminder up, twice: it starts a meeting, then stops it, as always.
fn test_meeting_key(app: &AppHandle) {
    if !crate::test_mic::active() || std::env::var_os("SOKKI_TEST_MEETING_KEY").is_none() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));
        let shown = with_state(|s| s.shown.len());
        log::info!("Test mode: meeting key with {shown} reminder row(s) up");
        press_meeting_key(&app);
        std::thread::sleep(Duration::from_secs(3));
        let recording = app.state::<Arc<MeetingManager>>().active_id();
        log::info!("Test mode: recording after the first press: {recording:?}");
        press_meeting_key(&app);
        std::thread::sleep(Duration::from_secs(2));
        let recording = app.state::<Arc<MeetingManager>>().active_id();
        log::info!("Test mode: recording after the second press: {recording:?}");
        log::info!("Test mode: meeting key done");
    });
}

/// Test mode: `SOKKI_TEST_REMINDER_DURING=1` starts a meeting before the
/// first look at the calendar, so the reminder comes while one records
/// (back-to-back meetings, `scripts/test-meeting-reminder.sh during`).
fn test_meeting_before(app: &AppHandle) {
    if !crate::test_mic::active() || std::env::var_os("SOKKI_TEST_REMINDER_DURING").is_none() {
        return;
    }
    // Time for the app to finish starting.
    std::thread::sleep(Duration::from_secs(2));
    match super::start_meeting(app, None) {
        Ok(id) => log::info!("Test mode: meeting {id} records before the reminder"),
        Err(e) => log::warn!("Test mode: the meeting before didn't start: {e}"),
    }
}

/// The page's rows: what it shows, as JSON in the URL.
#[derive(Serialize)]
struct Row<'a> {
    key: &'a str,
    title: &'a str,
    start: f64,
    end: f64,
    service: Option<&'a str>,
    /// Without a call link: what the event offers instead.
    place: Option<&'a Place>,
}

fn show(app: &AppHandle, rows: &[Reminder]) -> bool {
    let data: Vec<Row> = rows
        .iter()
        .map(|r| Row {
            key: &r.key,
            title: &r.title,
            start: r.start,
            end: r.end,
            service: r.service.as_deref(),
            place: r.place.as_ref(),
        })
        .collect();
    let json = serde_json::to_string(&data).unwrap_or_else(|_| "[]".into());
    let url = format!(
        "src/meeting-prompt/index.html?kind=reminder&rows={}&key={}",
        encode(&json),
        encode(&super::prompt::meeting_key(app))
    );
    let n = rows.len() as f64;
    let width = ROW_WIDTH + 2.0 * MARGIN;
    let height = n * ROW_HEIGHT + (n - 1.0) * ROW_GAP + 2.0 * MARGIN + HINT_ROOM;
    // Test mode builds it hidden; with SOKKI_TEST_WINDOW it shows, but far
    // off every screen, fully transparent and letting clicks through, so
    // its page runs as on screen while nothing shows (as the main window,
    // `show_main_window`). SOKKI_TEST_SHOW_WINDOWS shows it, for the night
    // run's real mouse.
    let show_windows = crate::test_mic::show_windows();
    let off_screen = crate::test_mic::window() && !show_windows;
    let visible = !crate::test_mic::active() || off_screen || show_windows;
    destroy(app);
    let gone_by = Instant::now() + Duration::from_secs(2);
    while app.get_webview_window(LABEL).is_some() && Instant::now() < gone_by {
        std::thread::sleep(Duration::from_millis(10));
    }
    let handle = app.clone();
    let (tx, rx) = std::sync::mpsc::channel::<bool>();
    let sent = app.run_on_main_thread(move || {
        let (x, y) = position(&handle, width);
        let built = WebviewWindowBuilder::new(&handle, LABEL, WebviewUrl::App(url.into()))
            .title(crate::brand::app_name())
            .inner_size(width, height)
            .position(x, y)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .skip_taskbar(true)
            .focused(false)
            .accept_first_mouse(true)
            .visible(visible)
            .build();
        match &built {
            Err(e) => log::warn!("Meeting reminder could not be shown: {e}"),
            Ok(w) => {
                // The X (and every button but the gear) leaves the person
                // where they were.
                crate::floating::keep_focus(w);
                if off_screen {
                    crate::floating::park_off_screen(w);
                }
            }
        }
        let _ = tx.send(built.is_ok());
    });
    let shown = sent.is_ok() && rx.recv_timeout(Duration::from_secs(5)).unwrap_or(false);
    if !shown && sent.is_ok() {
        log::warn!("Meeting reminder: the window took over 5 s to build");
    } else if let Err(e) = sent {
        log::warn!("Meeting reminder could not reach the main thread: {e}");
    }
    shown
}

/// Removes the window for good (not `close()`, which the app turns into a
/// hide; see `prompt.rs`).
fn destroy(app: &AppHandle) {
    reset_pointer();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = handle.get_webview_window(LABEL) {
            crate::floating::destroy(&w);
        }
    });
}

/// Top right of the monitor with the cursor, below the menu bar; the row's
/// right edge 16 px from the screen's, where the call prompt sits.
fn position(app: &AppHandle, width: f64) -> (f64, f64) {
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    match monitor {
        Some(m) => {
            let scale = m.scale_factor();
            let pos = m.position().to_logical::<f64>(scale);
            let size = m.size().to_logical::<f64>(scale);
            (
                pos.x + size.width - width - 16.0 + MARGIN,
                pos.y + 40.0 - MARGIN + 8.0,
            )
        }
        None => (1000.0, 40.0),
    }
}

/// Percent-encodes a query value.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::link_host;

    #[test]
    fn the_log_gets_only_the_host() {
        assert_eq!(
            link_host("https://us02web.zoom.us/j/123?pwd=secret"),
            "us02web.zoom.us"
        );
        assert_eq!(
            link_host("https://meet.google.com/abc-defg-hij"),
            "meet.google.com"
        );
    }
}

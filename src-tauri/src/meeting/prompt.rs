//! The small Sokki row that asks when a call starts ("Call in Zoom":
//! Record, with a screen half on macOS; the X is "Not now") or ends ("Call
//! ended": Keep recording / Stop). Top right, above other windows, without
//! taking focus. One form with the calendar reminder (docs/design/
//! meeting-events.md, Robin's picks D1–D5 on 2026-11-30): the Sokki mark and
//! name, a bar that drains to the default answer and stands still under the
//! mouse, and the meeting key (⌥M) answers it. Page: src/meeting-prompt/.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::hover_timer::HoverTimer;

const LABEL: &str = "meeting_prompt";
const AUTO_WIDTH: f64 = 380.0;
/// A 460 px row like the reminder's, with 14 px around it for the X over
/// the corner and the shadow.
const ROW_WIDTH: f64 = 488.0;
const ROW_HEIGHT: f64 = 84.0;
/// Room below the row for the screen half's hint, as in the reminder.
const HINT_ROOM: f64 = 24.0;

struct Pending {
    /// Bumped for every question, so a late click can't answer the next one.
    round: u64,
    answer: Option<String>,
    /// The question on screen, for the meeting key ([`answer_by_key`]).
    kind: Option<Kind>,
    /// Time to the default answer; stands still while the mouse rests on
    /// the row (WCAG 2.2.1, "extend time limits"; norm D3) and goes on with
    /// at least a second when it leaves (`crate::hover_timer`).
    timer: Option<HoverTimer>,
    /// Since when the mouse rests on the row, for the log.
    held_since: Option<Instant>,
    /// Time spent under the mouse so far, for the log.
    held: Duration,
}

static PENDING: Mutex<Pending> = Mutex::new(Pending {
    round: 0,
    answer: None,
    kind: None,
    timer: None,
    held_since: None,
    held: Duration::ZERO,
});
static ANSWERED: Condvar = Condvar::new();

/// The question "record this call?" while it is on screen, for the local
/// API's state (`local_api.rs`).
#[derive(Debug, Clone, PartialEq)]
pub struct Asking {
    pub app: String,
    /// Unix ms.
    pub since_ms: u64,
    /// Unix ms when no answer counts as "no".
    pub expires_ms: u64,
}

static ASKING: Mutex<Option<Asking>> = Mutex::new(None);

/// The record question on screen, if any.
pub fn asking() -> Option<Asking> {
    ASKING.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// What a question is about.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A call started: "not_now", "record" or "record_screen".
    Started { screen: bool },
    /// The call ended: "keep" or "stop".
    Ended,
    /// A meeting started by itself (`super::auto`): one line with the
    /// Auto-Start switch ("off") and an X ("close"). Drawn as its own glass
    /// card with the X outside the corner, like a macOS notification.
    AutoStarted,
    /// Sokki records a call it can write in (`super::chat_notice`): "Du
    /// nimmst auf", one button "Im Zoom-Chat mitteilen" ("post"), the gear
    /// ("settings"), the X ("no"). No answer posts nothing.
    ChatNotice,
    /// Something Sokki did by itself failed and one click fixes it
    /// (`crate::fix`, docs/design/fix-in-place.md): "Notizen nicht
    /// gesendet", one button ("fix"), the X ("close"). No bar: it stays
    /// until answered, the fix came by another way, or an hour passed.
    Fix(FixRow),
}

/// What a fix row is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FixRow {
    /// The notes didn't go out: Gmail's sign-in ran out.
    GmailNotesNotSent,
    /// The huddle notes weren't posted: Slack's sign-in ran out.
    SlackNotPosted,
}

impl FixRow {
    fn what(self) -> &'static str {
        match self {
            Self::GmailNotesNotSent => "gmail_notes",
            Self::SlackNotPosted => "slack_notes",
        }
    }

    pub fn fix(self) -> crate::fix::Fix {
        match self {
            Self::GmailNotesNotSent => crate::fix::Fix::ReconnectGmail,
            Self::SlackNotPosted => crate::fix::Fix::ReconnectSlack,
        }
    }
}

/// How long a fix row stays without an answer. The notice stays after it.
const FIX_ROW_FOR: Duration = Duration::from_secs(3600);

/// A fix row is up or waiting to come up: a second failure doesn't add one.
static FIX_ROW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Shows the fix row top right, also with Sokki's window closed (Robin,
/// 2026-12-14: "open a popup and pull the user's attentions to this"), and
/// runs the fix on its button. Never pushes away a question that is up (a
/// call starting): waits for it, up to 10 minutes. Blocks: call it on its
/// own thread.
pub fn ask_fix(app: &AppHandle, row: FixRow) {
    use std::sync::atomic::Ordering;
    if FIX_ROW.swap(true, Ordering::SeqCst) {
        return;
    }
    let free_by = Instant::now() + Duration::from_secs(600);
    while PENDING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .kind
        .is_some()
        && Instant::now() < free_by
    {
        std::thread::sleep(Duration::from_secs(2));
    }
    let shown_at = Instant::now();
    let (shown, answer) = ask_checked(app, Kind::Fix(row), "", FIX_ROW_FOR);
    FIX_ROW.store(false, Ordering::SeqCst);
    if !shown {
        return;
    }
    log::info!(
        "Fix row {:?}: answered {:?} after {:.1} s",
        row,
        answer.as_deref().unwrap_or("nothing"),
        shown_at.elapsed().as_secs_f32()
    );
    if answer.as_deref() == Some("fix") {
        let _ = crate::fix::run(app, &row.fix());
    }
}

/// Takes a fix row off the screen: what it asked for came by another way
/// (the button in the window, in Settings).
pub fn withdraw_fix() {
    let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if matches!(p.kind, Some(Kind::Fix(_))) && p.answer.is_none() {
        log::info!("Fix row withdrawn: fixed elsewhere");
        p.answer = Some("gone".into());
        ANSWERED.notify_all();
    }
}

/// Shows the window and waits for the answer, at most `timeout`. `None`
/// when nobody answered.
pub fn ask(app: &AppHandle, kind: Kind, meeting_app: &str, timeout: Duration) -> Option<String> {
    ask_checked(app, kind, meeting_app, timeout).1
}

/// [`ask`], and whether the window came up. Not shown: no answer, at once.
pub fn ask_checked(
    app: &AppHandle,
    kind: Kind,
    meeting_app: &str,
    timeout: Duration,
) -> (bool, Option<String>) {
    let round = {
        let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        p.round += 1;
        p.answer = None;
        p.kind = None;
        p.timer = None;
        p.held_since = None;
        p.held = Duration::ZERO;
        p.round
    };
    // `secs`: the page drains a bar to the default answer (norm D3).
    let secs = timeout.as_secs();
    let (query, width, height) = match kind {
        // One row like the reminder (norm D1, Robin 2026-11-30), with the
        // meeting key in its button (D4).
        Kind::Started { screen } => (
            format!(
                "kind=started&screen={}&secs={secs}&key={}",
                screen as u8,
                encode(&meeting_key(app))
            ),
            ROW_WIDTH,
            ROW_HEIGHT + HINT_ROOM,
        ),
        // One row like the reminder (canvas Call-Ende-1).
        Kind::Ended => (format!("kind=ended&secs={secs}"), ROW_WIDTH, ROW_HEIGHT),
        // A 345 x 52 card with room for the X over its corner and its shadow.
        Kind::AutoStarted => (format!("kind=auto&secs={secs}"), AUTO_WIDTH, 92.0),
        // One row like "Call beendet" (canvas Chat-Zeile-3, Robin's pick
        // 2026-12-07).
        Kind::ChatNotice => (format!("kind=chat&secs={secs}"), ROW_WIDTH, ROW_HEIGHT),
        // One row like "Call beendet", without a bar (canvas
        // "Offen · Abmeldung beheben", A).
        Kind::Fix(row) => (
            format!("kind=fix&what={}&secs=0", row.what()),
            ROW_WIDTH,
            ROW_HEIGHT,
        ),
    };
    let url = format!(
        "src/meeting-prompt/index.html?{query}&app={}",
        encode(meeting_app)
    );
    if !show(app, url, width, height) {
        return (false, None);
    }
    {
        let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        if p.round == round {
            p.kind = Some(kind);
            p.timer = Some(HoverTimer::start(timeout, Instant::now()));
        }
    }
    #[cfg(meetings)]
    track_hover(app, round);
    if matches!(kind, Kind::Started { .. }) {
        let now = unix_ms();
        *ASKING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Asking {
            app: meeting_app.to_string(),
            since_ms: now,
            expires_ms: now + timeout.as_millis() as u64,
        });
    }

    let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    while p.round == round && p.answer.is_none() {
        // Under the mouse the time stands still; check again in a second.
        let left = match p.timer {
            Some(t) if t.held() => Duration::from_secs(1),
            Some(t) => t.left(Instant::now()),
            None => Duration::ZERO,
        };
        if left.is_zero() {
            break;
        }
        p = ANSWERED
            .wait_timeout(p, left)
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
    let answer = if p.round == round {
        p.kind = None;
        if p.held > Duration::ZERO {
            log::info!(
                "Meeting prompt: the mouse held it {:.1} s",
                p.held.as_secs_f64()
            );
        }
        p.answer.take()
    } else {
        None
    };
    drop(p);
    if matches!(kind, Kind::Started { .. }) {
        *ASKING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    // "Keep recording": the row says so for a moment before it goes.
    if kind == Kind::Ended && answer.as_deref() == Some("keep") {
        std::thread::sleep(Duration::from_millis(1500));
    }
    hide(app);
    (true, answer)
}

/// Takes the question of `kind` off the screen, if it is the one up and
/// unanswered: it ends as "gone" (the chat question when the recording
/// stopped before a click).
pub fn withdraw(kind: Kind) {
    let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if p.kind == Some(kind) && p.answer.is_none() {
        log::info!("Meeting prompt withdrawn");
        p.answer = Some("gone".into());
        ANSWERED.notify_all();
    }
}

/// The page's answer. "hold" and "release" aren't answers: the mouse came
/// onto the row or left it, and the time to the default answer stands
/// still in between (norm D3).
pub fn answer(value: String) {
    let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    match value.as_str() {
        "hold" => {
            if p.held_since.is_none() {
                p.held_since = Some(Instant::now());
            }
            if let Some(t) = p.timer.as_mut() {
                t.hold(Instant::now());
            }
        }
        "release" => {
            if let Some(since) = p.held_since.take() {
                p.held += since.elapsed();
            }
            if let Some(t) = p.timer.as_mut() {
                t.release(Instant::now());
            }
        }
        _ => p.answer = Some(value),
    }
    ANSWERED.notify_all();
}

/// Whether the mouse is on the window, ten times a second while this
/// question is up. The page can't tell by itself: WKWebView gets no mouse
/// moves in a window that isn't key, and this one never is
/// (docs/research/pill-pointer-2026-11.md). On the row the time to the
/// default answer stands still and the X shows (norm D3). Over a button the
/// pointing hand shows, from the buttons the page sends
/// (`crate::pointer::pointer_areas`); about 30 times a second, as the pills.
#[cfg(meetings)]
fn track_hover(app: &AppHandle, round: u64) {
    use tauri::Emitter;
    static POINTER: Mutex<crate::pointer::Tracker> = Mutex::new(crate::pointer::Tracker::new());
    let handle = app.clone();
    std::thread::spawn(move || {
        let mut over = false;
        let mut button: Option<usize> = None;
        loop {
            std::thread::sleep(Duration::from_millis(33));
            if PENDING.lock().unwrap_or_else(|e| e.into_inner()).round != round {
                break;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            let h = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                let at = h.get_webview_window(LABEL).and_then(|w| {
                    let (x, y) = crate::pointer::mouse_in_page(&w)?;
                    let scale = w.scale_factor().ok()?;
                    let size = w.inner_size().ok()?.to_logical::<f64>(scale);
                    // The row (14 px in, 56 high; the Auto-Start card 9 px
                    // in, 52 high), not the clear margin for the shadow and
                    // the hint below.
                    let inside = x >= 8.0 && y >= 8.0 && x < size.width - 8.0 && y < 72.0;
                    Some((inside, (x, y)))
                });
                let on = at.and_then(|(_, p)| crate::pointer::areas(LABEL).hit(p).0);
                if let Ok(mut pointer) = POINTER.lock() {
                    pointer.update("meeting question", on.is_some());
                }
                let _ = tx.send(at.map(|(inside, _)| (inside, on)));
            });
            let Ok(Some((now, on))) = rx.recv_timeout(Duration::from_secs(1)) else {
                if PENDING.lock().unwrap_or_else(|e| e.into_inner()).round != round {
                    break;
                }
                continue;
            };
            // The button under the mouse lights up (`pointer::BUTTON_EVENT`).
            if on != button {
                button = on;
                let _ = handle.emit_to(LABEL, crate::pointer::BUTTON_EVENT, button);
            }
            if now != over {
                over = now;
                {
                    let p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
                    if p.round != round {
                        break;
                    }
                }
                answer(if over { "hold" } else { "release" }.into());
                let _ = handle.emit_to(LABEL, "meeting-prompt-hover", over);
            }
        }
        // The question is gone: drop the hand if it showed.
        let _ = handle.run_on_main_thread(|| {
            if let Ok(mut pointer) = POINTER.lock() {
                pointer.update("meeting question", false);
            }
        });
    });
}

/// The meeting key (⌥M) while a question is on screen: it answers the
/// question instead of starting or stopping a meeting by itself (norm D4,
/// Robin 2026-11-30). "Call in Zoom" → "record", "Call ended" → "stop"
/// (what the key does during a recording anyway). False: no such question,
/// the key does what it always does.
pub fn answer_by_key() -> bool {
    let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if p.answer.is_some() {
        return false;
    }
    let value = match p.kind {
        Some(Kind::Started { .. }) => "record",
        Some(Kind::Ended) => "stop",
        _ => return false,
    };
    log::info!("Meeting prompt answered with the meeting key: {value}");
    p.answer = Some(value.to_string());
    ANSWERED.notify_all();
    true
}

/// The meeting key as the user set it ("option+m"); the page prints it.
pub(super) fn meeting_key(app: &AppHandle) -> String {
    crate::settings::get_settings(app)
        .bindings
        .get("meeting")
        .map(|b| b.current_binding.clone())
        .unwrap_or_default()
}

/// Builds the clear window; the page draws its own row or card. True once
/// the window is up. Called off the main thread (it waits for it). In test
/// mode the window is built hidden, or off every screen with
/// `SOKKI_TEST_WINDOW`.
fn show(app: &AppHandle, url: String, width: f64, height: f64) -> bool {
    let handle = app.clone();
    let (tx, rx) = std::sync::mpsc::channel::<bool>();
    let off_screen = crate::test_mic::window() && !crate::test_mic::show_windows();
    let visible = !crate::test_mic::active() || crate::test_mic::show_windows() || off_screen;
    // A window left from the last question goes first; a new one with the
    // same label can't be built until it is gone.
    destroy(app);
    let gone_by = Instant::now() + Duration::from_secs(2);
    while app.get_webview_window(LABEL).is_some() && Instant::now() < gone_by {
        std::thread::sleep(Duration::from_millis(10));
    }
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
        match built {
            Ok(w) => {
                // "Not now" and the other answers leave the person where
                // they were.
                crate::floating::keep_focus(&w);
                if off_screen {
                    crate::floating::park_off_screen(&w);
                }
                log::info!("Meeting prompt shown");
                let _ = tx.send(true);
            }
            Err(e) => {
                log::warn!("Meeting prompt could not be shown: {e}");
                let _ = tx.send(false);
            }
        }
    });
    sent.is_ok() && rx.recv_timeout(Duration::from_secs(5)).unwrap_or(false)
}

fn hide(app: &AppHandle) {
    destroy(app);
}

/// Removes the window for good (`crate::floating::destroy`). Not `close()`: the app's close handler
/// (`lib.rs`, meant for the main window) turns every close into a hide, so
/// the hidden window stayed, and every later question failed with "a webview
/// with label `meeting_prompt` already exists". Only the first call after a
/// launch got its question, from 2026-11-24 on (KNOWN_ISSUES.md).
fn destroy(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = handle.get_webview_window(LABEL) {
            crate::floating::destroy(&w);
        }
    });
}

/// Top right of the monitor with the cursor, below the menu bar.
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
            (pos.x + size.width - width - 16.0, pos.y + 40.0)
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
    use super::*;

    /// One test for the shared question state, so parallel tests don't race.
    #[test]
    fn the_key_answers_the_question_and_the_mouse_holds_the_time() {
        let reset = |kind: Option<Kind>| {
            let mut p = PENDING.lock().unwrap();
            p.round += 1;
            p.answer = None;
            p.kind = kind;
            p.held_since = None;
            p.held = Duration::ZERO;
        };
        // No question: the key starts or stops a meeting as always.
        reset(None);
        assert!(!answer_by_key());
        // The Auto-Start card isn't a question the key answers.
        reset(Some(Kind::AutoStarted));
        assert!(!answer_by_key());
        // "Call in Zoom": record. "Call ended": stop.
        reset(Some(Kind::Started { screen: true }));
        assert!(answer_by_key());
        assert_eq!(PENDING.lock().unwrap().answer.as_deref(), Some("record"));
        // A second press doesn't answer again.
        assert!(!answer_by_key());
        // The chat question isn't one either: the key stops the recording.
        reset(Some(Kind::ChatNotice));
        assert!(!answer_by_key());
        // Nor a fix row: the key stays the meeting key.
        reset(Some(Kind::Fix(FixRow::GmailNotesNotSent)));
        assert!(!answer_by_key());
        withdraw_fix();
        assert_eq!(PENDING.lock().unwrap().answer.as_deref(), Some("gone"));
        reset(Some(Kind::ChatNotice));
        // Withdrawn: only the question of that kind, only unanswered.
        withdraw(Kind::Ended);
        assert!(PENDING.lock().unwrap().answer.is_none());
        withdraw(Kind::ChatNotice);
        assert_eq!(PENDING.lock().unwrap().answer.as_deref(), Some("gone"));
        reset(Some(Kind::Ended));
        assert!(answer_by_key());
        assert_eq!(PENDING.lock().unwrap().answer.as_deref(), Some("stop"));
        // Hold and release aren't answers; the time between them adds up.
        reset(Some(Kind::Ended));
        answer("hold".into());
        std::thread::sleep(Duration::from_millis(30));
        answer("release".into());
        let p = PENDING.lock().unwrap();
        assert!(p.answer.is_none());
        assert!(p.held_since.is_none());
        assert!(p.held >= Duration::from_millis(30));
        drop(p);
        reset(None);
    }

    #[test]
    fn encodes_app_names() {
        assert_eq!(encode("Google Meet"), "Google%20Meet");
        assert_eq!(encode("Zoom"), "Zoom");
        assert_eq!(encode("a&b=ü"), "a%26b%3D%C3%BC");
    }
}

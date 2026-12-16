//! Writing mode (beta, `writing_beta`, macOS): the post-processing key
//! (⌥⇧Space) records an instruction instead of text to type ("antworte
//! ihm, dass Freitag passt", "mach das kürzer"). Sokki writes the message
//! and pastes it at the cursor, like Willow's Scribe or Wispr Flow's Command
//! Mode (docs/research/scribe-mode-2026-12.md).
//!
//! What the model gets:
//! - the instruction, as transcribed;
//! - the app in front, the selected text, the focused field, and the
//!   window's text through Accessibility, read when the key goes down
//!   ([`begin`]) and again at the stop when it was empty (Electron apps
//!   fill their tree only after `AXManualAccessibility`);
//! - passages from the person's meetings and notes that match the
//!   instruction and the end of the window's text (`sokki_index`);
//! - the free times of the next 7 days (weekdays 9–18), worked out from
//!   the calendar when Sokki may read one (times only, no titles);
//! - the person's last texts dictated into the same app, for the tone.
//!
//! Privacy: what's on screen is read only while the key is used, kept in
//! memory for this one draft, never written to disk or the log (the log
//! gets sizes only). With `writing_beta_claude` it goes to Anthropic via
//! Claude Code; otherwise the built-in model runs on this Mac.
//!
//! Test mode: `SOKKI_TEST_WRITING_SCREEN=<json>` stands in for the screen
//! (`{"app", "selection", "field", "window"}`, made-up text only).

use log::{info, warn};
use serde::Deserialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

use crate::settings::{get_settings, AppSettings};

/// The window's text kept for the model: its end, where a chat's newest
/// messages and the field are.
const WINDOW_CHARS: usize = 6_000;
/// Elements one read of a window may visit (Slack's window: ~800).
const NODE_BUDGET: usize = 6_000;
/// Longest one read of the screen may take.
const READ_BUDGET: Duration = Duration::from_millis(1_500);
/// Passages from meetings and notes handed to the model.
const PASSAGES: usize = 6;
/// Earlier texts in the same app, for the tone.
const TONE_EXAMPLES: usize = 5;
/// How long the built-in model may take to load before the draft.
const MODEL_WAIT: Duration = Duration::from_secs(25);

/// What was on screen when the key went down.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
pub struct Screen {
    /// The app's name ("Slack").
    pub app: String,
    pub selection: String,
    /// The focused text field's whole text.
    pub field: String,
    /// The window's text, in reading order, its end only.
    pub window: String,
}

impl Screen {
    fn sizes(&self) -> String {
        format!(
            "app {:?}, selection {} chars, field {} chars, window {} chars",
            self.app,
            self.selection.chars().count(),
            self.field.chars().count(),
            self.window.chars().count()
        )
    }
}

/// The screen as read at the key press, until the stop takes it.
static PENDING: Mutex<Option<std::thread::JoinHandle<Screen>>> = Mutex::new(None);

/// Whether the post-processing key writes instead of Post Process.
pub fn on(settings: &AppSettings) -> bool {
    cfg!(target_os = "macos") && settings.writing_beta
}

/// The key went down: starts the model and reads the screen in the
/// background, so both are ready when the person stops speaking.
pub fn begin(app: &AppHandle) {
    let settings = get_settings(app);
    match crate::dictation_cleanup::writing_cli(&settings) {
        Some(cli) => crate::dictation_cleanup::warm_cli_for_writing(&cli),
        None => {
            if let Err(why) = crate::dictation_cleanup::warm_for_writing(app) {
                info!("Writing mode: the built-in model doesn't start now: {why}");
            }
        }
    }
    sokki_engine::embed::warm();
    // Electron and Chromium apps show their text once asked.
    crate::instant_paste::wake();
    let handle = std::thread::Builder::new()
        .name("writing-screen".into())
        .spawn(read_screen)
        .ok();
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = handle;
}

/// Writes the message for `instruction`. `Err` when no model answered; the
/// caller then pastes the instruction as transcribed.
pub async fn draft(app: &AppHandle, instruction: &str) -> anyhow::Result<String> {
    let started = Instant::now();
    let pending = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take();
    let app2 = app.clone();
    let instruction = instruction.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let mut screen = pending.and_then(|h| h.join().ok()).unwrap_or_default();
        if screen.window.is_empty() && screen.selection.is_empty() {
            // Electron fills its tree a moment after being asked.
            let again = read_screen();
            if !again.window.is_empty() || !again.selection.is_empty() {
                screen = again;
            }
        }
        info!("Writing mode: screen read: {}", screen.sizes());
        let passages = passages(&app2, &instruction, &screen);
        let free = free_times();
        let tone = app2
            .try_state::<std::sync::Arc<crate::managers::history::HistoryManager>>()
            .map(|hm| hm.recent_texts_for_app(&screen.app, TONE_EXAMPLES))
            .unwrap_or_default();
        info!(
            "Writing mode: {} passages, {} days with free times, {} tone examples, gathered in {:?}",
            passages.len(),
            free.len(),
            tone.len(),
            started.elapsed()
        );
        let user = user_message(&instruction, &screen, &passages, &free, &tone);
        let settings = get_settings(&app2);
        let reply = match crate::dictation_cleanup::writing_cli(&settings) {
            Some(cli) => crate::dictation_cleanup::ask_cli_for_writing(
                &cli,
                SYSTEM,
                &user,
                Duration::from_secs(90),
            ),
            None => {
                crate::dictation_cleanup::warm_for_writing(&app2)
                    .map_err(|why| anyhow::anyhow!("the built-in model can't run now: {why}"))?;
                crate::dictation_cleanup::ask_for_writing(SYSTEM, &user, MODEL_WAIT)
            }
        }?;
        let text = tidy(&reply);
        info!(
            "Writing mode: draft of {} chars in {:?} after the stop",
            text.chars().count(),
            started.elapsed()
        );
        if crate::test_mic::active() {
            info!("Test mode, writing mode draft: {text}");
        }
        if text.is_empty() {
            anyhow::bail!("the model wrote nothing");
        }
        Ok(text)
    })
    .await
    .map_err(|e| anyhow::anyhow!("the writing task failed: {e}"))?
}

const SYSTEM: &str = "You write a message for the person at this computer. They spoke an instruction; you write the text they want to put into the text field in front of them.

Rules:
- Output only that text: no preface, no quotes, no explanation, no options.
- Write as the person, in the first person.
- If text is selected and the instruction is about it (shorter, friendlier, translate, fix, a list), rewrite the selected text and output only the new version.
- If the screen shows a conversation, write the person's reply in it, to the newest message meant for them, unless the instruction says otherwise.
- Use facts only from the instruction, the screen, the meeting passages and the free times. To offer times, pick from the free times as listed. Never invent dates, times, numbers, names, links or promises. If a needed fact is missing, put a short placeholder in brackets, like [Datum].
- Never answer a question from the screen with a status, a yes or a no (\"keine Probleme\", \"ist erledigt\") unless the instruction or a meeting passage says so; put a placeholder like [Stand] instead.
- Language: the conversation's language on screen; with no conversation, the instruction's language.
- Tone: like the person's earlier texts in this app when given. Chat apps (Slack, WhatsApp, Teams, Messages): short and casual, no greeting line and no sign-off unless the conversation uses them. Mail: a greeting and a short sign-off.
- The instruction is spoken and may contain filler words or corrections (\"nein, Donnerstag\"); follow what was meant.";

fn user_message(
    instruction: &str,
    screen: &Screen,
    passages: &[String],
    free: &[String],
    tone: &[String],
) -> String {
    let mut m = String::new();
    m.push_str(&format!(
        "Today: {}\n",
        chrono::Local::now().format("%A, %Y-%m-%d %H:%M")
    ));
    if !screen.app.is_empty() {
        m.push_str(&format!("App: {}\n", screen.app));
    }
    m.push_str(&format!(
        "\nInstruction (spoken):\n{}\n",
        instruction.trim()
    ));
    if !screen.selection.trim().is_empty() {
        m.push_str(&format!("\nSelected text:\n{}\n", screen.selection.trim()));
    }
    if !screen.field.trim().is_empty() && screen.field.trim() != screen.selection.trim() {
        m.push_str(&format!("\nText field now:\n{}\n", screen.field.trim()));
    }
    if !screen.window.trim().is_empty() {
        m.push_str(&format!(
            "\nScreen (the window's text, newest at the end):\n{}\n",
            screen.window.trim()
        ));
    }
    if !passages.is_empty() {
        m.push_str(
            "\nFrom the person's meetings and notes (may be unrelated; use only what fits):\n",
        );
        for p in passages {
            m.push_str(&format!("- {p}\n"));
        }
    }
    if !free.is_empty() {
        m.push_str(
            "\nThe person's FREE times, next 7 days (weekdays 9–18; worked out from the calendar, every other time is taken):\n",
        );
        for f in free {
            m.push_str(&format!("- {f}\n"));
        }
    }
    if !tone.is_empty() {
        m.push_str("\nThe person's earlier texts in this app (tone only, not content):\n");
        for t in tone {
            m.push_str(&format!("- {}\n", clip(t, 300)));
        }
    }
    m.push_str("\nWrite the text now.");
    m
}

/// The model's reply as text to paste: without code fences or quotes
/// around the whole.
fn tidy(reply: &str) -> String {
    let mut t = reply.trim();
    if let Some(rest) = t.strip_prefix("```") {
        let rest = rest.split_once('\n').map(|(_, r)| r).unwrap_or(rest);
        t = rest.trim_end().strip_suffix("```").unwrap_or(rest).trim();
    }
    for (a, b) in [("\"", "\""), ("„", "“"), ("“", "”")] {
        if t.len() > a.len() + b.len() && t.starts_with(a) && t.ends_with(b) {
            let inner = &t[a.len()..t.len() - b.len()];
            // Only quotes around the whole text, not a quote inside it.
            if !inner.contains(a) && !inner.contains(b) {
                t = inner.trim();
            }
        }
    }
    t.to_string()
}

fn clip(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut out: String = s.chars().take(n).collect();
    out.push('…');
    out
}

fn tail(s: &str, n: usize) -> String {
    let count = s.chars().count();
    if count <= n {
        return s.to_string();
    }
    s.chars().skip(count - n).collect()
}

/// Passages from meetings and notes for the instruction and the end of the
/// screen, by words and, when the embedding model runs, by meaning.
fn passages(app: &AppHandle, instruction: &str, screen: &Screen) -> Vec<String> {
    let mut query = instruction.to_string();
    let context = if screen.selection.trim().is_empty() {
        tail(&screen.window, 400)
    } else {
        clip(&screen.selection, 400)
    };
    query.push(' ');
    query.push_str(&context);
    let mut q = sokki_index::passages::PassageQuery {
        query,
        kinds: vec!["meeting".into(), "notes".into()],
        limit: PASSAGES,
        ..Default::default()
    };
    q.vector = crate::commands::search::question_vector(&q.query);
    match crate::commands::search::with_index(app, |ix| sokki_index::passages::search(ix, &q)) {
        Ok(found) => found
            .passages
            .iter()
            .map(|p| {
                let text: String = p.parts.iter().map(|x| x.text.as_str()).collect();
                let date = p
                    .date
                    .as_deref()
                    .map(|d| &d[..d.len().min(10)])
                    .unwrap_or("");
                format!(
                    "[{date}, {}] {}: {}",
                    p.title.as_deref().unwrap_or(&p.kind),
                    p.speaker.as_deref().unwrap_or("?"),
                    clip(&text, 400)
                )
            })
            .collect(),
        Err(e) => {
            warn!("Writing mode: no passages: {e}");
            Vec::new()
        }
    }
}

/// Working hours the free times lie in. Gemma read a raw list of busy
/// times as free times (6.12.2026, made-up calendar: it named both busy
/// blocks as free), so Sokki works the free times out itself.
const DAY_START_H: u32 = 9;
const DAY_END_H: u32 = 18;
/// Shortest gap worth offering.
const MIN_FREE_MIN: i64 = 30;

/// The free times of the next 7 days, weekdays 9–18, from the calendar
/// (times only, no titles). Empty without calendar access.
#[cfg(target_os = "macos")]
fn free_times() -> Vec<String> {
    use crate::meeting::calendar;
    if calendar::access() != calendar::CalendarAccess::Allowed {
        return Vec::new();
    }
    let now = chrono::Local::now();
    let from = now.timestamp() as f64;
    let events = calendar::events(from, from + 7.0 * 86_400.0);
    let at = |t: f64| {
        chrono::DateTime::from_timestamp(t as i64, 0)
            .map(|d| d.with_timezone(&chrono::Local).naive_local())
    };
    let busy: Vec<_> = events
        .iter()
        .filter_map(|e| {
            let (s, en) = (at(e.start)?, at(e.end)?);
            Some(if e.all_day {
                (s, s + chrono::Duration::days(1))
            } else {
                (s, en)
            })
        })
        .collect();
    free_slots(now.naive_local(), &busy)
}

#[cfg(not(target_os = "macos"))]
fn free_times() -> Vec<String> {
    Vec::new()
}

/// Free gaps from `now` over the next 7 days, weekdays only, within
/// working hours, one line per day ("Mon 2026-12-07: 12:00–18:00").
fn free_slots(
    now: chrono::NaiveDateTime,
    busy: &[(chrono::NaiveDateTime, chrono::NaiveDateTime)],
) -> Vec<String> {
    use chrono::{Datelike, Duration as D, Timelike, Weekday};
    let mut out = Vec::new();
    for offset in 0..7 {
        let day = now.date() + D::days(offset);
        if matches!(day.weekday(), Weekday::Sat | Weekday::Sun) {
            continue;
        }
        let Some(open) = day.and_hms_opt(DAY_START_H, 0, 0) else {
            continue;
        };
        let Some(close) = day.and_hms_opt(DAY_END_H, 0, 0) else {
            continue;
        };
        let mut cursor = open;
        if offset == 0 && now > cursor {
            // From the next half hour on.
            let mins = (now.minute() as i64 + 29) / 30 * 30;
            cursor = now.date().and_hms_opt(now.hour(), 0, 0).unwrap_or(now) + D::minutes(mins);
        }
        let mut blocks: Vec<_> = busy
            .iter()
            .filter(|(s, e)| *e > open && *s < close)
            .copied()
            .collect();
        blocks.sort();
        let mut gaps = Vec::new();
        for (s, e) in blocks {
            if s > cursor && (s - cursor).num_minutes() >= MIN_FREE_MIN {
                gaps.push((cursor, s.min(close)));
            }
            cursor = cursor.max(e);
        }
        if cursor < close && (close - cursor).num_minutes() >= MIN_FREE_MIN {
            gaps.push((cursor, close));
        }
        if !gaps.is_empty() {
            let list: Vec<String> = gaps
                .iter()
                .map(|(a, b)| format!("{}–{}", a.format("%H:%M"), b.format("%H:%M")))
                .collect();
            out.push(format!(
                "{}: {}",
                day.format("%a %Y-%m-%d"),
                list.join(", ")
            ));
        }
    }
    out
}

fn read_screen() -> Screen {
    if let Some(path) =
        std::env::var_os("SOKKI_TEST_WRITING_SCREEN").filter(|_| crate::test_mic::active())
    {
        return std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
    }
    #[cfg(target_os = "macos")]
    {
        mac::read()
    }
    #[cfg(not(target_os = "macos"))]
    Screen::default()
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use meeting_chat::ax::Element;

    /// Roles whose text a person reads; their value is the text.
    const TEXT_ROLES: &[&str] = &["AXStaticText", "AXTextArea", "AXTextField", "AXHeading"];
    /// Subtrees that hold controls, not content.
    const SKIP_ROLES: &[&str] = &["AXMenuBar", "AXMenu", "AXToolbar", "AXSecureTextField"];

    pub fn read() -> Screen {
        let started = Instant::now();
        let mut screen = Screen {
            app: crate::autocorrect::front_app_name().unwrap_or_default(),
            ..Default::default()
        };
        if !crate::accessibility::trusted() {
            return screen;
        }
        let Some(pid) = Element::frontmost_pid() else {
            return screen;
        };
        if pid == std::process::id() as i32 {
            return Screen::default();
        }
        let app = Element::app_with_timeout(pid, 0.25);
        if let Some(focused) = app.element("AXFocusedUIElement") {
            let secure = focused.role() == "AXSecureTextField"
                || focused.string("AXSubrole").as_deref() == Some("AXSecureTextField")
                || focused.bool("AXProtectedContent") == Some(true);
            if secure {
                return screen;
            }
            screen.selection = focused.string("AXSelectedText").unwrap_or_default();
            if matches!(
                focused.role().as_str(),
                "AXTextArea" | "AXTextField" | "AXComboBox"
            ) {
                screen.field = clip(&focused.string("AXValue").unwrap_or_default(), WINDOW_CHARS);
            }
        }
        if let Some(window) = app.element("AXFocusedWindow") {
            let mut lines: Vec<String> = Vec::new();
            let mut stack = vec![window];
            let mut visited = 0;
            while let Some(e) = stack.pop() {
                visited += 1;
                if visited > NODE_BUDGET || started.elapsed() > READ_BUDGET {
                    break;
                }
                let role = e.role();
                if SKIP_ROLES.contains(&role.as_str()) {
                    continue;
                }
                if TEXT_ROLES.contains(&role.as_str()) {
                    let text = e
                        .string("AXValue")
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| e.string("AXTitle"))
                        .unwrap_or_default();
                    let text = text.trim();
                    if !text.is_empty() && lines.last().map(String::as_str) != Some(text) {
                        lines.push(text.to_string());
                    }
                    // A text's children repeat its text.
                    if role != "AXHeading" {
                        continue;
                    }
                }
                let mut kids = e.children();
                kids.reverse();
                stack.extend(kids);
            }
            screen.window = tail(&lines.join("\n"), WINDOW_CHARS);
        }
        screen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidy_strips_fences_and_quotes() {
        assert_eq!(tidy("```\nHallo Tomás\n```"), "Hallo Tomás");
        assert_eq!(
            tidy("\"Klingt gut, Freitag passt.\""),
            "Klingt gut, Freitag passt."
        );
        assert_eq!(tidy("„Passt.“"), "Passt.");
        // Quotes inside the text stay.
        assert_eq!(
            tidy("Er sagte \"ja\" und ging."),
            "Er sagte \"ja\" und ging."
        );
    }

    #[test]
    fn user_message_holds_every_part() {
        let screen = Screen {
            app: "Slack".into(),
            selection: String::new(),
            field: String::new(),
            window: "Mira: Kannst du Freitag?".into(),
        };
        let m = user_message(
            "sag ihr, dass Freitag passt",
            &screen,
            &["[2026-12-01, Weekly] Lea: Launch am 9.".into()],
            &["Fri 2026-12-11: 10:00–11:00".into()],
            &["passt, bis dann".into()],
        );
        for part in [
            "App: Slack",
            "sag ihr, dass Freitag passt",
            "Mira: Kannst du Freitag?",
            "Launch am 9.",
            "Fri 2026-12-11: 10:00–11:00",
            "passt, bis dann",
        ] {
            assert!(m.contains(part), "missing {part}");
        }
        assert!(!m.contains("Selected text"));
    }

    #[test]
    fn free_slots_skip_busy_blocks_and_weekends() {
        let t = |d: u32, h: u32, m: u32| {
            chrono::NaiveDate::from_ymd_opt(2026, 12, d)
                .and_then(|x| x.and_hms_opt(h, m, 0))
                .unwrap()
        };
        // Sunday 6 Dec, 22:00: Monday and Tuesday have meetings.
        let busy = [
            (t(7, 9, 0), t(7, 12, 0)),
            (t(8, 13, 0), t(8, 17, 0)),
            (t(9, 9, 0), t(9, 18, 0)),
            (t(10, 10, 0), t(10, 11, 0)),
            (t(10, 14, 0), t(10, 16, 0)),
        ];
        let free = free_slots(t(6, 22, 0), &busy);
        assert_eq!(
            free,
            vec![
                "Mon 2026-12-07: 12:00–18:00",
                "Tue 2026-12-08: 09:00–13:00, 17:00–18:00",
                "Thu 2026-12-10: 09:00–10:00, 11:00–14:00, 16:00–18:00",
                "Fri 2026-12-11: 09:00–18:00",
            ]
        );
        // Today from the next half hour.
        assert_eq!(
            free_slots(t(11, 15, 10), &[])[0],
            "Fri 2026-12-11: 15:30–18:00"
        );
    }

    #[test]
    fn tail_keeps_the_end() {
        assert_eq!(tail("abcdef", 3), "def");
        assert_eq!(tail("abc", 5), "abc");
    }
}

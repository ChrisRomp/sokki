//! Cleans up each dictation before it is pasted, with the built-in cleanup
//! model (`sokki_engine::cleanup`, Gemma 4 E4B in llama-server), while it is
//! spoken.
//!
//! - [`begin`] when a dictation starts: the model's server starts (or is
//!   still running from the last dictation) and a session waits for text.
//! - [`live_text`] with the transcript's final part as it grows (the live
//!   text's committed part and its settled sentences): pieces of about 30
//!   words are cleaned at once.
//! - [`take`] when the dictation stops, then [`Pending::finish`] with the
//!   final transcript: the rest is cleaned, and the cleaned text is pasted.
//!   When the model fails or takes too long, the transcript is pasted as it
//!   is.
//!
//! The server stops after [`IDLE`] without a dictation, which frees its
//! memory (4.5–5 GB). It never runs next to a meeting: it does not start
//! while a meeting records or is processed or a local summary model is open,
//! and it stops when one of those begins ([`stop_model`]); that dictation
//! is then pasted as transcribed. On 24.11.2026 a model run during a call
//! cost that call its audio.

use crate::commands::meeting::LlmDownload;
use crate::managers::transcription::StreamTextEvent;
use crate::settings::get_settings;
use log::{info, warn};
use once_cell::sync::Lazy;
use serde::Serialize;
use sokki_engine::cleanup::{CliCleanup, Engine, Session};
use sokki_engine::llm::{self, CLEANUP_MODEL};
use specta::Type;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::AppHandle;

/// The model's server stops after this long without a dictation, so its
/// 4.5–5 GB are not held next to a summary model. Loading it again took
/// 4.4 s (12.4 s from a cold disk cache) on an M1 Pro, started with the
/// dictation, so speaking hides most of it.
pub const IDLE: Duration = Duration::from_secs(2 * 60);

/// Longest wait for a phone dictation's cleanup. Expected: about 1 s for
/// 30–60 words, 1.6–4.6 s for 140–484 words (M1 Pro, 24.11.2026); a model
/// still loading adds a few seconds.
const FINISH_TIMEOUT: Duration = Duration::from_secs(20);

/// Longest wait for a Mac dictation's cleanup after its transcript. Then
/// what is cleaned goes in, with the rest as transcribed. Robin (2.12.2026):
/// "even for a two-minute dictation the message is there, fully done,
/// within like two seconds max"; that day a 146 s dictation waited 20 s for
/// five steps, and he pressed X. A step of 60 words takes 1.5–4.5 s, so 3 s
/// lets most short dictations finish cleaned
/// (docs/research/dictation-cancel-and-speed-2026-12.md).
pub const STOP_DEADLINE: Duration = Duration::from_secs(3);

static ENGINE: Lazy<Arc<Engine>> = Lazy::new(|| Engine::new(CLEANUP_MODEL, IDLE));

/// Claude's model for the dictation cleanup when the setting names none.
pub const DEFAULT_CLI_MODEL: &str = "sonnet";

fn cli_path_hint<'a>(
    settings: &'a crate::settings::AppSettings,
    kind: meeting_core::cli_llm::CliKind,
) -> &'a str {
    let p = settings.meetings.cli_path.trim();
    if p.is_empty() {
        return "";
    }
    if llm::cli_kind(&settings.meetings.llm_provider) == Some(kind) {
        return p;
    }
    let name = std::path::Path::new(p)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.contains(kind.binary()) {
        p
    } else {
        ""
    }
}

fn resolve_cleanup_cli_kind(
    settings: &crate::settings::AppSettings,
) -> Option<(meeting_core::cli_llm::CliKind, std::path::PathBuf)> {
    use meeting_core::cli_llm::CliKind;
    let find = |kind: CliKind| {
        llm::find_cli(kind, cli_path_hint(settings, kind)).map(|binary| (kind, binary))
    };
    match settings.dictation_cleanup_cli_provider.trim() {
        "claude_cli" => find(CliKind::Claude),
        "copilot_cli" => find(CliKind::Copilot),
        _ => {
            if llm::cli_kind(&settings.meetings.llm_provider) == Some(CliKind::Copilot) {
                if let Some(found) = find(CliKind::Copilot) {
                    return Some(found);
                }
            }
            find(CliKind::Claude).or_else(|| find(CliKind::Copilot))
        }
    }
}

/// Signed-in CLI (Claude Code or GitHub Copilot) for this dictation's cleanup,
/// when the person turned it on and Sokki finds the CLI; `None`: the built-in
/// model.
fn cleanup_cli(settings: &crate::settings::AppSettings) -> Option<CliCleanup> {
    use meeting_core::cli_llm::CliKind;
    if !settings.dictation_cleanup_cli {
        return None;
    }
    let Some((kind, binary)) = resolve_cleanup_cli_kind(settings) else {
        warn!("Dictation cleanup: CLI cleanup is on, but Sokki doesn't find Claude Code or GitHub Copilot; the built-in model cleans");
        return None;
    };
    let raw_model = settings.dictation_cleanup_cli_model.trim();
    let model = match kind {
        CliKind::Claude => {
            // Its other logins too, so a used-up subscription hands over.
            llm::sync_claude_dirs(&llm::LlmSettings {
                claude_config_dirs: settings.meetings.cli_claude_config_dirs.clone(),
                ..Default::default()
            });
            match raw_model.to_ascii_lowercase().as_str() {
                "sonnet" | "haiku" | "opus" => raw_model.to_ascii_lowercase(),
                _ => DEFAULT_CLI_MODEL.to_string(),
            }
        }
        CliKind::Copilot => {
            if matches!(
                raw_model.to_ascii_lowercase().as_str(),
                "" | "sonnet" | "haiku" | "opus"
            ) {
                String::new()
            } else {
                raw_model.to_string()
            }
        }
        _ => String::new(),
    };
    Some(CliCleanup {
        kind,
        binary,
        model,
    })
}

struct Current {
    session: Session,
    /// The last text handed to the cleanup, so a repeat is not sent again.
    last: String,
    /// The live text's final part, as last emitted.
    committed: String,
    /// Its tentative part, for redrawing the panel after a step, and the
    /// one before it, to tell which sentences in it have settled.
    tentative: String,
    previous_tentative: String,
    app: AppHandle,
}

impl Current {
    /// What the live panel shows: the cleaned paragraphs, then the part of
    /// the transcript not cleaned yet, split into its final and its
    /// still-changing part. Before the first step, or when the live text no
    /// longer starts with what was cleaned, all of it raw.
    fn panel(&self, committed: &str) -> (String, String, String) {
        let raw = (String::new(), committed.to_string(), self.tentative.clone());
        let view = self.session.view();
        if view.cleaned.is_empty() {
            return raw;
        }
        if let Some(rest) = view.rest(committed) {
            return (view.cleaned, rest.to_string(), self.tentative.clone());
        }
        // Settled sentences of the changing part were cleaned too.
        let all = format!("{committed} {}", self.tentative);
        match view.rest(all.trim()) {
            Some(rest) => (view.cleaned, String::new(), rest.to_string()),
            None => raw,
        }
    }
}

static CURRENT: Mutex<Option<Current>> = Mutex::new(None);

fn current() -> std::sync::MutexGuard<'static, Option<Current>> {
    CURRENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Why the cleanup must not run now, if it must not.
fn blocked(
    meeting_recording: bool,
    meeting_processing: bool,
    local_model_job: bool,
) -> Option<&'static str> {
    if meeting_recording {
        Some("a meeting is recording")
    } else if meeting_processing {
        Some("a meeting is being processed")
    } else if local_model_job {
        Some("a summary model is running")
    } else {
        None
    }
}

/// Test mode only: `SOKKI_TEST_PIECE_WORDS` sets the live piece size, for
/// measuring it on recorded dictations.
fn test_piece_words() -> Option<usize> {
    std::env::var("SOKKI_TEST_PIECE_WORDS")
        .ok()
        .filter(|_| crate::test_mic::active())
        .and_then(|s| s.parse().ok())
}

/// Test mode: how many words the panel shows cleaned and raw (counts only),
/// to measure how much raw text Robin sees while speaking.
fn log_panel(cleaned: &str, committed: &str, tentative: &str) {
    if crate::test_mic::active() {
        let n = |t: &str| t.split_whitespace().count();
        info!(
            "Test mode, panel: {} cleaned, {} raw",
            n(cleaned),
            n(committed) + n(tentative)
        );
    }
}

/// Starts the built-in model for writing mode (`writing.rs`), unless a
/// meeting or a local summary model needs the memory. Returns why not.
pub fn warm_for_writing(app: &AppHandle) -> Result<(), &'static str> {
    if let Some(why) = blocked(
        crate::actions::meeting_recording(app),
        crate::meeting::process::busy(),
        llm::local_job_running(),
    ) {
        return Err(why);
    }
    if !ENGINE.available() {
        return Err("the built-in model is not downloaded");
    }
    ENGINE.warm("writing mode started");
    Ok(())
}

/// One answer from the built-in model for writing mode, waiting up to
/// `wait` for the model to load.
pub fn ask_for_writing(system: &str, user: &str, wait: Duration) -> anyhow::Result<String> {
    ENGINE.ask("writing mode", system, user, wait)
}

/// Signed-in CLI (Claude Code or GitHub Copilot) for writing mode when
/// `writing_beta_claude` is on, using the dictation cleanup's CLI provider and
/// model.
pub fn writing_cli(settings: &crate::settings::AppSettings) -> Option<CliCleanup> {
    if !settings.writing_beta_claude {
        return None;
    }
    let mut s = settings.clone();
    s.dictation_cleanup_cli = true;
    cleanup_cli(&s)
}

/// Primes the warm GitHub Copilot server in the background when Writing Mode
/// uses Copilot (no-op for Claude Code).
pub fn warm_cli_for_writing(cli: &CliCleanup) {
    if cli.kind == meeting_core::cli_llm::CliKind::Copilot {
        let _ = ENGINE.warm_copilot(&cli.binary, &cli.model);
    }
}

/// One answer from the configured CLI (warm Copilot server or Claude Code) for
/// Writing Mode.
pub fn ask_cli_for_writing(
    cli: &CliCleanup,
    system: &str,
    user: &str,
    timeout: Duration,
) -> anyhow::Result<String> {
    if cli.kind == meeting_core::cli_llm::CliKind::Copilot {
        return ENGINE
            .ask_copilot(&cli.binary, &cli.model, system, user, timeout)
            .map(|a| a.text);
    }
    let req = meeting_core::cli_llm::CliRequest {
        kind: cli.kind,
        binary: &cli.binary,
        model: &cli.model,
        system,
        prompt: user,
        schema: None,
        timeout,
        background: false,
        agent: None,
    };
    meeting_core::cli_llm::run(&req).map(|a| a.text)
}

/// A dictation starts: begins its cleanup, if it is on.
pub fn begin(app: &AppHandle) {
    let settings = get_settings(app);
    if !settings.dictation_cleanup_enabled {
        return;
    }
    if let Some(why) = blocked(
        crate::actions::meeting_recording(app),
        crate::meeting::process::busy(),
        llm::local_job_running(),
    ) {
        info!("Dictation cleanup skipped: {why}; the transcript is pasted as it is");
        return;
    }
    let cli = cleanup_cli(&settings);
    if cli.is_none() && !ENGINE.available() {
        info!("Dictation cleanup is on, but its model is not downloaded");
        return;
    }
    let live = sokki_engine::cleanup::Live::new(&settings.custom_words);
    let live = match test_piece_words() {
        Some(n) => live.with_piece_words(n),
        None => live,
    };
    if let Some(c) = &cli {
        info!(
            "Dictation cleanup with {} ({})",
            c.kind.label(),
            if c.model.is_empty() {
                "default"
            } else {
                c.model.as_str()
            }
        );
    }
    let session = ENGINE.begin_cli(live, "a dictation started", cli, redraw);
    // So the focused field is readable at the stop, for the instant paste.
    crate::instant_paste::wake();
    // A session left from an earlier dictation is dropped, which cancels it.
    *current() = Some(Current {
        session,
        last: String::new(),
        committed: String::new(),
        tentative: String::new(),
        previous_tentative: String::new(),
        app: app.clone(),
    });
}

/// The live text: `committed` is the transcript's final part so far (the
/// whole of it, each time), `tentative` what may still change. The cleanup
/// gets the final part plus the sentences of the changing part that have
/// settled ([`cleanup::settled`]). Returns what the panel shows: the cleaned
/// paragraphs, and the rest as final and changing text.
pub fn live_text(committed: &str, tentative: &str) -> StreamTextEvent {
    let mut cur = current();
    let Some(c) = cur.as_mut() else {
        return StreamTextEvent {
            cleaned: String::new(),
            committed: committed.to_string(),
            tentative: tentative.to_string(),
            cleanup: false,
        };
    };
    c.previous_tentative = std::mem::replace(&mut c.tentative, tentative.to_string());
    c.committed = committed.to_string();
    let settled = sokki_engine::cleanup::settled(&c.previous_tentative, tentative);
    let text = format!("{committed} {settled}").trim().to_string();
    if c.last != text && !text.is_empty() {
        c.last = text.clone();
        c.session.text(&text);
    }
    let (cleaned, committed, tentative) = c.panel(committed);
    log_panel(&cleaned, &committed, &tentative);
    StreamTextEvent {
        cleaned,
        committed,
        tentative,
        cleanup: true,
    }
}

/// A live step finished: the panel shows its cleaned paragraphs at once.
fn redraw() {
    let shown = current().as_ref().map(|c| {
        let (cleaned, committed, tentative) = c.panel(&c.committed);
        (
            c.app.clone(),
            StreamTextEvent {
                cleaned,
                committed,
                tentative,
                cleanup: true,
            },
        )
    });
    if let Some((app, event)) = shown {
        if crate::test_mic::active() {
            info!(
                "Test mode, live cleaned: {} ‖ {} | {}",
                event.cleaned, event.committed, event.tentative
            );
            log_panel(&event.cleaned, &event.committed, &event.tentative);
        }
        use tauri_specta::Event;
        let _ = event.emit(&app);
    }
}

/// The cleanup of one phone dictation through this Mac
/// (`meeting/phone_link.rs`): its own session, beside the Mac's own
/// dictation and its overlay. Same model, settings and live steps.
pub struct PhoneCleanup {
    session: Session,
    last: String,
    committed: String,
    tentative: String,
    previous_tentative: String,
    /// Set when a live step finished: the phone gets the cleaned text.
    stepped: Arc<std::sync::atomic::AtomicBool>,
}

/// Starts the cleanup model ahead of a phone dictation, when the cleanup is
/// on and may run (4.4 s, 12.4 s from a cold disk on an M1 Pro). It stops
/// again after [`IDLE`] unused. Switched off (`phone_link::ping_readies`):
/// the keyboard opens for typing far more often than for dictating, and
/// each load costs 5 GB (3.12.2026). A phone dictation starts the model
/// itself ([`begin_for_phone`]).
pub fn warm_for_phone(app: &AppHandle) {
    let settings = get_settings(app);
    if settings.dictation_cleanup_enabled
        && !settings.dictation_cleanup_cli
        && ENGINE.available()
        && blocked(
            crate::actions::meeting_recording(app),
            crate::meeting::process::busy(),
            llm::local_job_running(),
        )
        .is_none()
    {
        ENGINE.warm("the phone keyboard opened");
    }
}

/// A phone dictation starts: its cleanup, when the cleanup is on and may
/// run now (no meeting recording or being processed, no summary model).
pub fn begin_for_phone(app: &AppHandle) -> Option<PhoneCleanup> {
    let settings = get_settings(app);
    if !settings.dictation_cleanup_enabled {
        return None;
    }
    if let Some(why) = blocked(
        crate::actions::meeting_recording(app),
        crate::meeting::process::busy(),
        llm::local_job_running(),
    ) {
        info!("Phone dictation cleanup skipped: {why}");
        return None;
    }
    let cli = cleanup_cli(&settings);
    if cli.is_none() && !ENGINE.available() {
        return None;
    }
    let stepped = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = stepped.clone();
    let live = sokki_engine::cleanup::Live::new(&settings.custom_words);
    let session = ENGINE.begin_cli(live, "a phone dictation started", cli, move || {
        flag.store(true, std::sync::atomic::Ordering::SeqCst)
    });
    Some(PhoneCleanup {
        session,
        last: String::new(),
        committed: String::new(),
        tentative: String::new(),
        previous_tentative: String::new(),
        stepped,
    })
}

impl PhoneCleanup {
    /// The live text: `committed` is final, `tentative` may still change.
    /// Hands the cleanup the final part plus the settled sentences, as for a
    /// dictation here.
    pub fn live(&mut self, committed: &str, tentative: &str) {
        self.previous_tentative = std::mem::replace(&mut self.tentative, tentative.to_string());
        self.committed = committed.to_string();
        let settled = sokki_engine::cleanup::settled(&self.previous_tentative, tentative);
        let text = format!("{committed} {settled}").trim().to_string();
        if self.last != text && !text.is_empty() {
            self.last = text.clone();
            self.session.text(&text);
        }
    }

    /// A live step finished since the last call.
    pub fn stepped(&self) -> bool {
        self.stepped
            .swap(false, std::sync::atomic::Ordering::SeqCst)
    }

    /// What the phone shows: the cleaned paragraphs, then what isn't
    /// cleaned yet as transcribed.
    pub fn shown(&self) -> String {
        let all = format!("{} {}", self.committed, self.tentative)
            .trim()
            .to_string();
        let view = self.session.view();
        if view.cleaned.is_empty() {
            return all;
        }
        let rest = view
            .rest(&self.committed)
            .map(|r| format!("{r} {}", self.tentative))
            .or_else(|| view.rest(&all).map(str::to_string));
        match rest {
            Some(rest) if !rest.trim().is_empty() => format!("{} {}", view.cleaned, rest.trim()),
            Some(_) => view.cleaned,
            None => all,
        }
    }

    /// The whole dictation right away, for its final `transcript`: the
    /// paragraphs cleaned so far, a blank line, the rest as transcribed (as
    /// the cleanup's own draft, without waiting for a step that runs).
    pub fn draft(&self, transcript: &str) -> String {
        let view = self.session.view();
        match view.rest(transcript) {
            Some(rest) if !view.cleaned.is_empty() && !rest.trim().is_empty() => {
                format!("{}\n\n{}", view.cleaned, rest.trim())
            }
            Some(_) if !view.cleaned.is_empty() => view.cleaned,
            _ => transcript.trim().to_string(),
        }
    }

    /// The cleaned dictation for its final `transcript`, or `None` when the
    /// model failed or took too long. Blocks. `on_draft` gets the whole text
    /// before the last steps (the paragraphs cleaned so far, the rest as
    /// transcribed), as the instant paste does.
    pub fn finish(
        self,
        transcript: &str,
        on_draft: impl FnOnce(String) + Send + 'static,
    ) -> Option<String> {
        if transcript.trim().is_empty() {
            return None;
        }
        let t0 = Instant::now();
        let on_draft: Box<dyn FnOnce(sokki_engine::cleanup::Draft) + Send> =
            Box::new(move |d| on_draft(d.text()));
        match self
            .session
            .finish_with_draft(transcript, FINISH_TIMEOUT, Some(on_draft))
        {
            Ok(text) if !text.trim().is_empty() => {
                info!(
                    "Phone dictation cleaned up ({} words) {:.2} s after the transcript",
                    transcript.split_whitespace().count(),
                    t0.elapsed().as_secs_f64()
                );
                Some(text)
            }
            Ok(_) => None,
            Err(e) => {
                warn!("Phone dictation cleanup failed ({e:#}); sending the transcript");
                None
            }
        }
    }
}

/// The dictation was cancelled: its cleanup stops.
pub fn cancel() {
    current().take();
}

/// The cleanup of a dictation that stopped, waiting for its final transcript.
pub struct Pending(Session);

/// A dictation stopped: its cleanup, if one runs. Dropping it cancels it.
pub fn take() -> Option<Pending> {
    current().take().map(|c| Pending(c.session))
}

/// What became of a dictation's cleanup at the stop.
#[derive(Debug, PartialEq, Eq)]
pub enum Cleanup {
    Cleaned(String),
    /// [`STOP_DEADLINE`] came first: the paragraphs cleaned so far, the rest
    /// as transcribed.
    Late(String),
    /// The user pressed X: the transcript goes in as it is.
    Skipped,
    /// The model failed: the transcript goes in as it is.
    Failed,
}

impl Pending {
    /// The cleaned dictation for its final `transcript`. Waits at most
    /// [`STOP_DEADLINE`], and not at all once `skip` turns true (the X).
    /// `on_draft` gets the draft before the last steps (`instant_paste`).
    pub async fn finish(
        self,
        transcript: String,
        on_draft: Option<Box<dyn FnOnce(sokki_engine::cleanup::Draft) + Send>>,
        skip: impl Fn() -> bool + Send + 'static,
    ) -> Cleanup {
        if transcript.trim().is_empty() {
            return Cleanup::Failed;
        }
        let t0 = Instant::now();
        let words = transcript.split_whitespace().count();
        // The draft goes in now, from what is cleaned so far: the cleanup's own thread may
        // still be in a live step for 1–2.5 s (9.12.2026: the draft came 1.6–1.9 s after the
        // stop instead of 0.4 s).
        if let Some(on_draft) = on_draft {
            on_draft(self.0.view().draft(&transcript));
        }
        let result = tauri::async_runtime::spawn_blocking(move || {
            self.0.finish_by(&transcript, STOP_DEADLINE, &skip, None)
        })
        .await;
        let s = t0.elapsed().as_secs_f64();
        use sokki_engine::cleanup::Finished;
        match result {
            Ok(Finished::Cleaned(text)) if !text.trim().is_empty() => {
                info!("Dictation cleaned up ({words} words) {s:.2} s after the transcript");
                Cleanup::Cleaned(text)
            }
            Ok(Finished::Cleaned(_)) => {
                warn!("Dictation cleanup returned nothing; pasting the transcript");
                Cleanup::Failed
            }
            Ok(Finished::Late(text)) => {
                warn!(
                    "Dictation cleanup not done {s:.2} s after the transcript ({words} words); pasting what is cleaned and the rest as transcribed"
                );
                Cleanup::Late(text)
            }
            Ok(Finished::Skipped) => {
                info!("Dictation cleanup skipped by the user {s:.2} s after the transcript; pasting the transcript");
                Cleanup::Skipped
            }
            Ok(Finished::Failed(e)) => {
                warn!("Dictation cleanup failed ({e:#}); pasting the transcript");
                Cleanup::Failed
            }
            Err(e) => {
                warn!("Dictation cleanup task failed ({e}); pasting the transcript");
                Cleanup::Failed
            }
        }
    }
}

/// Stops the model's server now: a meeting starts or is processed, or a
/// summary model opens. A dictation being cleaned is pasted as transcribed.
pub fn stop_model() {
    if current().take().is_some() {
        info!("Dictation cleanup stopped for a meeting or summary");
    }
    ENGINE.stop();
}

/// Synchronously tears down active dictation cleanup sessions and any warm
/// GitHub Copilot server before the app exits (`quit::finish` skips
/// destructors via `libc::_exit`).
pub fn shutdown_on_exit() {
    let _ = current().take();
    ENGINE.stop_copilot_sync();
    ENGINE.stop();
}

/// What Settings shows about the cleanup model.
#[derive(Debug, Clone, Serialize, Type)]
pub struct CleanupModel {
    /// "ready" (downloaded), "missing" (can be downloaded) or "unavailable"
    /// (this build has no built-in model server).
    pub state: String,
    /// Bytes to download.
    pub size: u64,
    /// The download running now, if any.
    pub download: Option<LlmDownload>,
}

#[tauri::command]
#[specta::specta]
pub fn dictation_cleanup_model() -> CleanupModel {
    CleanupModel {
        state: if !llm::builtin_server_available() {
            "unavailable"
        } else if llm::model_present(&CLEANUP_MODEL) {
            "ready"
        } else {
            "missing"
        }
        .into(),
        size: CLEANUP_MODEL.download_size(),
        download: crate::meeting::pull::LLM.progress().map(|p| LlmDownload {
            status: p.status,
            completed: p.completed,
            total: p.total,
        }),
    }
}

/// Downloads the cleanup model: the built-in model, which summaries use
/// too. Progress arrives as "dictation-cleanup-pull" events ({status,
/// completed, total}).
#[tauri::command]
#[specta::specta]
pub async fn download_dictation_cleanup_model(app: AppHandle) -> Result<(), String> {
    let done = tauri::async_runtime::spawn_blocking({
        let app = app.clone();
        move || crate::meeting::process::download_builtin(&app)
    })
    .await
    .map_err(|e| e.to_string())?;
    crate::overlay::set_tall_live(active(&app));
    done
}

/// Whether dictations are cleaned up now: the switch is on and the model is
/// there. Without the model (8 GB Macs, or not downloaded yet) the cleanup
/// does nothing and the live panel keeps its three lines.
pub fn active(app: &AppHandle) -> bool {
    let s = get_settings(app);
    s.dictation_cleanup_enabled && (s.dictation_cleanup_cli || ENGINE.available())
}

#[tauri::command]
#[specta::specta]
pub fn change_dictation_cleanup_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    let mut settings = get_settings(&app);
    settings.dictation_cleanup_enabled = enabled;
    crate::settings::write_settings(&app, settings);
    crate::overlay::set_tall_live(active(&app));
    if !enabled {
        cancel();
        stop_model();
    }
    Ok(())
}

/// Signed-in CLI (Claude Code or GitHub Copilot) cleans dictations instead of
/// the built-in model (or not).
#[tauri::command]
#[specta::specta]
pub fn change_dictation_cleanup_cli_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    let mut settings = get_settings(&app);
    settings.dictation_cleanup_cli = enabled;
    crate::settings::write_settings(&app, settings);
    crate::overlay::set_tall_live(active(&app));
    if enabled {
        // The built-in model's memory is free until the CLI fails.
        stop_model();
    } else {
        ENGINE.stop_copilot();
    }
    Ok(())
}

/// Which signed-in CLI cleans dictations: `"claude_cli"`, `"copilot_cli"`, or
/// `""` (auto).
#[tauri::command]
#[specta::specta]
pub fn change_dictation_cleanup_cli_provider_setting(
    app: AppHandle,
    provider: String,
) -> Result<(), String> {
    let provider = provider.trim().to_ascii_lowercase();
    if !matches!(provider.as_str(), "" | "claude_cli" | "copilot_cli") {
        return Err(format!("unknown provider: {provider}"));
    }
    let mut settings = get_settings(&app);
    let switching_from_copilot = settings.dictation_cleanup_cli_provider != provider;
    settings.dictation_cleanup_cli_provider = provider;
    crate::settings::write_settings(&app, settings);
    if switching_from_copilot {
        ENGINE.stop_copilot();
    }
    Ok(())
}

/// Model for CLI dictation cleanup: for Claude `"sonnet"`, `"haiku"`, `"opus"`
/// (`""` for [`DEFAULT_CLI_MODEL`]); for GitHub Copilot any model ID (`""` for
/// Copilot's default).
#[tauri::command]
#[specta::specta]
pub fn change_dictation_cleanup_cli_model_setting(
    app: AppHandle,
    model: String,
) -> Result<(), String> {
    let mut settings = get_settings(&app);
    let is_copilot = match settings.dictation_cleanup_cli_provider.trim() {
        "copilot_cli" => true,
        "claude_cli" => false,
        _ => resolve_cleanup_cli_kind(&settings)
            .is_some_and(|(k, _)| k == meeting_core::cli_llm::CliKind::Copilot),
    };
    let model = if is_copilot {
        let trimmed = model.trim().to_string();
        if trimmed.len() > 128 || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(format!("invalid model: {trimmed}"));
        }
        trimmed
    } else {
        let lower = model.trim().to_lowercase();
        if !matches!(lower.as_str(), "" | "sonnet" | "haiku" | "opus") {
            return Err(format!("unknown model: {lower}"));
        }
        lower
    };
    let changed = settings.dictation_cleanup_cli_model != model;
    settings.dictation_cleanup_cli_model = model;
    crate::settings::write_settings(&app, settings);
    if is_copilot && changed {
        ENGINE.stop_copilot();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::blocked;

    #[test]
    fn never_while_a_meeting_records() {
        assert!(blocked(true, false, false).is_some());
        assert!(blocked(true, true, true).is_some());
    }

    #[test]
    fn never_while_a_meeting_or_summary_is_processed() {
        assert!(blocked(false, true, false).is_some());
        assert!(blocked(false, false, true).is_some());
    }

    #[test]
    fn otherwise_it_runs() {
        assert_eq!(blocked(false, false, false), None);
    }

    #[test]
    fn cli_path_hint_does_not_cross_providers() {
        use super::cli_path_hint;
        use crate::settings::AppSettings;
        use meeting_core::cli_llm::CliKind;

        let mut s = AppSettings::default();
        s.meetings.llm_provider = "copilot_cli".into();
        s.meetings.cli_path = "/opt/homebrew/bin/copilot".into();
        assert_eq!(
            cli_path_hint(&s, CliKind::Copilot),
            "/opt/homebrew/bin/copilot"
        );
        assert_eq!(cli_path_hint(&s, CliKind::Claude), "");

        s.meetings.llm_provider = "claude_cli".into();
        s.meetings.cli_path = "/opt/homebrew/bin/claude".into();
        assert_eq!(
            cli_path_hint(&s, CliKind::Claude),
            "/opt/homebrew/bin/claude"
        );
        assert_eq!(cli_path_hint(&s, CliKind::Copilot), "");
    }

    #[cfg(unix)]
    #[test]
    fn writing_mode_copilot_reuses_warm_server_and_surfaces_auth_and_limit_errors() {
        use super::{ask_cli_for_writing, shutdown_on_exit, warm_cli_for_writing, writing_cli};
        use crate::settings::AppSettings;
        use meeting_core::cli_llm::{clear_limit, CliError, CliFailure, CliKind};
        use sokki_engine::cleanup::CliCleanup;
        use std::os::unix::fs::PermissionsExt;
        use std::path::Path;
        use std::time::Duration;

        let dir = std::env::temp_dir().join(format!(
            "sokki-tauri-writing-copilot-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fake_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/fake-llm-cli");
        let bin = dir.join("copilot");
        std::fs::copy(&fake_src, &bin).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mode_file = dir.join("fake-cli-mode");
        let log_file = dir.join("calls.log");
        std::fs::write(&mode_file, "ok").unwrap();
        clear_limit(&bin);

        // 1. writing_cli() resolves Copilot with configured binary/model when enabled,
        //    and returns None when writing_beta_claude is disabled.
        let mut s = AppSettings::default();
        s.writing_beta_claude = false;
        s.dictation_cleanup_cli_provider = "copilot_cli".into();
        s.dictation_cleanup_cli_model = "gpt-5.4".into();
        s.meetings.llm_provider = "copilot_cli".into();
        s.meetings.cli_path = bin.to_string_lossy().into_owned();
        assert!(writing_cli(&s).is_none());

        s.writing_beta_claude = true;
        let resolved = writing_cli(&s).expect("writing_cli should resolve Copilot");
        assert_eq!(resolved.kind, CliKind::Copilot);
        assert_eq!(resolved.binary, bin);
        assert_eq!(resolved.model, "gpt-5.4");

        // 2. Warm server is shared across multiple Writing Mode turns with zero context bleed.
        let sys = "You write a message for the person at this computer.";
        warm_cli_for_writing(&resolved);
        let r1 = ask_cli_for_writing(
            &resolved,
            sys,
            "first draft instruction",
            Duration::from_secs(15),
        )
        .expect("first writing turn");
        assert_eq!(r1, "[draft] first draft instruction");
        let r2 = ask_cli_for_writing(
            &resolved,
            sys,
            "second unrelated reply",
            Duration::from_secs(15),
        )
        .expect("second writing turn");
        assert_eq!(r2, "[draft] second unrelated reply");
        assert!(
            !r2.contains("first draft"),
            "second turn must not bleed context from first: {r2}"
        );
        shutdown_on_exit();

        let log = std::fs::read_to_string(&log_file).unwrap_or_default();
        let spawns = log.lines().filter(|l| l.contains("--server")).count();
        assert_eq!(
            spawns, 1,
            "expected exactly 1 warm Copilot spawn across writing turns, log:\n{log}"
        );

        // 3. LoggedOut surfaces as CliFailure::LoggedOut.
        std::fs::write(&mode_file, "logged_out").unwrap();
        let cli_out = CliCleanup {
            kind: CliKind::Copilot,
            binary: bin.clone(),
            model: "gpt-5.4".into(),
        };
        let err = ask_cli_for_writing(&cli_out, sys, "hello", Duration::from_secs(15))
            .expect_err("logged_out must fail");
        let cli_err = err
            .downcast_ref::<CliError>()
            .expect("expected CliError for logged_out");
        assert_eq!(cli_err.kind, CliKind::Copilot);
        assert_eq!(cli_err.failure, CliFailure::LoggedOut);
        shutdown_on_exit();

        // 4. Limit surfaces as CliFailure::Limit.
        std::fs::write(&mode_file, "limit").unwrap();
        let err = ask_cli_for_writing(&cli_out, sys, "hello", Duration::from_secs(15))
            .expect_err("limit must fail");
        let cli_err = err
            .downcast_ref::<CliError>()
            .expect("expected CliError for limit");
        assert_eq!(cli_err.kind, CliKind::Copilot);
        assert_eq!(cli_err.failure, CliFailure::Limit);

        shutdown_on_exit();
        clear_limit(&bin);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

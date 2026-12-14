//! Notices: how Sokki reports a failure that happens in the background.
//! [`raise`] is the one way to do it; see "Error notices" in `AGENTS.md` for
//! how to add one.
//!
//! A dictation notice replaces the overlay, so a failure site calls [`raise`]
//! instead of hiding it. If another session owns the overlay by then, call
//! [`raise_without_overlay`].

use crate::fix::Fix;
use crate::overlay;
use crate::tray;
use crate::tray_i18n::TrayStrings;
use log::warn;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum NoticeLevel {
    /// Nothing came out, or Sokki can't do its job.
    Error,
    /// The user got a result, but not the one they set up.
    Warning,
}

/// Each source has one slot in the store. Only dictation notices use the
/// overlay: a file job finishes while the user is doing something else, and
/// `Model` is a switch the user made in Settings or the tray.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum NoticeSource {
    Dictation,
    File,
    Model,
    Meeting,
    /// The person's own hooks (HOOKS.md).
    Hooks,
    /// A meeting's screen video ("Meeting with screen", `video/`). Its own
    /// slot, so the meeting's start and stop don't clear it.
    Screen,
    /// The notes mail after a meeting (`meeting::mail`). Its own slot, so a
    /// meeting's start doesn't clear a mail that still waits for a fix.
    Mail,
    /// The notes posted into a Slack huddle's thread (`meeting::slack`).
    Slack,
}

/// The frontend maps each code to its text in `src/lib/notices.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum NoticeCode {
    TranscriptionFailed,
    PasteFailed,
    PasteBlockedElevated,
    /// No app read the dictation from the clipboard in time (a busy Mac);
    /// it stays on the clipboard (`paste_tx`).
    PasteUnconfirmed,
    NoMicrophone,
    MicrophoneSilent,
    MicPermissionDenied,
    RecordingFailed,
    ModelLoadFailed,
    NoModelSelected,
    PostProcessFailed,
    FileTranscriptionFailed,
    FilePostProcessFailed,
    MeetingStartFailed,
    MeetingStopFailed,
    HookFailed,
    HooksConfigInvalid,
    /// The person's Claude/Codex CLI is signed out (`sokki_engine::llm::run_job`).
    CliSignedOut,
    /// Their subscription's usage limit is reached for now.
    CliLimitReached,
    /// Any other CLI failure: an error, no answer in time, unreadable output.
    CliFailed,
    /// A meeting's summary has waited 10 min for the language model or for
    /// free memory (`meeting::process`; detail "memory" or "model").
    SummaryWaiting,
    /// A "Meeting with screen" recorded without the screen (`video::
    /// screen_failed`; detail "not_allowed" or the raw error).
    ScreenNotRecorded,
    /// The notes mail didn't go out because the sign-in is gone (Gmail) or
    /// a permission is missing (`meeting::mail`); detail: the meeting's
    /// title. Comes with its fix.
    NotesNotSent,
    /// The huddle notes weren't posted: Slack signed Sokki out
    /// (`meeting::slack`); detail: the meeting's title.
    SlackNotPosted,
}

impl NoticeCode {
    fn level(self) -> NoticeLevel {
        match self {
            Self::TranscriptionFailed
            | Self::PasteFailed
            | Self::PasteBlockedElevated
            | Self::NoMicrophone
            | Self::MicrophoneSilent
            | Self::MicPermissionDenied
            | Self::RecordingFailed
            | Self::ModelLoadFailed
            | Self::NoModelSelected
            | Self::FileTranscriptionFailed
            | Self::MeetingStartFailed
            | Self::MeetingStopFailed
            // Nobody got the notes, and nothing goes until it's fixed.
            | Self::NotesNotSent
            | Self::SlackNotPosted => NoticeLevel::Error,
            // The note or dictation is there; the hook's step is not.
            Self::PasteUnconfirmed
            | Self::PostProcessFailed
            | Self::FilePostProcessFailed
            | Self::HookFailed
            | Self::HooksConfigInvalid
            // The built-in model did the job instead.
            | Self::CliSignedOut
            | Self::CliLimitReached
            | Self::CliFailed
            // The note is there; its summary isn't yet.
            | Self::SummaryWaiting
            // The meeting is there; its screen video isn't.
            | Self::ScreenNotRecorded => NoticeLevel::Warning,
        }
    }

    /// The button a notice of this code gets when its raiser gave none:
    /// the exact settings pane for a missing permission
    /// (docs/design/fix-in-place.md).
    fn fix(self, detail: Option<&str>) -> Option<Fix> {
        use crate::fix::{AppSection, SystemPane};
        let section = match self {
            Self::NoModelSelected => Some(AppSection::Models),
            Self::MicrophoneSilent | Self::NoMicrophone => Some(AppSection::Sound),
            _ => None,
        };
        if let Some(section) = section {
            return Some(Fix::OpenSection { section });
        }
        let pane = match self {
            Self::MicPermissionDenied => SystemPane::Microphone,
            Self::ScreenNotRecorded if detail == Some("not_allowed") => SystemPane::ScreenRecording,
            // The recorder's words when the microphone is off for Sokki
            // (crates/sokki-recorder, capture/engine.rs).
            Self::MeetingStartFailed if detail.is_some_and(|d| d.contains("access is denied")) => {
                SystemPane::Microphone
            }
            _ => return None,
        };
        Some(Fix::SystemSettings { pane })
    }

    /// The same `errors.*Title` string the frontend shows (see `build.rs`).
    pub fn tray_title(self, strings: &TrayStrings) -> &str {
        match self {
            Self::TranscriptionFailed => &strings.transcription_failed_title,
            Self::PasteFailed => &strings.paste_failed_title,
            Self::PasteBlockedElevated => &strings.paste_blocked_elevated_title,
            Self::PasteUnconfirmed => &strings.paste_unconfirmed_title,
            Self::NoMicrophone => &strings.no_input_device_title,
            Self::MicrophoneSilent => &strings.microphone_silent_title,
            Self::MicPermissionDenied => &strings.mic_permission_denied_title,
            Self::RecordingFailed => &strings.recording_failed_title,
            Self::ModelLoadFailed => &strings.model_load_failed_title,
            Self::NoModelSelected => &strings.no_model_selected_title,
            Self::PostProcessFailed => &strings.post_process_failed_title,
            Self::FileTranscriptionFailed => &strings.file_transcription_failed_title,
            Self::FilePostProcessFailed => &strings.file_post_process_failed_title,
            Self::MeetingStartFailed => &strings.meeting_start_failed_title,
            Self::MeetingStopFailed => &strings.meeting_stop_failed_title,
            Self::HookFailed => &strings.hook_failed_title,
            Self::HooksConfigInvalid => &strings.hooks_config_invalid_title,
            Self::CliSignedOut => &strings.cli_signed_out_title,
            Self::CliLimitReached => &strings.cli_limit_reached_title,
            Self::CliFailed => &strings.cli_failed_title,
            Self::SummaryWaiting => &strings.summary_waiting_title,
            Self::ScreenNotRecorded => &strings.screen_not_recorded_title,
            Self::NotesNotSent => &strings.notes_not_sent_title,
            Self::SlackNotPosted => &strings.slack_not_posted_title,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Notice {
    pub code: NoticeCode,
    pub level: NoticeLevel,
    pub source: NoticeSource,
    /// What only Rust knows, such as a model name or a raw error.
    pub detail: Option<String>,
    /// When the failure ends by itself (Unix seconds), such as a usage
    /// limit's reset; the frontend shows it in the person's time format.
    pub resets_at: Option<i64>,
    /// The one button that ends the problem, right in the notice
    /// (`crate::fix`, docs/design/fix-in-place.md).
    pub fix: Option<Fix>,
}

impl Notice {
    pub fn new(code: NoticeCode, source: NoticeSource) -> Self {
        Self {
            code,
            level: code.level(),
            source,
            detail: None,
            resets_at: None,
            fix: None,
        }
    }

    /// The notice's button: shown only when this computer can do it.
    pub fn with_fix(mut self, app: &AppHandle, fix: Option<Fix>) -> Self {
        self.fix = fix.and_then(|f| crate::fix::doable(app, f));
        self
    }

    pub fn with_resets_at(mut self, resets_at: Option<i64>) -> Self {
        self.resets_at = resets_at;
        self
    }

    pub fn with_detail(mut self, detail: impl Into<Option<String>>) -> Self {
        self.detail = detail.into();
        self
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Type, tauri_specta::Event)]
pub struct NoticesChanged {
    /// Every active notice, newest first.
    pub notices: Vec<Notice>,
    /// `None` when a notice was cleared.
    pub raised: Option<Notice>,
}

/// The active notices, newest first.
#[derive(Default)]
pub struct NoticeStore(Mutex<Vec<Notice>>);

impl NoticeStore {
    fn lock(&self) -> MutexGuard<'_, Vec<Notice>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn insert(active: &mut Vec<Notice>, notice: Notice) {
    remove(active, notice.source, None);
    active.insert(0, notice);
}

/// Removes the source's notice, if it has `code` when one is given. Returns
/// whether one was removed.
fn remove(active: &mut Vec<Notice>, source: NoticeSource, code: Option<NoticeCode>) -> bool {
    let before = active.len();
    active.retain(|notice| notice.source != source || code.is_some_and(|code| notice.code != code));
    active.len() != before
}

/// The notice the tray shows: the newest at the highest level.
fn headline(active: &[Notice]) -> Option<&Notice> {
    active
        .iter()
        .find(|notice| notice.level == NoticeLevel::Error)
        .or(active.first())
}

/// Sent under the store's lock, so the last event always matches the store.
fn publish(app: &AppHandle, active: &[Notice], raised: Option<Notice>) {
    let event = NoticesChanged {
        notices: active.to_vec(),
        raised,
    };
    if let Err(e) = event.emit(app) {
        warn!("Failed to emit notices-changed: {e}");
    }
}

/// Replaces the source's previous notice. A dictation notice also replaces the
/// overlay.
pub fn raise(app: &AppHandle, notice: Notice) {
    if crate::test_mic::active() {
        log::info!(
            "Test mode: notice {:?} ({:?}) raised, detail {:?}",
            notice.code,
            notice.source,
            notice.detail
        );
    }
    if notice.source == NoticeSource::Dictation {
        overlay::show_overlay_notice(app, &notice);
    }
    raise_without_overlay(app, notice);
}

/// [`raise`] for a failure that isn't the session on the overlay, such as a
/// late paste from an earlier one.
pub fn raise_without_overlay(app: &AppHandle, mut notice: Notice) {
    if notice.fix.is_none() {
        notice.fix = notice
            .code
            .fix(notice.detail.as_deref())
            .and_then(|f| crate::fix::doable(app, f));
    }
    // Code and source only: the detail may hold a raw error. Night tests
    // read this to tell a notice from a silent failure.
    log::info!("Notice raised: {:?} ({:?})", notice.code, notice.source);
    {
        let store = app.state::<NoticeStore>();
        let mut active = store.lock();
        insert(&mut active, notice.clone());
        publish(app, &active, Some(notice));
    }
    tray::refresh_tray_icon(app);
}

/// Call when `source` next succeeds, before raising anything about that run.
pub fn clear(app: &AppHandle, source: NoticeSource) {
    clear_matching(app, source, None);
}

/// Clears the source's notice, but only if it has `code` when one is given.
pub fn clear_matching(app: &AppHandle, source: NoticeSource, code: Option<NoticeCode>) {
    let cleared = {
        let store = app.state::<NoticeStore>();
        let mut active = store.lock();
        let cleared = remove(&mut active, source, code);
        if cleared {
            publish(app, &active, None);
        }
        cleared
    };
    if cleared {
        tray::refresh_tray_icon(app);
    }
}

/// Clears every notice whose button was `fix`: the sign-in is back.
pub fn clear_fixed(app: &AppHandle, fix: &Fix) {
    let cleared = {
        let store = app.state::<NoticeStore>();
        let mut active = store.lock();
        let before = active.len();
        active.retain(|n| n.fix.as_ref() != Some(fix));
        let cleared = active.len() != before;
        if cleared {
            publish(app, &active, None);
        }
        cleared
    };
    if cleared {
        tray::refresh_tray_icon(app);
    }
}

pub fn tray_headline(app: &AppHandle) -> Option<Notice> {
    let store = app.state::<NoticeStore>();
    let active = store.lock();
    headline(&active).cloned()
}

#[tauri::command]
#[specta::specta]
pub fn get_active_notices(store: State<'_, NoticeStore>) -> Vec<Notice> {
    store.lock().clone()
}

/// The user is done with a notice. Matching the code leaves alone a newer
/// notice that replaced it after the user's view was drawn.
#[tauri::command]
#[specta::specta]
pub fn dismiss_notice(app: AppHandle, source: NoticeSource, code: NoticeCode) {
    clear_matching(&app, source, Some(code));
}

/// Hides the overlay notice; it stays active in the tray and footer.
#[tauri::command]
#[specta::specta]
pub fn dismiss_overlay_notice(app: AppHandle) {
    overlay::dismiss_overlay_notice(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dictation(code: NoticeCode) -> Notice {
        Notice::new(code, NoticeSource::Dictation)
    }

    fn file(code: NoticeCode) -> Notice {
        Notice::new(code, NoticeSource::File)
    }

    #[test]
    fn each_source_keeps_only_its_newest_notice_newest_first() {
        let mut active = Vec::new();
        insert(&mut active, dictation(NoticeCode::PasteFailed));
        insert(&mut active, file(NoticeCode::FileTranscriptionFailed));
        insert(&mut active, dictation(NoticeCode::PostProcessFailed));

        assert_eq!(
            active,
            vec![
                dictation(NoticeCode::PostProcessFailed),
                file(NoticeCode::FileTranscriptionFailed),
            ]
        );
    }

    #[test]
    fn a_missing_permission_brings_its_settings_pane() {
        use crate::fix::SystemPane;
        assert_eq!(
            NoticeCode::MicPermissionDenied.fix(None),
            Some(Fix::SystemSettings {
                pane: SystemPane::Microphone
            })
        );
        assert_eq!(
            NoticeCode::ScreenNotRecorded.fix(Some("not_allowed")),
            Some(Fix::SystemSettings {
                pane: SystemPane::ScreenRecording
            })
        );
        assert_eq!(NoticeCode::ScreenNotRecorded.fix(Some("raw error")), None);
        assert_eq!(NoticeCode::PasteFailed.fix(None), None);
    }

    #[test]
    fn no_model_selected_is_an_error() {
        assert_eq!(NoticeCode::NoModelSelected.level(), NoticeLevel::Error);
    }

    #[test]
    fn clearing_removes_only_that_source() {
        let mut active = vec![file(NoticeCode::FileTranscriptionFailed)];

        assert!(!remove(&mut active, NoticeSource::Dictation, None));
        assert!(remove(&mut active, NoticeSource::File, None));
        assert!(active.is_empty());
    }

    #[test]
    fn dismissing_spares_a_newer_notice_from_the_same_source() {
        let mut active = vec![dictation(NoticeCode::PasteFailed)];

        let stale = Some(NoticeCode::PostProcessFailed);
        assert!(!remove(&mut active, NoticeSource::Dictation, stale));
        assert_eq!(active, vec![dictation(NoticeCode::PasteFailed)]);

        let shown = Some(NoticeCode::PasteFailed);
        assert!(remove(&mut active, NoticeSource::Dictation, shown));
        assert!(active.is_empty());
    }

    #[test]
    fn headline_prefers_an_older_error_to_a_newer_warning() {
        let mut active = Vec::new();
        assert_eq!(headline(&active), None);

        insert(&mut active, file(NoticeCode::FileTranscriptionFailed));
        insert(&mut active, dictation(NoticeCode::PostProcessFailed));
        assert_eq!(
            headline(&active),
            Some(&file(NoticeCode::FileTranscriptionFailed))
        );
    }
}

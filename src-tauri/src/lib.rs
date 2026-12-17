mod accessibility;
mod actions;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod apple_intelligence;
mod audio_feedback;
pub mod audio_toolkit;
mod auto_update;
mod autocorrect;
mod autostart;
pub mod brand;
mod catalog;
mod chinese_script;
pub mod cli;
#[cfg(windows)]
mod cli_path;
mod clipboard;
mod coach;
mod commands;
mod config_watch;
mod dictation_cleanup;
mod dictionary;
pub mod engine_supervisor;
mod fix;
mod floating;
mod helpers;
mod hooks;
mod hover_timer;
mod input;
mod instant_paste;
mod journal;
mod language_detection;
mod languages;
mod learn_words;
mod legacy_data;
mod llm_client;
#[cfg(any(target_os = "macos", windows))]
mod local_api;
mod local_index;
mod machine;
mod machine_profile;
mod managers;
mod meaning_index;
pub mod meeting;
mod memory;
mod milestones;
mod model_offer;
mod notes_space;
mod notices;
mod optin;
mod overlay;
mod paste_tx;
mod pointer;
pub mod portable;
#[cfg(target_os = "linux")]
mod primary_selection;
#[cfg(target_os = "macos")]
mod quit;
mod secrets;
mod secure_input;
mod settings;
mod shortcut;
mod signal_handle;
mod system_languages;
mod test_mic;
mod transcription_coordinator;
mod transcription_hook;
mod tray;
mod tray_i18n;
mod typo_share;
mod usage;
mod utils;
#[cfg(meetings)]
pub mod video;
pub mod voice_data;
pub mod webkit_renderer;
mod window_frame;
mod word_judge;
mod word_lists;
mod writing;

pub use cli::CliArgs;
#[cfg(debug_assertions)]
use specta_typescript::{BigIntExportBehavior, Typescript};
use tauri_specta::{collect_commands, collect_events, Builder};
#[cfg(target_os = "linux")]
pub use utils::apply_sokki_gdk_backend;
pub use utils::env_flag_enabled;
#[cfg(target_os = "linux")]
pub use utils::{disable_gamescope_wsi_layer, gamescope_wsi_disabled_by_sokki};

use env_filter::Builder as EnvFilterBuilder;
use managers::audio::AudioRecordingManager;
use managers::history::HistoryManager;
use managers::model::ModelManager;
use managers::transcription::TranscriptionManager;
use managers::transcription_jobs::TranscriptionJobManager;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;
use tauri::image::Image;
pub use transcription_coordinator::TranscriptionCoordinator;

use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Listener, Manager};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_log::{Builder as LogBuilder, RotationStrategy, Target, TargetKind};

use crate::settings::get_settings;

// Global atomic to store the file log level filter
// We use u8 to store the log::LevelFilter as a number
pub static FILE_LOG_LEVEL: AtomicU8 = AtomicU8::new(log::LevelFilter::Debug as u8);

/// When `true`, log records are also forwarded to the webview via the
/// `log://log` event for the debug panel's live log viewer. Gated on debug
/// mode — the live log viewer is its only consumer and only exists in debug
/// mode — so normal runs never broadcast log records (which can include file
/// paths or transcribed text) onto the frontend event bus. Synced at startup
/// and whenever debug mode is toggled (see `shortcut::change_debug_mode_setting`).
pub static WEBVIEW_LOG_STREAMING: AtomicBool = AtomicBool::new(false);

fn level_filter_from_u8(value: u8) -> log::LevelFilter {
    match value {
        0 => log::LevelFilter::Off,
        1 => log::LevelFilter::Error,
        2 => log::LevelFilter::Warn,
        3 => log::LevelFilter::Info,
        4 => log::LevelFilter::Debug,
        5 => log::LevelFilter::Trace,
        _ => log::LevelFilter::Trace,
    }
}

fn build_console_filter() -> env_filter::Filter {
    let mut builder = EnvFilterBuilder::new();

    match std::env::var("RUST_LOG") {
        Ok(spec) if !spec.trim().is_empty() => {
            if let Err(err) = builder.try_parse(&spec) {
                log::warn!(
                    "Ignoring invalid RUST_LOG value '{}': {}. Falling back to info-level console logging",
                    spec,
                    err
                );
                builder.filter_level(log::LevelFilter::Info);
            }
        }
        _ => {
            builder.filter_level(log::LevelFilter::Info);
        }
    }

    builder.build()
}

pub(crate) fn show_main_window(app: &AppHandle) {
    // Test mode (SOKKI_TEST_MIC) runs without a window: nothing of it may
    // appear on Robin's screen, a permissions screen included (2026-11-20:
    // a Sokki Test without Accessibility kept showing one).
    if test_mic::active() {
        // SOKKI_TEST_WINDOW=1: the window exists for Accessibility-driven
        // tests but far off every screen and never focused, so tests run
        // while Robin works (scripts/night/*, Robin 2026-11-30).
        if test_mic::window() {
            if let Some(w) = app.get_webview_window("main") {
                floating::park_off_screen(&w);
                let _ = w.show();
                log::info!("Test mode: the main window is off-screen, for Accessibility tests");
            }
            return;
        }
        // SOKKI_TEST_SHOW_MAIN=1: the window shows on screen, unfocused, to
        // be filmed window by window (the demo video for Google's review).
        if std::env::var_os("SOKKI_TEST_SHOW_MAIN").is_some_and(|v| !v.is_empty()) {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                log::info!("Test mode: the main window shows, for a recording");
            }
            return;
        }
        log::info!("Test mode: the main window stays hidden");
        return;
    }
    if let Some(main_window) = app.get_webview_window("main") {
        if let Err(e) = main_window.unminimize() {
            log::error!("Failed to unminimize webview window: {}", e);
        }
        if let Err(e) = main_window.show() {
            log::error!("Failed to show webview window: {}", e);
        }
        if let Err(e) = main_window.set_focus() {
            log::error!("Failed to focus webview window: {}", e);
        }
        #[cfg(target_os = "macos")]
        {
            if let Err(e) = app.set_activation_policy(tauri::ActivationPolicy::Regular) {
                log::error!("Failed to set activation policy to Regular: {}", e);
            }
        }
        return;
    }

    let webview_labels = app.webview_windows().keys().cloned().collect::<Vec<_>>();
    log::error!(
        "Main window not found. Webview labels: {:?}",
        webview_labels
    );
}

/// The main window on screen, behind other apps and without bringing Sokki
/// forward: how it comes back after an update when it was open but not in
/// front (`window_frame::Comeback`). Main thread.
fn show_main_window_behind(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    if !test_mic::active() {
        if let Some(w) = app.get_webview_window("main") {
            if let Ok(ptr) = w.ns_window() {
                // SAFETY: the live NSWindow behind `w`, on the main thread.
                unsafe { &*(ptr as *const objc2_app_kit::NSWindow) }.orderBack(None);
                return;
            }
        }
    }
    show_main_window(app);
}

/// Choose the macOS activation policy the process *launches* with.
///
/// Must run between `build()` and `run()`: that is the only point where
/// `App::set_activation_policy` sets tao's initial policy, which
/// `applicationDidFinishLaunching` then applies directly. Calling the
/// `AppHandle` variant from `setup` (which Tauri runs on `RunEvent::Ready`,
/// i.e. after launch) is instead a runtime Regular → Accessory demotion of an
/// already-activated foreground app — the transition Apple documents as
/// unreliable, and what left a Dock icon behind for start-hidden and
/// login-item launches on macOS 26+ (#1787). Launching as Accessory avoids the
/// transition entirely; showing the window later promotes to Regular, which is
/// the supported direction.
///
/// Mirrors the show-window decision in `setup`: the app launches without a
/// Dock icon only when it will start hidden (setting, `--start-hidden`, or back
/// after an update with the window closed) AND a tray icon is available
/// (setting and not `--no-tray`). With no tray the Dock
/// icon stays as the only way back into the app (#903). Headless one-shot
/// runs are left alone.
#[cfg(target_os = "macos")]
fn apply_startup_activation_policy(app: &mut tauri::App, headless_mode: bool) {
    if headless_mode {
        return;
    }

    let cli_args = app.state::<CliArgs>().inner().clone();
    let settings = settings::get_settings(app.handle());

    let should_hide = settings.start_hidden || cli_args.start_hidden;
    let tray_available = settings.show_tray_icon && !cli_args.no_tray;

    // Test mode shows nothing, not even a Dock icon.
    if test_mic::active() {
        app.set_activation_policy(tauri::ActivationPolicy::Accessory);
        return;
    }
    let closed_before = window_frame::comeback(app.handle()) == window_frame::Comeback::Closed;
    if (should_hide || closed_before) && tray_available {
        log::info!("Starting hidden with tray available: launching as Accessory (no Dock icon)");
        app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    }
}

#[allow(unused_variables)]
fn should_force_show_permissions_window(app: &AppHandle) -> bool {
    #[cfg(target_os = "windows")]
    {
        let model_manager = app.state::<Arc<ModelManager>>();
        let has_downloaded_models = model_manager
            .get_available_models()
            .iter()
            .any(|model| model.is_downloaded);

        if !has_downloaded_models {
            return false;
        }

        let status = commands::audio::get_windows_microphone_permission_status();
        if status.supported && status.overall_access == commands::audio::PermissionAccess::Denied {
            log::info!(
                "Windows microphone permissions are denied; forcing main window visible for onboarding"
            );
            return true;
        }
    }

    false
}

fn initialize_core_logic(app_handle: &AppHandle) {
    // Note: Enigo (keyboard/mouse simulation) is NOT initialized here.
    // The frontend is responsible for calling the `initialize_enigo` command
    // after onboarding completes. This avoids triggering permission dialogs
    // on macOS before the user is ready.

    // Initialize the managers. The audio recorder receives the streaming router
    // explicitly, so always-on microphone startup can wire live-preview frames
    // even before Tauri state is populated.
    // The vocabulary swap's guard; loads in the background.
    word_lists::start(app_handle);
    let model_manager =
        Arc::new(ModelManager::new(app_handle).expect("Failed to initialize model manager"));
    let transcription_manager = Arc::new(
        TranscriptionManager::new(app_handle, model_manager.clone())
            .expect("Failed to initialize transcription manager"),
    );
    let recording_manager = Arc::new(
        AudioRecordingManager::new(app_handle, transcription_manager.stream_router())
            .expect("Failed to initialize recording manager"),
    );
    let history_manager =
        Arc::new(HistoryManager::new(app_handle).expect("Failed to initialize history manager"));

    // Add managers to Tauri's managed state
    app_handle.manage(recording_manager.clone());
    app_handle.manage(model_manager.clone());
    app_handle.manage(transcription_manager.clone());
    app_handle.manage(history_manager.clone());
    #[cfg(meetings)]
    {
        app_handle.manage(Arc::new(meeting::MeetingManager::default()));
        let meetings_root = app_handle
            .path()
            .app_data_dir()
            .unwrap_or_else(|_| std::env::temp_dir())
            .join("meetings");
        match meeting::store::MeetingStore::open(&meetings_root) {
            Ok(store) => {
                app_handle.manage(Arc::new(store));
            }
            Err(e) => {
                log::error!("Meeting store unavailable ({e:#}); using a temporary one");
                let tmp = std::env::temp_dir().join("sokki");
                app_handle.manage(Arc::new(
                    meeting::store::MeetingStore::open(&tmp).expect("temporary meeting store"),
                ));
            }
        }
        app_handle.manage(Arc::new(meeting::detect::DetectState::default()));
        app_handle.manage(Arc::new(meeting::chat_notice::ChatNoticeState::default()));
        app_handle.manage(Arc::new(meeting::slack::SlackState::default()));
        #[cfg(meetings)]
        app_handle.manage(Arc::new(video::VideoManager::default()));
    }
    app_handle.manage(tray::TrayState::new());
    app_handle.manage(TranscriptionJobManager::new(app_handle));

    config_watch::start(app_handle);
    meeting::memguard::start(app_handle);
    usage::init(app_handle);
    optin::init(app_handle);
    voice_data::start_notice_watch(app_handle.clone());
    model_offer::start(app_handle.clone());
    // The person's hooks (HOOKS.md), after the meeting store exists.
    hooks::start(app_handle);

    #[cfg(meetings)]
    {
        meeting::detect::sync_with_settings(app_handle);
        meeting::auto::spawn(app_handle);
        meeting::gcal_account::spawn(app_handle);
        meeting::reminder::spawn(app_handle);
        meeting::before_hooks::spawn(app_handle);
        // Notes mails planned before a quit go out once they're due.
        meeting::mail::start(app_handle);
        // One person, one name: joins first-name and full-name records of
        // the same person (meeting/voices.rs), then brings older meetings
        // up to date (calendar event, speakers a known voice names), off
        // the start path.
        let handle = app_handle.clone();
        std::thread::spawn(move || {
            meeting::voices::join_name_variants(&handle);
            meeting::voices::enrich_meetings(&handle);
            // What the privacy choices no longer keep (30 days passed, a
            // settings file edited while Sokki was closed).
            voice_data::apply_meeting_clips(&handle);
            meeting::voices::forget_other_voices(&handle);
        });
        // Speakers' samples go when their time is up; clips from meetings
        // after 30 days. Checked every hour.
        let handle = app_handle.clone();
        std::thread::spawn(move || loop {
            meeting::process::delete_old_samples(&handle);
            voice_data::apply_meeting_clips(&handle);
            std::thread::sleep(std::time::Duration::from_secs(3600));
        });
        // A click on one of Sokki's banners opens its window. (Windows:
        // a toast's click launches Sokki, and single-instance shows it.)
        #[cfg(target_os = "macos")]
        {
            let handle = app_handle.clone();
            meeting::notify_macos::on_click(move || {
                let app = handle.clone();
                let _ = handle.run_on_main_thread(move || show_main_window(&app));
            });
        }
        meeting::process::apply_retention(app_handle);
        meeting::process::set_builtin_llm_paths(app_handle);
        meeting::process::move_to_gemma(app_handle);
        meeting::resume_interrupted(app_handle);
        #[cfg(meetings)]
        {
            video::resume(app_handle);
            video::apply_retention(app_handle);
        }
        meeting::process::retry_summaries(app_handle);
        meeting::phone_link::start_if_enabled(app_handle);
        meeting::slack::keep_alive(app_handle);
        // The `sokki` command line: the socket API, and the index it
        // searches brought up to date in the background.
        #[cfg(any(target_os = "macos", windows))]
        local_api::start(app_handle);
        #[cfg(windows)]
        cli_path::ensure(app_handle);
        local_index::refresh(app_handle);
        commands::search::test_on_start(app_handle);
    }

    // Note: Shortcuts are NOT initialized here.
    // The frontend is responsible for calling the `initialize_shortcuts` command
    // after permissions are confirmed (on macOS) or after onboarding completes.
    // This matches the pattern used for Enigo initialization.

    // Set up signal handlers for toggling transcription. On Linux, SIGUSR1 is
    // deliberately not handled — it belongs to WebKitGTK's garbage collector
    // (#1660) — see signal_handle.rs.
    #[cfg(unix)]
    signal_handle::setup_signal_handler(app_handle.clone());
    test_mic::drive(app_handle);
    #[cfg(target_os = "macos")]
    utils::log_accessibility_at_launch();

    // The macOS activation policy for a start-hidden launch is applied before
    // the event loop runs (see `apply_startup_activation_policy`), not here:
    // by the time `setup` runs the app has already launched as a Regular
    // (Dock) app, and demoting it at runtime is unreliable (#1787).

    // Get the current theme to set the appropriate initial icon
    let initial_theme = tray::get_current_theme(app_handle);

    // Choose the appropriate initial icon based on theme
    let initial_icon_path = tray::get_icon_path(initial_theme, tray::TrayIconState::Idle, false);

    let mut tray_builder = TrayIconBuilder::new()
        .icon(
            Image::from_path(
                app_handle
                    .path()
                    .resolve(initial_icon_path, tauri::path::BaseDirectory::Resource)
                    .unwrap(),
            )
            .unwrap(),
        )
        .tooltip(tray::tray_tooltip())
        .icon_as_template(true);

    // Windows notification-area convention: left click opens the app, right click
    // shows the menu. Elsewhere (macOS menu bar, Linux) the menu stays on left click.
    #[cfg(target_os = "windows")]
    {
        tray_builder = tray_builder
            .show_menu_on_left_click(false)
            .on_tray_icon_event(|tray, event| {
                use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
                let opens_window = matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    }
                );
                if opens_window {
                    show_main_window(tray.app_handle());
                }
            });
    }
    #[cfg(not(target_os = "windows"))]
    {
        tray_builder = tray_builder.show_menu_on_left_click(true);
    }

    let tray = tray_builder
        .on_menu_event(|app, event| match event.id.as_ref() {
            "settings" => {
                show_main_window(app);
            }
            "secure_input_warning" => {
                // Full explanation lives in the settings-window banner
                show_main_window(app);
            }
            "notice" => {
                // The window lists the notices; the footer that held them is
                // gone since 2026-11-23, so the window opens the list itself.
                show_main_window(app);
                let _ = app.emit("show-notices", ());
            }
            "check_updates" => {
                let settings = settings::get_settings(app);
                if settings::update_checks_effectively_enabled(&settings) {
                    show_main_window(app);
                    let _ = app.emit("check-for-updates", ());
                }
            }
            "copy_last_transcript" => {
                tray::copy_last_transcript(app);
            }
            #[cfg(meetings)]
            "meeting_toggle" => {
                meeting::toggle_meeting(app, "the menu bar menu");
            }
            "unload_model" => {
                let transcription_manager = app.state::<Arc<TranscriptionManager>>();
                if !transcription_manager.is_model_loaded() {
                    log::warn!("No model is currently loaded.");
                    return;
                }
                if let Err(e) = transcription_manager.ensure_model_unlocked() {
                    log::warn!("{}", e);
                    return;
                }
                transcription_manager.request_unload();
                log::info!("Model unloaded via tray.");
            }
            "cancel" => {
                use crate::utils::cancel_current_operation;

                // Use centralized cancellation that handles all operations
                cancel_current_operation(app);
            }
            "quit" => {
                app.exit(0);
            }
            id if id.starts_with("model_select:") => {
                let model_id = id.strip_prefix("model_select:").unwrap().to_string();
                let current_model = settings::get_settings(app).selected_model;
                if model_id == current_model {
                    return;
                }
                let app_clone = app.clone();
                std::thread::spawn(move || {
                    match commands::models::switch_active_model(&app_clone, &model_id) {
                        Ok(()) => {
                            log::info!("Model switched to {} via tray.", model_id);
                        }
                        Err(e) => {
                            log::error!("Failed to switch model via tray: {}", e);
                        }
                    }
                    tray::update_tray_menu(&app_clone);
                });
            }
            id if id.starts_with("language_select:") => {
                let language = id.strip_prefix("language_select:").unwrap().to_string();
                if let Err(e) =
                    shortcut::change_selected_language_setting(app.clone(), language.clone())
                {
                    log::error!("Failed to switch language via tray: {}", e);
                    return;
                }
                log::info!("Language switched to {} via tray.", language);
                tray::rebuild_tray_menu(app);
            }
            _ => {}
        })
        .build(app_handle)
        .unwrap();
    app_handle.manage(tray);

    // Initialize tray menu with idle state
    tray::update_tray_menu(app_handle);

    // Apply show_tray_icon setting
    let settings = settings::get_settings(app_handle);
    overlay::set_tall_live(dictation_cleanup::active(app_handle));
    if !settings.show_tray_icon {
        tray::set_tray_visibility(app_handle, false);
    }

    // Refresh tray menu when model state changes
    let app_handle_for_listener = app_handle.clone();
    app_handle.listen("model-state-changed", move |_| {
        tray::update_tray_menu(&app_handle_for_listener);
    });
    // A download or delete can change what the language submenu offers (the
    // language detector arriving makes Auto usable).
    for event in ["model-download-complete", "model-deleted"] {
        let app_handle_for_listener = app_handle.clone();
        app_handle.listen(event, move |_| {
            tray::update_tray_menu(&app_handle_for_listener);
        });
    }

    // Apply the autostart preference (SMAppService login item on macOS 13+,
    // tauri-plugin-autostart elsewhere)
    autostart::apply_autostart(app_handle, settings.autostart_enabled);

    // Create the recording overlay window (hidden by default)
    utils::create_recording_overlay(app_handle);

    auto_update::start(app_handle);
}

#[tauri::command]
#[specta::specta]
fn trigger_update_check(app: AppHandle) -> Result<(), String> {
    let settings = settings::get_settings(&app);
    if !settings::update_checks_effectively_enabled(&settings) {
        return Ok(());
    }
    app.emit("check-for-updates", ())
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
fn show_main_window_command(app: AppHandle) -> Result<(), String> {
    show_main_window(&app);
    Ok(())
}

/// Convert an unexpected panic on the headless worker into a normal CLI
/// failure. Without this guard the Tauri event loop remains alive after the
/// worker exits, leaving `--transcribe-file` hung indefinitely.
fn run_headless_guarded<F>(operation: F) -> i32
where
    F: FnOnce() -> i32,
{
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(operation)) {
        Ok(code) => code,
        Err(payload) => {
            let message = if let Some(message) = payload.downcast_ref::<&str>() {
                (*message).to_string()
            } else if let Some(message) = payload.downcast_ref::<String>() {
                message.clone()
            } else {
                "unknown panic".to_string()
            };
            eprintln!("error: headless transcription panicked: {message}");
            1
        }
    }
}

#[cfg(test)]
mod headless_guard_tests {
    use super::run_headless_guarded;

    #[test]
    fn preserves_normal_exit_codes() {
        assert_eq!(run_headless_guarded(|| 2), 2);
    }

    #[test]
    fn converts_worker_panics_to_runtime_failures() {
        assert_eq!(run_headless_guarded(|| panic!("simulated failure")), 1);
    }
}

/// Headless one-shot transcription for the `--transcribe-file` / `--list-devices`
/// path. Drives the same `TranscriptionManager::transcribe` the app uses; no
/// mic, no VAD, no download. Returns a process exit code (0 ok, 1 runtime
/// failure, 2 bad input/usage).
fn run_headless_transcription(app: &AppHandle, args: &CliArgs) -> i32 {
    use std::time::Instant;

    // --list-devices: print registered compute devices (with indices) and exit.
    // Useful on multi-GPU machines to discover the index for --device-index.
    if args.list_devices {
        let tm = app.state::<Arc<TranscriptionManager>>();
        let devices = match crate::managers::transcription::describe_compute_devices(&tm) {
            Ok(devices) => devices,
            Err(e) => {
                eprintln!("error: {}", e);
                return 1;
            }
        };
        if devices.is_empty() {
            println!("No transcribe-cpp compute devices registered.");
        } else {
            println!("transcribe-cpp compute devices:");
            for d in &devices {
                println!("  {}", d);
            }
        }
        if args.transcribe_file.is_none() {
            return 0;
        }
    }

    // --list-models: print the model registry (catalog + on-disk + custom) with
    // their ids — the same ids `--model` accepts — then exit. `--json` emits the
    // full ModelInfo array for scripting.
    if args.list_models {
        let model_manager = app.state::<Arc<ModelManager>>();
        let models = model_manager.get_available_models();
        if args.json {
            match serde_json::to_string_pretty(&models) {
                Ok(s) => println!("{}", s),
                Err(e) => {
                    eprintln!("error: failed to serialize models: {}", e);
                    return 1;
                }
            }
        } else if models.is_empty() {
            println!("No models available.");
        } else {
            println!("Available models (✓ = installed):");
            let width = models.iter().map(|m| m.id.len()).max().unwrap_or(0);
            for m in &models {
                let mark = if m.is_downloaded { "✓" } else { " " };
                let rec = if m.is_recommended {
                    "  [recommended]"
                } else {
                    ""
                };
                println!(
                    "  {}  {:<width$}  {}{}",
                    mark,
                    m.id,
                    m.name,
                    rec,
                    width = width
                );
            }
        }
        if args.transcribe_file.is_none() {
            return 0;
        }
    }

    let Some(wav) = args.transcribe_file.clone() else {
        return 0;
    };

    // read_wav_samples reads 16-bit int samples and does no validation; the app
    // only ever saves 16 kHz mono 16-bit PCM, so reject anything else rather than
    // transcribe garbage / mis-time / mis-decode.
    match hound::WavReader::open(&wav) {
        Ok(reader) => {
            let spec = reader.spec();
            if spec.sample_rate != 16_000
                || spec.channels != 1
                || spec.bits_per_sample != 16
                || spec.sample_format != hound::SampleFormat::Int
            {
                eprintln!(
                    "error: expected 16 kHz mono 16-bit PCM WAV, got {} Hz / {} ch / {}-bit {:?}",
                    spec.sample_rate, spec.channels, spec.bits_per_sample, spec.sample_format
                );
                return 2;
            }
        }
        Err(e) => {
            eprintln!("error: cannot open {}: {}", wav.display(), e);
            return 2;
        }
    }

    let samples = match crate::audio_toolkit::read_wav_samples(&wav) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: failed to read {}: {}", wav.display(), e);
            return 2;
        }
    };
    let audio_secs = samples.len() as f64 / 16_000.0;

    let tm = app.state::<Arc<TranscriptionManager>>();

    let model_id = args
        .model
        .clone()
        .unwrap_or_else(|| get_settings(app).selected_model);
    if model_id.is_empty() {
        eprintln!("error: no model selected (pass --model or pick one in the app)");
        return 2;
    }

    // --device-index hard-selects a compute device by its --list-devices registry
    // index (transcribe-cpp / whisper-family models only; not persisted). Omit it
    // to use the persisted accelerator setting.
    let device_index = args.device_index;
    let requested_device = match device_index {
        Some(idx) => format!("index {}", idx),
        None => "settings".to_string(),
    };

    // Cold load (timed).
    let load_start = Instant::now();
    if let Err(e) = tm.load_model_with_device(&model_id, device_index) {
        eprintln!("error: load_model('{}') failed: {}", model_id, e);
        return 1;
    }
    let load_ms = load_start.elapsed().as_millis() as u64;
    let bound_backend = tm.current_backend();

    let runs = args.repeat.unwrap_or(1).max(1);
    let mut times_ms: Vec<u64> = Vec::new();
    let mut text = String::new();
    for i in 0..runs {
        // If the model's unload-timeout is "Immediately", transcribe() unloads
        // the engine after each run; reload (untimed) so repeats keep working
        // and the inference timing below stays clean.
        if !tm.is_model_loaded() {
            if let Err(e) = tm.load_model_with_device(&model_id, device_index) {
                eprintln!("error: reload before run {} failed: {}", i + 1, e);
                return 1;
            }
        }
        let t = Instant::now();
        match tm.transcribe(samples.clone()) {
            Ok(out) => text = out,
            Err(e) => {
                eprintln!("error: transcribe failed: {}", e);
                return 1;
            }
        }
        times_ms.push(t.elapsed().as_millis() as u64);
    }
    let best_ms = times_ms.iter().copied().min().unwrap_or(0);
    let rtf = if best_ms > 0 {
        audio_secs / (best_ms as f64 / 1000.0)
    } else {
        0.0
    };

    if args.json {
        println!(
            "{}",
            serde_json::json!({
                "model": model_id,
                "requested_device": requested_device,
                "bound_backend": bound_backend,
                "audio_secs": audio_secs,
                "load_ms": load_ms,
                "transcribe_ms": times_ms,
                "best_ms": best_ms,
                "rtf": rtf,
                "text": text,
            })
        );
    } else {
        println!(
            "model={} device={} backend={} audio={:.2}s load={}ms best={}ms rtf={:.2}x",
            model_id,
            requested_device,
            bound_backend.as_deref().unwrap_or("?"),
            audio_secs,
            load_ms,
            best_ms,
            rtf,
        );
        println!("text: {}", text);
    }
    0
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
/// The default settings as pretty JSON (`--print-default-settings`).
pub fn default_settings_json() -> String {
    serde_json::to_string_pretty(&settings::get_default_settings()).unwrap_or_default()
}

pub fn run(cli_args: CliArgs) {
    // Toasts and the taskbar button belong to the installed Sokki.
    #[cfg(target_os = "windows")]
    meeting::notify_windows::set_app_id();

    // Avoid ggml-metal residency-set teardown assertions when a native engine
    // outlives the Tauri shutdown sequence (#1902). This must happen before
    // transcribe-cpp initializes its Metal device. Advanced users can restore
    // upstream residency behavior with SOKKI_METAL_RESIDENCY=1.
    #[cfg(target_os = "macos")]
    if std::env::var("SOKKI_METAL_RESIDENCY").as_deref() == Ok("1") {
        // ggml treats GGML_METAL_NO_RESIDENCY as presence-based, so remove an
        // inherited value as well when explicitly opting back in.
        std::env::remove_var("GGML_METAL_NO_RESIDENCY");
    } else {
        std::env::set_var("GGML_METAL_NO_RESIDENCY", "1");
    }

    // Pin glibc's dynamic mmap threshold before the first large allocation,
    // so per-dictation transient buffers are returned to the OS on free
    // instead of accumulating in malloc arenas (#1792). No-op off Linux/glibc.
    memory::init_allocator();

    // Detect portable mode before anything else
    portable::init();

    // Before anything opens the data folder: carry it over from the old
    // bundle id (legacy_data.rs).
    let context = tauri::generate_context!();
    legacy_data::migrate(&context.config().identifier);

    // Parse console logging directives from RUST_LOG, falling back to info-level logging
    // when the variable is unset
    let console_filter = build_console_filter();

    let specta_builder = Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            shortcut::change_binding,
            shortcut::reset_binding,
            shortcut::change_shortcut_activation_setting,
            shortcut::change_hold_threshold_ms_setting,
            shortcut::change_audio_feedback_setting,
            shortcut::change_audio_feedback_volume_setting,
            shortcut::change_sound_theme_setting,
            shortcut::change_theme_setting,
            shortcut::change_start_hidden_setting,
            shortcut::change_autostart_setting,
            shortcut::change_translate_to_english_setting,
            shortcut::change_selected_language_setting,
            shortcut::change_spoken_languages_setting,
            shortcut::change_overlay_position_setting,
            shortcut::change_overlay_style_setting,
            shortcut::change_debug_mode_setting,
            shortcut::change_word_correction_threshold_setting,
            shortcut::change_extra_recording_buffer_setting,
            shortcut::change_language_detection_setting,
            shortcut::change_language_detection_window_setting,
            shortcut::change_paste_delay_ms_setting,
            shortcut::change_paste_delay_after_ms_setting,
            shortcut::change_reliable_paste_setting,
            shortcut::change_paste_method_setting,
            shortcut::get_available_typing_tools,
            shortcut::change_typing_tool_setting,
            shortcut::change_external_script_path_setting,
            shortcut::change_clipboard_handling_setting,
            shortcut::change_auto_submit_setting,
            shortcut::change_auto_submit_key_setting,
            shortcut::change_post_process_enabled_setting,
            shortcut::change_experimental_enabled_setting,
            shortcut::change_post_process_base_url_setting,
            shortcut::change_post_process_api_format_setting,
            shortcut::change_post_process_api_key_setting,
            shortcut::change_post_process_model_setting,
            shortcut::set_post_process_provider,
            shortcut::fetch_post_process_models,
            shortcut::add_post_process_prompt,
            shortcut::update_post_process_prompt,
            shortcut::delete_post_process_prompt,
            shortcut::set_post_process_selected_prompt,
            shortcut::update_custom_words,
            journal::journal_stats,
            journal::journal_open_folder,
            journal::journal_delete_all,
            journal::change_keep_what_i_write_setting,
            learn_words::vocabulary_forget_learned,
            learn_words::vocabulary_forget_heard_as,
            learn_words::change_learn_words_setting,
            shortcut::suspend_all_bindings,
            shortcut::resume_all_bindings,
            shortcut::change_mute_while_recording_setting,
            shortcut::change_append_trailing_space_setting,
            shortcut::change_lazy_stream_close_setting,
            shortcut::change_vad_enabled_setting,
            shortcut::change_long_form_chunking_setting,
            shortcut::change_vad_backend_setting,
            shortcut::change_filler_word_removal_enabled_setting,
            shortcut::change_chinese_script_setting,
            shortcut::change_app_language_setting,
            shortcut::change_update_checks_setting,
            shortcut::change_show_whats_new_on_update_setting,
            shortcut::change_whats_new_last_seen_version_setting,
            shortcut::change_keyboard_implementation_setting,
            shortcut::get_keyboard_implementation,
            shortcut::change_show_tray_icon_setting,
            shortcut::change_transcribe_accelerator_setting,
            shortcut::change_transcribe_gpu_device,
            shortcut::get_available_accelerators,
            machine_profile::machine_profile,
            shortcut::native_keys::start_native_keys_recording,
            shortcut::native_keys::stop_native_keys_recording,
            secure_input::get_secure_input_status,
            secure_input::run_keyboard_diagnostic,
            trigger_update_check,
            show_main_window_command,
            auto_update::get_ready_update,
            auto_update::update_now,
            commands::cancel_operation,
            commands::is_portable,
            commands::is_update_checks_locked,
            commands::get_app_dir_path,
            commands::get_app_settings,
            commands::get_default_settings,
            commands::get_log_dir_path,
            commands::set_log_level,
            commands::open_recordings_folder,
            commands::open_log_dir,
            commands::open_app_data_dir,
            commands::check_apple_intelligence_available,
            commands::initialize_enigo,
            commands::test_mode,
            commands::initialize_shortcuts,
            commands::complete_onboarding,
            commands::models::get_available_models,
            commands::models::get_model_info,
            commands::models::download_model,
            commands::models::download_language_detector,
            commands::models::is_language_detector_downloaded,
            commands::models::delete_model,
            commands::models::get_retired_models,
            commands::models::delete_retired_model,
            commands::models::cancel_download,
            commands::models::set_active_model,
            commands::models::get_current_model,
            commands::models::get_transcription_model_status,
            commands::models::is_model_loading,
            commands::models::rescan_local_models,
            commands::audio::update_microphone_mode,
            commands::meeting::start_meeting_recording,
            commands::meeting::stop_meeting_recording,
            commands::meeting::is_meeting_recording,
            commands::meeting::open_meeting_from_pill,
            commands::meeting::meeting_page_shown,
            commands::meeting::switch_meeting_microphone,
            commands::meeting::list_meetings,
            commands::meeting::open_meeting_note,
            commands::meeting::save_meeting_page,
            commands::meeting::meeting_mail_preview,
            commands::meeting::meeting_mail_send,
            commands::meeting::meeting_mail_send_to,
            commands::meeting::meeting_mail_hold,
            commands::meeting::mail_setup,
            commands::meeting::mail_objections,
            commands::meeting::auto_meeting_recent,
            commands::meeting::gmail_status,
            commands::meeting::gmail_connect,
            commands::meeting::gmail_disconnect,
            commands::meeting::google_calendar_status,
            commands::meeting::google_calendar_connect,
            commands::meeting::google_calendar_disconnect,
            commands::meeting::mail_objection_add,
            commands::meeting::mail_objection_remove,
            commands::meeting::reprocess_meeting,
            commands::meeting::summarize_meeting,
            commands::meeting::rewrite_meeting_summary,
            commands::meeting::restore_meeting_summary,
            commands::meeting::summarize_meeting_with,
            commands::meeting::summary_wait,
            commands::meeting::is_supporter_code,
            commands::meeting::supporter_slack_url,
            commands::meeting::sokki_line,
            commands::meeting::chat_notice_default_line,
            commands::meeting::delete_meeting,
            commands::meeting::set_meeting_settings,
            commands::meeting::meeting_llm_status,
            commands::meeting::find_llm_clis,
            commands::meeting::claude_logins,
            commands::meeting::list_copilot_models,
            commands::meeting::open_cli_login,
            commands::meeting::set_up_llm_cli,
            commands::meeting::retry_cli_now,
            commands::meeting::get_meeting_note,
            commands::meeting::get_meeting_notes,
            commands::meeting::set_meeting_notes,
            commands::meeting::new_note,
            commands::meeting::start_meeting_from_note,
            commands::meeting::meeting_prompt_answer,
            commands::meeting::meeting_reminder_action,
            commands::meeting::meeting_calendar_access,
            commands::video::start_meeting_with_screen,
            commands::video::video_list,
            commands::video::video_reveal,
            commands::video::screen_permission,
            commands::video::request_screen_permission,
            commands::video::screen_permission_asking,
            commands::video::screen_permission_answer,
            commands::video::screen_permission_offered,
            commands::video::screen_permission_reveal,
            commands::video::toggle_meeting_screen,
            commands::video::meeting_screen_on,
            commands::video::meeting_screen_choice,
            commands::meeting::request_system_audio_permission,
            commands::voice::voice_data_stats,
            commands::voice::usage_totals,
            commands::voice::pending_message,
            commands::voice::answer_message,
            commands::voice::voice_data_set_choice,
            commands::voice::optin_due,
            commands::voice::optin_shown,
            commands::voice::optin_answer,
            commands::voice::optin_setup_due,
            commands::voice::optin_setup_answer,
            commands::voice::error_report_offer,
            commands::voice::send_error_report,
            commands::voice::crash_report_offer,
            commands::voice::usage_setup_step,
            commands::voice::test_simulated_permissions,
            commands::voice::voice_data_forget,
            commands::voice::voice_data_answer_buyer,
            commands::voice::voice_data_delete,
            commands::voice::voice_data_community,
            commands::voice::voice_data_open_folder,
            commands::meeting::qr_code_svg,
            commands::milestone::get_milestone,
            commands::milestone::close_milestone,
            commands::milestone::get_star_ask,
            commands::milestone::close_star_ask,
            commands::milestone::save_picture,
            commands::meeting::get_phone_link_info,
            commands::meeting::renew_phone_link_code,
            commands::meeting::remove_paired_phone,
            commands::meeting::slack_status,
            commands::meeting::slack_connect,
            commands::meeting::slack_cancel_connect,
            commands::meeting::slack_disconnect,
            commands::meeting::start_ollama,
            commands::meeting::pull_meeting_llm,
            dictation_cleanup::dictation_cleanup_model,
            dictation_cleanup::download_dictation_cleanup_model,
            dictation_cleanup::change_dictation_cleanup_setting,
            dictation_cleanup::change_dictation_cleanup_cli_setting,
            dictation_cleanup::change_dictation_cleanup_cli_provider_setting,
            dictation_cleanup::change_dictation_cleanup_cli_model_setting,
            autocorrect::change_autocorrect_setting,
            autocorrect::change_autocorrect_add_words_setting,
            dictionary::dictionary_add_word,
            dictionary::dictionary_remove_word,
            dictionary::dictionary_decline_word,
            dictionary::dictionary_edit_word,
            dictionary::dictionary_make_abbreviation,
            dictionary::dictionary_remove_abbreviation,
            dictionary::dictionary_set_abbreviations,
            dictionary::dictionary_abbreviation_guess,
            dictionary::dictionary_set_english,
            dictionary::change_english_spelling_setting,
            dictionary::dictionary_fix_typo,
            dictionary::dictionary_add_typo_fix,
            word_judge::word_judge_learned,
            word_judge::word_judge_undo,
            word_judge::word_judge_undo_on_pill,
            word_judge::word_judge_edit,
            word_judge::word_judge_show,
            dictionary::dictionary_remove_typo_fix,
            dictionary::dictionary_repeated_typos,
            dictionary::dictionary_abbreviation_suggestions,
            dictionary::macos_text_replacements,
            overlay::word_pill_hover,
            overlay::overlay_pointer_regions,
            pointer::pointer_areas,
            commands::meeting::summary_model_setup,
            commands::meeting::start_sample_meeting,
            commands::meeting::stop_sample_meeting,
            commands::meeting::meeting_live_transcript,
            commands::meeting::rename_meeting_speaker,
            commands::meeting::meeting_word_places,
            commands::meeting::fix_meeting_word,
            commands::meeting::undo_fix_meeting_word,
            commands::meeting::set_meeting_title,
            commands::meeting::date_format_locale,
            commands::meeting::list_voice_profiles,
            commands::meeting::delete_voice_profile,
            commands::meeting::list_voices,
            commands::meeting::meeting_speaker_proposals,
            commands::meeting::meeting_voice_offer,
            commands::meeting::voice_offer_done,
            commands::meeting::name_voice,
            commands::meeting::person_emails,
            commands::meeting::learn_voice_sample,
            commands::meeting::undo_naming,
            commands::meeting::not_a_speaker,
            commands::meeting::add_meeting_person,
            commands::meeting::remove_meeting_person,
            commands::meeting::meeting_invited,
            commands::meeting::set_person_emails,
            commands::meeting::person_mail_opt_out,
            commands::meeting::set_person_mail_opt_out,
            commands::meeting::person_tags,
            commands::meeting::known_tags,
            commands::meeting::set_person_tags,
            commands::meeting::answer_domain_tag,
            commands::meeting::remove_domain_tag,
            commands::meeting::speaker_clip,
            commands::meeting::meeting_clip,
            notes_space::notes_space_open,
            notes_space::notes_space_set_root,
            notes_space::notes_space_list,
            notes_space::notes_space_read,
            notes_space::notes_space_write,
            notes_space::notes_space_create_note,
            notes_space::notes_space_create_folder,
            notes_space::notes_space_rename,
            notes_space::notes_space_move,
            notes_space::notes_space_delete,
            notes_space::notes_space_search,
            notes_space::notes_space_resolve_link,
            notes_space::notes_space_reveal,
            commands::search::search_passages,
            commands::search::search_thread,
            commands::search::search_people,
            commands::search::search_warm,
            commands::coach::coach_state,
            commands::coach::coach_profile,
            commands::coach::coach_profile_rewrite,
            commands::coach::coach_default_prompt,
            commands::coach::summary_default_prompt,
            commands::coach::coach_open_link,
            commands::coach::coach_ask,
            commands::ai_programs::ai_programs,
            commands::ai_programs::ai_programs_set,
            commands::ai_programs::ai_programs_reopen_claude,
            commands::workflows::workflows_view,
            commands::workflows::workflows_set_hook,
            commands::workflows::workflows_set_tasks,
            commands::workflows::workflows_open_log,
            commands::workflows::workflows_item,
            commands::workflows::workflows_chat,
            commands::workflows::workflows_install_skill,
            commands::tasks::tasks_list,
            commands::tasks::task_set_done,
            commands::tasks::task_hand_off,
            commands::audio::get_microphone_mode,
            commands::audio::get_windows_microphone_permission_status,
            commands::audio::open_microphone_privacy_settings,
            commands::audio::get_available_microphones,
            commands::audio::set_selected_microphone,
            commands::audio::get_selected_microphone,
            commands::audio::get_available_output_devices,
            commands::audio::set_selected_output_device,
            commands::audio::get_selected_output_device,
            commands::audio::play_test_sound,
            commands::audio::check_custom_sounds,
            commands::audio::set_clamshell_microphone,
            commands::audio::get_clamshell_microphone,
            commands::audio::is_recording,
            commands::audio::get_microphone_channels,
            commands::audio::set_selected_channel,
            commands::audio::change_airpods_mode_setting,
            commands::transcription::set_model_unload_timeout,
            commands::transcription::get_model_load_status,
            commands::transcription::get_language_status,
            commands::transcription::unload_model_manually,
            commands::history::get_history_entries,
            commands::history::toggle_history_entry_saved,
            commands::history::get_audio_file_path,
            commands::history::delete_history_entry,
            commands::history::retry_history_entry_transcription,
            commands::history::cancel_history_entry_transcription,
            commands::history::transcribe_file,
            commands::history::update_history_limit,
            commands::history::update_recording_retention_period,
            helpers::clamshell::is_laptop,
            notices::get_active_notices,
            notices::dismiss_notice,
            notices::dismiss_overlay_notice,
            fix::run_fix,
        ])
        .events(collect_events![
            managers::history::HistoryUpdatePayload,
            managers::transcription_jobs::TranscriptionJob,
            managers::transcription::StreamTextEvent,
            managers::transcription::StreamPhaseEvent,
            transcription_coordinator::RecordingStateEvent,
            actions::TranscriptionCompleteEvent,
            notices::NoticesChanged,
            commands::meeting::MeetingChanged,
            commands::video::VideoChanged,
            coach::CoachChanged,
        ]);

    #[cfg(debug_assertions)] // <- Only export on non-release builds
    specta_builder
        .export(
            Typescript::default().bigint(BigIntExportBehavior::Number),
            "../src/bindings.ts",
        )
        .expect("Failed to export typescript bindings");

    let invoke_handler = specta_builder.invoke_handler();

    // The headless path must run as its own instance (see the single-instance
    // note below), not forward to an already-running app.
    let headless_mode =
        cli_args.transcribe_file.is_some() || cli_args.list_devices || cli_args.list_models;

    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default()
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            LogBuilder::new()
                .level(log::LevelFilter::Trace) // Set to most verbose level globally
                // The phone link's networking stack (iroh and below) logs
                // several lines a second while connected, which pushed every
                // app line out of the 500 KB log within minutes. Warnings only.
                .level_for("iroh", log::LevelFilter::Warn)
                .level_for("iroh_relay", log::LevelFilter::Warn)
                .level_for("iroh_base", log::LevelFilter::Warn)
                .level_for("noq", log::LevelFilter::Warn)
                .level_for("noq_proto", log::LevelFilter::Warn)
                .level_for("rustls", log::LevelFilter::Warn)
                .level_for("tracing::span", log::LevelFilter::Warn)
                .level_for("portmapper", log::LevelFilter::Warn)
                .level_for("igd_next", log::LevelFilter::Warn)
                .level_for("n0_dns_resolver", log::LevelFilter::Warn)
                .level_for("netwatch", log::LevelFilter::Warn)
                .level_for("hyper_util", log::LevelFilter::Warn)
                // The transcription worker's GGML lines (several per chunk)
                // made up an eighth of the log; warnings stay.
                .level_for("transcribe_worker", log::LevelFilter::Info)
                // 20 files of 2 MB. One 500 kB file held only ~1 minute
                // while a meeting was transcribed (2026-11-23); 5 files of
                // 2 MB reached back only 8 hours on 7.12.2026, so a
                // problem from the day before was gone.
                .max_file_size(2_000_000)
                .rotation_strategy(RotationStrategy::KeepSome(20))
                .clear_targets()
                .targets([
                    // Console output respects RUST_LOG environment variable. In
                    // headless mode (--transcribe-file/--list-devices/--list-models)
                    // stdout carries only the result (JSON or plain), so send console
                    // logs to stderr instead to keep stdout clean for CI parsing.
                    Target::new(if headless_mode {
                        TargetKind::Stderr
                    } else {
                        TargetKind::Stdout
                    })
                    .filter({
                        let console_filter = console_filter.clone();
                        move |metadata| console_filter.enabled(metadata)
                    }),
                    // File logs respect the user's settings (stored in FILE_LOG_LEVEL atomic)
                    Target::new(if let Some(data_dir) = portable::data_dir() {
                        TargetKind::Folder {
                            path: data_dir.join("logs"),
                            file_name: Some("sokki".into()),
                        }
                    } else {
                        TargetKind::LogDir {
                            file_name: Some("sokki".into()),
                        }
                    })
                    .filter(|metadata| {
                        let file_level = FILE_LOG_LEVEL.load(Ordering::Relaxed);
                        metadata.level() <= level_filter_from_u8(file_level)
                    }),
                    // Stream logs to the webview (via the `log://log` event) so the
                    // debug panel's live log viewer can show them in real time. Only
                    // active while debug mode is on (its sole consumer), and shares the
                    // file log level so the "Log Level" setting controls verbosity.
                    Target::new(TargetKind::Webview).filter(|metadata| {
                        WEBVIEW_LOG_STREAMING.load(Ordering::Relaxed)
                            && metadata.level()
                                <= level_filter_from_u8(FILE_LOG_LEVEL.load(Ordering::Relaxed))
                    }),
                ])
                .build(),
        );

    #[cfg(target_os = "macos")]
    {
        builder = builder.plugin(tauri_nspanel::init());
    }

    // Single-instance forwards CLI args to an already-running Sokki and exits.
    // That would make the headless path
    // (--transcribe-file/--list-devices/--list-models) a silent no-op whenever the
    // app is already open, so skip it in headless mode and run a standalone
    // instance instead.
    if !headless_mode {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == "--toggle-transcription") {
                signal_handle::send_transcription_input(app, "transcribe", "CLI");
            } else if args.iter().any(|a| a == "--toggle-post-process") {
                signal_handle::send_transcription_input(app, "transcribe_with_post_process", "CLI");
            } else if args.iter().any(|a| a == "--cancel") {
                crate::utils::cancel_current_operation(app);
            } else if args.iter().any(|a| a == "--toggle-meeting") {
                #[cfg(meetings)]
                meeting::toggle_meeting(app, "the command line (--toggle-meeting)");
            } else if args.iter().any(|a| a == "--start-meeting") {
                #[cfg(meetings)]
                if !app.state::<Arc<meeting::MeetingManager>>().is_recording() {
                    log::info!("Meeting start via the command line (--start-meeting)");
                    let _ = meeting::start_meeting(app, None);
                }
            } else if args.iter().any(|a| a == "--stop-meeting") {
                #[cfg(meetings)]
                if app.state::<Arc<meeting::MeetingManager>>().is_recording() {
                    log::info!("Meeting stop via the command line (--stop-meeting)");
                    let _ = meeting::stop_meeting(app);
                }
            } else {
                // A second process was launched without remote-control flags
                // (e.g. the binary run from a shell). On macOS, relaunching the
                // bundle from Spotlight/Finder/Dock does not start a process —
                // it arrives as RunEvent::Reopen below — but treat this the
                // same way: raise the window and recreate a possibly vanished
                // tray icon (#1948).
                #[cfg(target_os = "macos")]
                tray::recreate_tray_icon(app);
                show_main_window(app);
            }
        }));
    }

    #[allow(unused_mut)]
    let mut app = builder
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_os::init())
        .plugin(system_languages::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_macos_permissions::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![]),
        ))
        .manage(cli_args.clone())
        .manage(notices::NoticeStore::default())
        .setup(move |app| {
            // The test copy only ever runs in test mode: started normally it
            // would show setup and macOS's permission windows on the
            // developer's screen.
            if app.config().identifier.starts_with("org.sokki.test") && !test_mic::active() {
                log::warn!("Sokki Test starts only in test mode (SOKKI_TEST_MIC); quitting");
                std::process::exit(0);
            }
            if let Some(outcome) = legacy_data::outcome() {
                log::info!("Data folder: {outcome}");
            }
            #[cfg(target_os = "macos")]
            pointer::allow_in_background();
            #[cfg(target_os = "windows")]
            log::info!(
                "Vulkan layer policy: VK_LOADER_LAYERS_DISABLE={:?}, SOKKI_KEEP_VULKAN_IMPLICIT_LAYERS={}",
                std::env::var_os("VK_LOADER_LAYERS_DISABLE"),
                utils::env_flag_enabled("SOKKI_KEEP_VULKAN_IMPLICIT_LAYERS"),
            );
            #[cfg(target_os = "linux")]
            log::info!(
                "GTK backend: GDK_BACKEND={:?}, SOKKI_GDK_BACKEND={:?} (applied: {})",
                std::env::var_os("GDK_BACKEND"),
                std::env::var_os("SOKKI_GDK_BACKEND"),
                std::env::var("SOKKI_GDK_BACKEND").is_ok_and(|v| !v.trim().is_empty()),
            );
            #[cfg(target_os = "linux")]
            log::info!(
                "Gamescope WSI layer policy: DISABLE_GAMESCOPE_WSI={:?} (set by Sokki: {})",
                std::env::var_os("DISABLE_GAMESCOPE_WSI"),
                utils::gamescope_wsi_disabled_by_sokki(),
            );
            system_languages::log_system_languages();

            specta_builder.mount_events(app);

            // Headless one-shot path (`--transcribe-file` / `--list-devices` /
            // `--list-models`): initialize only what transcription needs — the
            // store/paths plugins, the model + transcription managers, and the
            // transcribe-cpp backend + accelerator settings — then run on a worker
            // thread and exit. Deliberately skips the window, tray, overlay, audio
            // recorder (so it never opens the mic, even with always_on_microphone),
            // signal handlers, and autostart that initialize_core_logic sets up.
            if headless_mode {
                let app_handle = app.handle().clone();
                let model_manager = Arc::new(
                    ModelManager::new(&app_handle).expect("Failed to initialize model manager"),
                );
                let transcription_manager = Arc::new(
                    TranscriptionManager::new(&app_handle, model_manager.clone())
                        .expect("Failed to initialize transcription manager"),
                );
                managers::transcription::report_compute_devices(&transcription_manager);
                app_handle.manage(model_manager);
                app_handle.manage(transcription_manager);

                let handle = app_handle.clone();
                let args = cli_args.clone();
                std::thread::spawn(move || {
                    let code = run_headless_guarded(|| run_headless_transcription(&handle, &args));
                    // Drop the loaded engine before exit so its transcription
                    // worker is told to shut down cleanly.
                    if let Some(tm) = handle.try_state::<Arc<TranscriptionManager>>() {
                        let _ = tm.unload_model();
                    }
                    // process::exit (not app.exit, which exits 0 regardless) so the
                    // exit code propagates to the shell for CI gating. Flush first
                    // since process::exit runs no destructors / buffer flushes.
                    use std::io::Write;
                    let _ = std::io::stdout().flush();
                    let _ = std::io::stderr().flush();
                    std::process::exit(code);
                });
                return Ok(());
            }

            // Create main window programmatically so we can set data_directory
            // for portable mode (redirects WebView2 cache to portable Data dir)
            // Sokki's sidebar is wider; give the pages the same room.
            let main_w = utils::MAIN_WINDOW_SIZE.0 + 100.0;
            let mut win_builder =
                tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::App("/".into()))
                    .title(crate::brand::app_name())
                    .inner_size(main_w, utils::MAIN_WINDOW_SIZE.1)
                    .min_inner_size(main_w, utils::MAIN_WINDOW_SIZE.1)
                    .resizable(true)
                    .maximizable(true)
                    .visible(false);
            // A hidden window that asks for focus still takes the keyboard on
            // Windows: what the person typed right after Sokki started went
            // nowhere (KNOWN_ISSUES W8, runner 10.12.2026). Showing it focuses it.
            #[cfg(target_os = "windows")]
            {
                win_builder = win_builder.focused(false);
            }

            if let Some(data_dir) = portable::data_dir() {
                win_builder = win_builder.data_directory(data_dir.join("webview"));
            }

            let main_window = win_builder.build()?;

            // macOS draws the title bar inside the inner size; grow the minimum to fit it.
            #[allow(unused_mut)]
            let mut min = (main_w, utils::MAIN_WINDOW_SIZE.1);
            #[cfg(target_os = "macos")]
            {
                let bar = utils::measure_title_bar(&main_window);
                if bar > 0.0 {
                    min.1 += bar;
                    let _ = main_window.set_min_size(Some(tauri::LogicalSize::new(min.0, min.1)));
                }
            }
            // The size and place the user left it at, else a roomy default.
            window_frame::restore(app.handle(), &main_window, min);

            // Disable WebView2 browser accelerators (F5, F6, Ctrl+F, F12, ...).
            // A settings window has no use for them, and pressing F6 while
            // recording a shortcut was reported to turn the whole window white
            // (cjpais/Handy#1940), likely by triggering WebView2 focus cycling.
            // DevTools stays enabled; only the F12 accelerator is lost.
            #[cfg(target_os = "windows")]
            {
                let _ = main_window.with_webview(|webview| unsafe {
                    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings3;
                    use windows::core::Interface;

                    let result = webview
                        .controller()
                        .CoreWebView2()
                        .and_then(|core| core.Settings())
                        .and_then(|settings| settings.cast::<ICoreWebView2Settings3>())
                        .and_then(|settings| settings.SetAreBrowserAcceleratorKeysEnabled(false));

                    if let Err(error) = result {
                        log::warn!("Failed to disable WebView2 browser accelerators: {error}");
                    }
                });
            }

            let mut settings = get_settings(app.handle());

            // Apply the persisted appearance theme to the native title bar before
            // the window is shown, so it matches the in-app palette without a flash
            // of the wrong theme. See `apply_window_theme` for what this does per
            // platform.
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            shortcut::apply_window_theme(app.handle(), settings.theme);

            // CLI --debug flag overrides debug_mode and log level (runtime-only, not persisted)
            if cli_args.debug {
                settings.debug_mode = true;
                settings.log_level = settings::LogLevel::Trace;
            }

            let tauri_log_level: tauri_plugin_log::LogLevel = settings.log_level.into();
            let file_log_level: log::Level = tauri_log_level.into();
            // Store the file log level in the atomic for the filter to use
            FILE_LOG_LEVEL.store(file_log_level.to_level_filter() as u8, Ordering::Relaxed);
            // Only forward logs to the webview while debug mode is on (the live log
            // viewer is the sole consumer and only exists in debug mode). This also
            // honors the runtime `--debug` override applied to `settings` above.
            // Build the runtime first: its Trace logs would re-enter spawn() mid-init and deadlock.
            let _ = tauri::async_runtime::handle();
            WEBVIEW_LOG_STREAMING.store(settings.debug_mode, Ordering::Relaxed);
            let app_handle = app.handle().clone();
            app.manage(TranscriptionCoordinator::new(app_handle.clone()));

            initialize_core_logic(&app_handle);

            // A "Meeting with screen" that waited for Screen Recording:
            // macOS reopened Sokki after it was allowed, so start it now.
            #[cfg(target_os = "macos")]
            video::resume_pending(&app_handle);
            // Screen Recording not allowed and never offered: Sokki comes
            // to the front and asks once, a few seconds after launch
            // (Robin 2026-12-08).
            #[cfg(target_os = "macos")]
            video::check_at_launch(&app_handle);

            // Secure Input monitor (macOS): detects stuck secure input that
            // silently blocks keyed shortcuts, warns the user, and activates
            // the Carbon fallback. See secure_input.rs and issue #1578.
            secure_input::init(&app_handle);

            // Keeps the keyboard hook in step with the Accessibility switch:
            // a hook left running while the switch goes off freezes all input.
            accessibility::start_watch(&app_handle);

            // Developer mode, "Keep what I write" (off unless switched on).
            journal::start(&app_handle);
            // Learns names and terms from it, once a day while the Mac is idle.
            learn_words::start(&app_handle);
            // Fixes typos as you type; idle until its switch is on.
            autocorrect::start(&app_handle);
            // Teaches the Mac's spell checker the Wörterbuch; idle until its switch is on.
            dictionary::start(&app_handle);

            // Populate the overlay-enabled cache from initial settings so the
            // audio path (overlay::emit_levels, called ~24 Hz during recording)
            // can do a single atomic load instead of reading the Tauri store.
            // Kept in sync by shortcut::change_overlay_style_setting.
            overlay::update_overlay_enabled_cache(
                settings.overlay_style != settings::OverlayStyle::None,
            );

            // Pre-warm GPU/accelerator enumeration on a background thread. The first
            // device listing opens the GPU, which on macOS loads ggml's Metal library
            // and compiles it when the system shader cache does not have it yet, so it
            // stays off the startup path. get_available_accelerators then enumerates
            // ORT execution providers and transcribe-cpp compute devices; without this
            // the cost is paid synchronously when the user first opens Advanced
            // settings, freezing the UI. The device list is kept by the
            // transcription engine and refreshed by every worker it starts that may
            // use the GPU (CPU-only workers can't see it).
            let devices_app_handle = app_handle.clone();
            std::thread::spawn(move || {
                let tm = devices_app_handle.state::<Arc<TranscriptionManager>>();
                crate::managers::transcription::report_compute_devices(&tm);
                let _ = crate::managers::transcription::get_available_accelerators(&tm);
            });

            // Hide tray icon if --no-tray was passed
            if cli_args.no_tray {
                tray::set_tray_visibility(&app_handle, false);
            }

            // Show main window only if not starting hidden.
            // CLI --start-hidden flag overrides the setting.
            // But if permission onboarding is required, always show the window.
            let should_hide = settings.start_hidden || cli_args.start_hidden;
            let should_force_show = should_force_show_permissions_window(&app_handle);

            // If start_hidden but tray is disabled, we must show the window
            // anyway. Without a tray icon, the dock is the only way back in.
            // Keep in sync with `apply_startup_activation_policy` (macOS).
            let tray_available = settings.show_tray_icon && !cli_args.no_tray;
            // Back after an update, the window comes back only as it was;
            // without a tray a closed one leaves the Dock icon to open it.
            use window_frame::Comeback;
            match window_frame::comeback(&app_handle) {
                _ if should_force_show => show_main_window(&app_handle),
                Comeback::Normal => {
                    if !should_hide || !tray_available {
                        show_main_window(&app_handle);
                    }
                }
                Comeback::Closed => {
                    log::info!("Back after an update: the main window was closed and stays closed")
                }
                Comeback::Behind => {
                    log::info!("Back after an update: the main window comes back behind other apps");
                    show_main_window_behind(&app_handle);
                }
                Comeback::Front => {
                    log::info!("Back after an update: Sokki was in front and comes back there");
                    show_main_window(&app_handle);
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::Focused(_) if window.label() == "main" => {
                auto_update::note_window_used();
            }
            tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_)
                if window.label() == "main" =>
            {
                if let Some(w) = window.app_handle().get_webview_window("main") {
                    window_frame::changed(&w);
                }
            }
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _res = window.hide();

                #[cfg(target_os = "macos")]
                {
                    let settings = get_settings(window.app_handle());
                    let tray_visible =
                        settings.show_tray_icon && !window.app_handle().state::<CliArgs>().no_tray;
                    if tray_visible {
                        // Tray is available: hide the dock icon, app lives in the tray
                        let res = window
                            .app_handle()
                            .set_activation_policy(tauri::ActivationPolicy::Accessory);
                        if let Err(e) = res {
                            log::error!("Failed to set activation policy: {}", e);
                        }
                    }
                    // No tray: keep the dock icon visible so the user can reopen
                }
            }
            tauri::WindowEvent::ThemeChanged(theme) => {
                log::info!("Theme changed to: {:?}", theme);
                // Re-apply the current tray state with the new theme's icon set
                utils::refresh_tray_icon(window.app_handle());
            }
            _ => {}
        })
        .invoke_handler(invoke_handler)
        .build(context)
        .expect("error while building tauri application");

    // Must sit between build() and run(): see the doc comment.
    #[cfg(target_os = "macos")]
    apply_startup_activation_policy(&mut app, headless_mode);

    // `app` is only used by the macOS and Windows arms.
    #[cfg_attr(not(meetings), allow(unused_variables))]
    app.run(|app, event| match &event {
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } => {
            // Fired when the already-running bundle is launched again from
            // Spotlight/Finder or the Dock icon is clicked. If the settings
            // window is hidden, the user is likely looking for a tray icon
            // that vanished (#1948): recreate it. When the window is
            // already visible this is just a focus request and the tray is
            // left alone.
            let window_visible = app
                .get_webview_window("main")
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false);
            if !window_visible {
                tray::recreate_tray_icon(app);
            }
            show_main_window(app);
        }
        // A meeting still recording at quit is finalized, so its audio is
        // kept; processing resumes at the next launch.
        #[cfg(target_os = "macos")]
        tauri::RunEvent::ExitRequested { code, .. } => quit::note_requested(*code),
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Exit => {
            window_frame::note_at_quit(app);
            meeting::finalize_on_exit(app);
            dictation_cleanup::shutdown_on_exit();
            local_api::stop(app);
            hooks::flush();
            // Last: leaves without C++ destructors, which aborted while
            // background threads still ran C++ code (`quit.rs`, X25).
            quit::finish(app);
        }
        // Windows: the running meeting's FLAC files are closed, so its audio
        // is kept and processed at the next launch.
        #[cfg(target_os = "windows")]
        tauri::RunEvent::Exit => {
            window_frame::note_at_quit(app);
            meeting::finalize_on_exit(app);
            dictation_cleanup::shutdown_on_exit();
            local_api::stop(app);
            hooks::flush();
        }
        // No transcription teardown on exit: transcribe.cpp runs only in the
        // worker process, which exits by itself as soon as this process's end
        // of its stdin closes, even if it is hung. Waiting on an unload here
        // could block quitting behind a hung model load.
        _ => {}
    });
}

//! Test mode, so Claude can test dictation end to end without a person
//! speaking: with `SOKKI_TEST_MIC=<WAV>` set, the microphone plays that file
//! in real time from the start of each recording (then silence), the text
//! is logged instead of pasted, and there are no shortcuts and no permission
//! resets. `SOKKI_TEST_FORGET=1` instead runs "Delete what was shared" with
//! sharing on (`voice_data::test_forget`). `SOKKI_TEST_LLM=1` also starts
//! the built-in language model once and logs its answer. Run it only in
//! the separate test app (`scripts/test-dictation.sh`), never in Robin's
//! Sokki. `SOKKI_TEST_REAL_PASTE=1` pastes the text after all, into
//! whatever app is in front (Notepad on the Windows runner,
//! `scripts/windows/e2e.ps1`), never where a person works.
//!
//! A meeting instead of a dictation (`scripts/test-meeting.sh`): with
//! `SOKKI_TEST_MEETING=1` the app records one meeting, the call side played
//! from `SOKKI_TEST_SYSTEM=<WAV>` in place of the system audio, and logs how
//! long processing took. No recording pill, no notification, no voice data.
//! `SOKKI_TEST_NO_LIVE=1` turns off transcribing during the recording, for
//! comparing. `SOKKI_TEST_SECOND_S=<s>` records a second meeting right after
//! the first, while the first is processed (`SOKKI_TEST_GAP_S` between them),
//! and logs how fast each one was recording; `SOKKI_TEST_NO_YIELD=1` lets
//! processing compete with that recording, as before 2026-11-23, for
//! comparing ([`crate::meeting::priority`]). `SOKKI_TEST_CALL=<app id>`
//! ("zoom", "chrome", …) treats the test meeting as a call in that app:
//! the chat notice is posted into its real meeting chat and watched for
//! "stop" (`meeting::chat_notice`); banners are logged, not shown.
//! `SOKKI_TEST_SYSTEM_DEAD_AT_S=<s>` makes the played system audio go dead
//! (exact zeros) then, until the tap's watchdog rebuilds it;
//! `SOKKI_TEST_OUTPUT_CHANGE_AT_S=<s>` changes the default output then
//! (`meeting::system_tap`, `FakeTap`). `SOKKI_TEST_PILL_CLICK_AT_S=<s>`
//! clicks the recording pill then, in each test meeting
//! ([`click_pill_later`]).
//!
//! `SOKKI_TEST_CALL_ANSWER=record|not_now` answers the "record this call?"
//! row of real call detection a second after it shows
//! (`scripts/windows/e2e-meetings.ps1`, where a made-up registry entry plays
//! the call app). `SOKKI_TEST_TOAST=<text>` shows one notification with that
//! text at the start and logs whether Windows took it;
//! `SOKKI_TEST_SECRETS=1` stores, reads and deletes a made-up secret in the
//! system's password store (Keychain, Credential Manager) and logs whether
//! that worked. `SOKKI_TEST_SPELL=word,word` asks the system's spell
//! checker about each word in English and logs the answer.
//! `SOKKI_TEST_AUTOCORRECT=1` (Windows only) turns autocorrect on with the
//! keyboard hook it counts keys with (`crate::autocorrect::test_on`): the
//! runner types typos into Notepad and browsers (`scripts/windows/e2e.ps1`).
//!
//! `SOKKI_TEST_REWRITE=1` (`REWRITE=1 scripts/test-meeting.sh`) writes the
//! summary again after the meeting and takes the old one back.
//! `SOKKI_TEST_PROMPTS=<n>` (`scripts/test-meeting-prompt.sh`) asks "record
//! this call?" n times in a row, as call detection does for one call after
//! another (Slack, Google Meet, Zoom, …), each answered "not now" after a
//! second, and logs whether each window came up. The window is built hidden,
//! so nothing shows on the developer's screen.
//!
//! `SOKKI_TEST_CALL_ENDS=<hand|prompt|keep|resume>` (`scripts/test-call-end.sh`,
//! with `SOKKI_TEST_MEETING=1`) simulates a Zoom call that starts and, 8 s
//! after the recording, ends: the recording is started by hand during the
//! call ("hand"), from the prompt ("prompt"), or by hand and kept with "Keep
//! recording" when the call ends ("keep"). Logs whether and when it stopped.
//!
//! `SOKKI_TEST_WITH_SCREEN=1` records the first meeting as "Meeting with
//! screen" (`crate::video`), into `SOKKI_VIDEOS_DIR`: the real screen when
//! the test app may record it (never asked for here), else the
//! `SOKKI_TEST_SCREEN` file; it logs the finished video.
//! With `SOKKI_TEST_SCREEN_FAIL=denied`, `SOKKI_TEST_SCREEN_GRANT_AT_S=<s>`
//! starts it as the window's button does without Screen Recording: Sokki
//! asks, nothing records, and the meeting with screen starts by itself once
//! the test "allows" it, s seconds later (`video::start_or_ask`).
//! `SOKKI_TEST_SCREEN_REOPEN=1` (with a waiting start written by the
//! test): the launch after macOS's "Quit & Reopen" starts that meeting.
//! `SOKKI_TEST_SCREEN_TOGGLE_AT_S=<s>,<s>,…` presses the recording pill's
//! screen button at those seconds into the first meeting
//! ([`toggle_screen_later`]): the screen joins a meeting that already
//! records, leaves it, joins again; each stretch is its own video.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use log::{info, warn};
use sokki_recorder::testing::FakeMic;
use sokki_recorder::{Error, Recorder, RecorderConfig, Sink};

const RATE: u32 = 16_000;

fn path() -> Option<PathBuf> {
    std::env::var_os("SOKKI_TEST_MIC")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
}

/// Whether this app runs in test mode.
pub fn active() -> bool {
    static ACTIVE: OnceLock<bool> = OnceLock::new();
    *ACTIVE.get_or_init(|| path().is_some())
}

/// `SOKKI_TEST_REAL_PASTE=1` (`scripts/night/test-terminal-dictation.sh`):
/// the test dictation is pasted into the app in front, not only logged, and
/// the instant paste decides for that app as it would outside test mode.
/// Not `SOKKI_TEST_PASTE`: that one means a simulated late reader that sends
/// no keys (`paste_tx::test_reader_delay`); night run 7 (13.12.) used it by
/// mistake and pasted nothing.
pub fn real_paste() -> bool {
    active() && std::env::var_os("SOKKI_TEST_REAL_PASTE").is_some_and(|v| !v.is_empty())
}

/// The main window shows off-screen, never focused, for tests that drive
/// it through Accessibility in the background (`SOKKI_TEST_WINDOW=1`).
pub fn window() -> bool {
    active() && std::env::var_os("SOKKI_TEST_WINDOW").is_some_and(|v| !v.is_empty())
}

/// The meeting windows (the call row, the recording pill) and the
/// dictation pill show on screen in test mode, for the night tests with a
/// real mouse (`scripts/night/test-meeting-row.sh`,
/// `scripts/night/test-hover-freezes.sh`; `SOKKI_TEST_SHOW_WINDOWS=1`).
/// Otherwise they're built hidden, so nothing shows on the developer's screen.
pub fn show_windows() -> bool {
    active() && std::env::var_os("SOKKI_TEST_SHOW_WINDOWS").is_some_and(|v| !v.is_empty())
}

/// The dictation pill is shown during the test dictation, off every screen
/// and fully transparent, so its window can be read in the background
/// (`scripts/test-popup-focus.sh dictation`; `SOKKI_TEST_PILL=1`).
pub fn pill_off_screen() -> bool {
    active()
        && !show_windows()
        && std::env::var_os("SOKKI_TEST_PILL").is_some_and(|v| !v.is_empty())
}

/// A fresh install's setup is tested (`scripts/test-first-run.sh`,
/// `SOKKI_TEST_FIRST_RUN=1`): the window shows setup off-screen, macOS's
/// permissions are simulated (asking grants at once, no system window,
/// [`simulated_permissions`]), and the dictation waits for setup's
/// "Try it" screen and the downloaded speech model ([`drive_first_run`]).
pub fn first_run() -> bool {
    active() && std::env::var_os("SOKKI_TEST_FIRST_RUN").is_some_and(|v| !v.is_empty())
}

/// The first-run test as another computer would see it: its memory in GB
/// (`SOKKI_TEST_MEMORY_GB=16`), for the speech model setup picks by machine
/// (`machine_profile.rs`). This Mac's own chip and graphics stay.
pub fn first_run_memory_bytes() -> Option<u64> {
    if !first_run() {
        return None;
    }
    let gb: u64 = std::env::var("SOKKI_TEST_MEMORY_GB")
        .ok()?
        .trim()
        .parse()
        .ok()?;
    Some(gb * 1024 * 1024 * 1024)
}

/// The first-run test with other system languages (`SOKKI_TEST_LANGUAGES=en`
/// or `en,de`), as BCP-47 tags in order (`system_languages.rs`).
pub fn first_run_languages() -> Option<Vec<String>> {
    if !first_run() {
        return None;
    }
    let tags: Vec<String> = std::env::var("SOKKI_TEST_LANGUAGES")
        .ok()?
        .split(',')
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    (!tags.is_empty()).then_some(tags)
}

/// Setup's permissions are simulated in this test: the frontend never asks
/// macOS (no permission window), and asking counts as allowed.
pub fn simulated_permissions() -> bool {
    first_run()
}

static SETUP_STEP: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// The setup screen the person reached, logged with its time in this test.
pub fn note_setup_step(step: &str) {
    if !first_run() {
        return;
    }
    info!("Test mode: setup step {step}");
    if let Ok(mut s) = SETUP_STEP.lock() {
        *s = step.to_string();
    }
}

/// A meeting is tested instead of a dictation.
pub fn meeting() -> bool {
    active() && std::env::var_os("SOKKI_TEST_MEETING").is_some_and(|v| !v.is_empty())
}

/// The test meeting also records the screen ("Meeting with screen").
pub fn with_screen() -> bool {
    meeting() && std::env::var_os("SOKKI_TEST_WITH_SCREEN").is_some_and(|v| !v.is_empty())
}

/// `SOKKI_TEST_SCREEN_TOGGLE_AT_S`: when to press the pill's screen button.
fn screen_toggles() -> Vec<f64> {
    if !meeting() {
        return Vec::new();
    }
    std::env::var("SOKKI_TEST_SCREEN_TOGGLE_AT_S")
        .unwrap_or_default()
        .split(',')
        .filter_map(|s| s.trim().parse::<f64>().ok())
        .collect()
}

/// Presses the recording pill's screen button at each of
/// [`screen_toggles`], the way the pill does
/// (`commands::video::toggle_meeting_screen`), and logs what it answered
/// and how fast.
#[cfg(meetings)]
fn toggle_screen_later(app: &tauri::AppHandle, id: &str) {
    let times = screen_toggles();
    if times.is_empty() {
        return;
    }
    let app = app.clone();
    let id = id.to_string();
    std::thread::spawn(move || {
        let begun = Instant::now();
        for at in times {
            let wait = Duration::from_secs_f64(at).saturating_sub(begun.elapsed());
            std::thread::sleep(wait);
            let click = Instant::now();
            let r = crate::video::toggle(&app);
            info!(
                "Test mode: screen button pressed {at:.0}s into meeting {id}: {r:?} ({:.1} ms)",
                click.elapsed().as_secs_f64() * 1000.0
            );
        }
    });
}

/// The call side of a test meeting, played in place of the system audio.
pub fn system_audio() -> Option<Vec<f32>> {
    if !meeting() {
        return None;
    }
    let path = PathBuf::from(std::env::var_os("SOKKI_TEST_SYSTEM").filter(|p| !p.is_empty())?);
    Some(load(&path))
}

/// How the test answers call detection's "record this call?" row
/// (`SOKKI_TEST_CALL_ANSWER`).
pub fn call_answer() -> Option<String> {
    if !active() {
        return None;
    }
    std::env::var("SOKKI_TEST_CALL_ANSWER")
        .ok()
        .filter(|s| !s.is_empty())
}

/// `SOKKI_TEST_TOAST` and `SOKKI_TEST_SECRETS`: the system services the
/// meeting features lean on, tried once in the running app.
#[cfg(meetings)]
fn try_system_services() {
    if let Ok(text) = std::env::var("SOKKI_TEST_TOAST") {
        crate::meeting::detect::notify(crate::brand::app_name(), &text);
        info!("Test mode: notification sent ({text})");
    }
    if std::env::var_os("SOKKI_TEST_SECRETS").is_some() {
        const SERVICE: &str = "org.sokki.test-secret";
        let stored = crate::secrets::set(SERVICE, "probe", b"made-up value");
        let read = crate::secrets::get(SERVICE, "probe");
        crate::secrets::delete(SERVICE, "probe");
        let gone = crate::secrets::get(SERVICE, "probe").is_none();
        let works = stored.is_ok() && read.as_deref() == Some(&b"made-up value"[..]) && gone;
        info!(
            "Test mode: password store {} (stored {stored:?}, read back {}, deleted {gone})",
            if works { "works" } else { "failed" },
            read.is_some()
        );
    }
    if let Ok(words) = std::env::var("SOKKI_TEST_SPELL") {
        for word in words.split(',').filter(|w| !w.is_empty()) {
            let known = crate::meeting::fix_word::spell_known(word, &["en".to_string()]);
            info!("Test mode: spell checker knows {word:?}: {known}");
        }
    }
}

/// The call app a test meeting pretends to record (`SOKKI_TEST_CALL`).
pub fn call() -> Option<String> {
    if !active() {
        return None;
    }
    std::env::var("SOKKI_TEST_CALL")
        .ok()
        .filter(|s| !s.is_empty())
}

/// Transcribing during the recording is off for this test meeting.
pub fn no_live() -> bool {
    active() && std::env::var_os("SOKKI_TEST_NO_LIVE").is_some_and(|v| !v.is_empty())
}

/// Processing does not yield to a recording in this test (the old way).
pub fn no_yield() -> bool {
    active() && std::env::var_os("SOKKI_TEST_NO_YIELD").is_some_and(|v| !v.is_empty())
}

/// A dictation's live chunk sizes for this test, to compare them:
/// `SOKKI_TEST_CHUNK_S="target,max,min"` in seconds, e.g. "30,40,5" for the
/// chunks a whole clip gets.
pub fn chunk_sizes() -> Option<crate::audio_toolkit::chunking::ChunkSizes> {
    if !active() {
        return None;
    }
    let spec = std::env::var("SOKKI_TEST_CHUNK_S").ok()?;
    let parts: Vec<f64> = spec
        .split(',')
        .map(|p| p.trim().parse().ok())
        .collect::<Option<_>>()?;
    let [target, max, min] = parts[..] else {
        return None;
    };
    info!("Test mode: dictation chunks of {target} s (at most {max} s, at least {min} s)");
    Some(crate::audio_toolkit::chunking::ChunkSizes {
        target_seconds: target,
        max_samples: (max * 16_000.0) as usize,
        min_samples: (min * 16_000.0) as usize,
    })
}

/// A WAV file's audio, 16 kHz mono, for other test hooks; `None` when empty.
pub fn load_wav(path: &std::path::Path) -> Option<Vec<f32>> {
    let audio = load(&path.to_path_buf());
    (!audio.is_empty()).then_some(audio)
}

/// The file's audio, 16 kHz mono (other rates are resampled crudely by
/// nearest sample; tests should pass 16 kHz).
fn load(path: &PathBuf) -> Vec<f32> {
    let Ok(mut reader) = hound::WavReader::open(path) else {
        warn!("Test mode: can't read {}", path.display());
        return Vec::new();
    };
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().filter_map(Result::ok).collect(),
        hound::SampleFormat::Int => {
            let scale = (1u64 << (spec.bits_per_sample - 1)) as f32;
            reader
                .samples::<i32>()
                .filter_map(Result::ok)
                .map(|s| s as f32 / scale)
                .collect()
        }
    };
    let mono: Vec<f32> = samples
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect();
    if spec.sample_rate == RATE {
        return mono;
    }
    let ratio = spec.sample_rate as f64 / RATE as f64;
    (0..(mono.len() as f64 / ratio) as usize)
        .map(|i| mono[((i as f64 * ratio) as usize).min(mono.len() - 1)])
        .collect()
}

/// The fake microphone, and a thread that plays the file into each new
/// recording in real time.
fn mic(block: usize) -> &'static FakeMic {
    static MIC: OnceLock<FakeMic> = OnceLock::new();
    MIC.get_or_init(|| {
        let mic = FakeMic::new(RATE, 1);
        let path = path().unwrap_or_default();
        let audio = load(&path);
        info!(
            "Test mode: the microphone plays {} ({:.1}s), nothing is pasted",
            path.display(),
            audio.len() as f64 / RATE as f64
        );
        let player = mic.clone();
        std::thread::Builder::new()
            .name("test-mic".into())
            .spawn(move || play(&player, &audio, block.max(1)))
            .ok();
        mic
    })
}

fn play(mic: &FakeMic, audio: &[f32], block: usize) {
    let silence = vec![0.0f32; block];
    // `SOKKI_TEST_MIC_CONTINUE=1`: the next recording goes on where the last
    // one stopped instead of starting the file again, like a room that keeps
    // talking (the auto-meeting listener hands over to the meeting).
    let resume = std::env::var_os("SOKKI_TEST_MIC_CONTINUE").is_some_and(|v| !v.is_empty());
    // `SOKKI_TEST_MIC_STALL_AT_S=20`: once, 20 s into the file, the
    // microphone stops delivering for `SOKKI_TEST_MIC_STALL_S` (default
    // 15 s), like CoreAudio after a sleep (auto meeting's stall, 2026-11-29).
    let env_s = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f64>().ok());
    let mut stall = env_s("SOKKI_TEST_MIC_STALL_AT_S").map(|at| {
        (
            (at * RATE as f64) as usize,
            Duration::from_secs_f64(env_s("SOKKI_TEST_MIC_STALL_S").unwrap_or(15.0)),
        )
    });
    let mut at = 0usize;
    loop {
        // Wait for the next recording's stream; it plays until that ends.
        while !mic.is_streaming() {
            std::thread::sleep(Duration::from_millis(2));
        }
        info!(
            "Test mode: playing the file into the recording from {:.1}s",
            if resume { at as f64 / RATE as f64 } else { 0.0 }
        );
        let started = Instant::now();
        let first = if resume { at } else { 0 };
        let mut sent = first;
        loop {
            if let Some((stall_at, pause)) = stall {
                if sent >= stall_at {
                    stall = None;
                    info!(
                        "Test mode: the microphone stalls for {:.0}s at {:.1}s",
                        pause.as_secs_f64(),
                        sent as f64 / RATE as f64
                    );
                    std::thread::sleep(pause);
                    // The recorder has given up on this stream; the next
                    // one goes on from here.
                    at = sent;
                    break;
                }
            }
            let piece = match audio.get(sent..(sent + block).min(audio.len())) {
                Some(p) if !p.is_empty() => p,
                _ => &silence,
            };
            if !mic.push(piece) {
                at = sent;
                break;
            }
            sent += piece.len();
            let due = started + Duration::from_secs_f64((sent - first) as f64 / RATE as f64);
            if let Some(wait) = due.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait);
            }
        }
    }
}

/// Opens the fake microphone in place of the real one.
pub fn open<S: Sink>(
    config: RecorderConfig,
    handler: Box<dyn FnOnce(Error) + Send + 'static>,
) -> Result<Recorder<S>, Error> {
    let block = config.frames_per_chunk.unwrap_or(512);
    mic(block).open(config, Some(handler), Duration::from_secs(2))
}

/// Starts one dictation a few seconds after launch and stops it 1 s after
/// the file ends (or after `SOKKI_TEST_HOLD_S`), like the shortcut would, so
/// nothing outside the app has to press anything.
pub fn drive(app: &tauri::AppHandle) {
    if !active() {
        return;
    }
    let length = path()
        .and_then(|p| hound::WavReader::open(p).ok())
        .map(|r| r.duration() as f64 / r.spec().sample_rate.max(1) as f64)
        .unwrap_or(0.0);
    let hold = std::env::var("SOKKI_TEST_HOLD_S")
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(length + 1.0);
    if std::env::var_os("SOKKI_TEST_LLM").is_some() {
        std::thread::spawn(test_builtin_llm);
    }
    #[cfg(meetings)]
    std::thread::spawn(try_system_services);
    let app = app.clone();
    if real_paste() {
        if let Err(e) = crate::commands::initialize_enigo(app.clone()) {
            warn!("Test mode: no input simulation for the real paste: {e}");
        }
    }
    if std::env::var_os("SOKKI_TEST_FORGET").is_some() {
        std::thread::spawn(move || crate::voice_data::test_forget(&app));
        return;
    }
    if std::env::var_os("SOKKI_TEST_SAMPLE").is_some() {
        std::thread::spawn(move || drive_sample(&app));
        return;
    }
    if let Some(n) = std::env::var("SOKKI_TEST_PROMPTS")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
    {
        std::thread::spawn(move || drive_prompts(&app, n));
        return;
    }
    if std::env::var_os("SOKKI_TEST_AUTO").is_some_and(|v| !v.is_empty()) {
        // `scripts/test-auto-meeting.sh`: nothing is pressed; the
        // auto-meeting listener (`meeting::auto`) decides by itself.
        info!("Test mode: auto meeting, the listener decides");
        return;
    }
    if let Ok(mode) = std::env::var("SOKKI_TEST_CALL_ENDS") {
        std::thread::spawn(move || drive_call_end(&app, &mode));
        return;
    }
    if meeting() {
        std::thread::spawn(move || drive_meeting(&app, hold));
        return;
    }
    if first_run() {
        std::thread::spawn(move || drive_first_run(&app, hold));
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        // `SOKKI_TEST_WRITE=1`: the post-processing key, so writing mode
        // (`writing.rs`) runs when `writing_beta` is on.
        let binding = if std::env::var_os("SOKKI_TEST_WRITE").is_some() {
            "transcribe_with_post_process"
        } else {
            "transcribe"
        };
        info!("Test mode: dictation starts ({hold:.1}s, {binding})");
        crate::signal_handle::send_transcription_input(&app, binding, "test");
        std::thread::sleep(Duration::from_secs_f64(hold));
        crate::signal_handle::send_transcription_input(&app, binding, "test");
    });
}

/// `SOKKI_TEST_FIRST_RUN`: once setup shows "Try it" (or is done) and the
/// picked speech model is on disk, one dictation, as the person's first.
/// Logs "Test mode: first dictation starts" and how long the model took.
fn drive_first_run(app: &tauri::AppHandle, hold: f64) {
    use crate::managers::model::ModelManager;
    use std::sync::Arc;
    use tauri::Manager;
    let started = Instant::now();
    let mut ready_logged = false;
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let step = SETUP_STEP.lock().map(|s| s.clone()).unwrap_or_default();
        let selected = crate::settings::get_settings(app).selected_model;
        let on_disk = !selected.is_empty()
            && app
                .state::<Arc<ModelManager>>()
                .get_model_info(&selected)
                .is_some_and(|m| m.is_downloaded);
        if on_disk && !ready_logged {
            ready_logged = true;
            info!(
                "Test mode: speech model {selected} on disk {:.1}s after launch",
                started.elapsed().as_secs_f64()
            );
        }
        if on_disk && matches!(step.as_str(), "try" | "done") {
            break;
        }
    }
    // As a person would: a moment to read "Hold ⌥Space and talk".
    std::thread::sleep(Duration::from_secs(2));
    info!(
        "Test mode: first dictation starts {:.1}s after launch ({hold:.1}s)",
        started.elapsed().as_secs_f64()
    );
    crate::signal_handle::send_transcription_input(app, "transcribe", "test");
    std::thread::sleep(Duration::from_secs_f64(hold));
    crate::signal_handle::send_transcription_input(app, "transcribe", "test");
    // The first meeting: the sample call (silent in test mode), once setup
    // is done, as the Meetings page offers it to someone with none yet.
    loop {
        std::thread::sleep(Duration::from_millis(250));
        if SETUP_STEP.lock().is_ok_and(|s| s.as_str() == "done") {
            break;
        }
    }
    // Meetings record only on macOS and Windows.
    if !cfg!(meetings) {
        info!("Test mode: setup done, no first meeting on this OS");
        return;
    }
    std::thread::sleep(Duration::from_secs(5));
    info!(
        "Test mode: first meeting (the sample) starts {:.1}s after launch",
        started.elapsed().as_secs_f64()
    );
    drive_sample(app);
    info!(
        "Test mode: first meeting over {:.1}s after launch",
        started.elapsed().as_secs_f64()
    );
}

/// `SOKKI_TEST_PROMPTS`: n call prompts in a row, each answered "not now"
/// after a second. Logs "Test mode: prompt i/n (app): shown|not shown".
fn drive_prompts(app: &tauri::AppHandle, n: u32) {
    use crate::meeting::prompt::{self, Kind};
    const APPS: [&str; 4] = ["Slack", "Google Meet", "Zoom", "Microsoft Teams"];
    std::thread::sleep(Duration::from_secs(3));
    let mut shown = 0;
    for i in 0..n {
        let name = APPS[i as usize % APPS.len()];
        let kind = Kind::Started { screen: true };
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(1));
            prompt::answer("not_now".to_string());
        });
        let (ok, answer) = prompt::ask_checked(app, kind, name, Duration::from_secs(5));
        shown += ok as u32;
        info!(
            "Test mode: prompt {}/{n} ({name}): {}, answer {answer:?}",
            i + 1,
            if ok { "shown" } else { "not shown" }
        );
        // Between two calls, as in real use.
        std::thread::sleep(Duration::from_millis(500));
    }
    info!("Test mode: prompts done, {shown}/{n} shown");
}

/// `SOKKI_TEST_CALL_ENDS`: a simulated call starts, a recording runs, the
/// call ends. Logs "Test mode: call end (<mode>): stopped <s> s after the
/// call ended" or "… still recording <s> s after the call ended".
fn drive_call_end(app: &tauri::AppHandle, mode: &str) {
    use crate::meeting::prompt;
    use meeting_detect::{AppKind, MatchedBy, MeetingApp, MeetingEvent};
    use tauri::Manager;
    let call = MeetingApp {
        id: "zoom",
        name: "Zoom",
        kind: AppKind::Native,
        pid: std::process::id(),
        bundle_id: Some("us.zoom.xos".into()),
        exe_path: None,
        matched_by: MatchedBy::BundleId,
        call: None,
    };
    let manager = || app.state::<std::sync::Arc<crate::meeting::MeetingManager>>();
    std::thread::sleep(Duration::from_secs(3));
    info!("Test mode: call end ({mode}): the call starts");
    let answer = if mode == "prompt" {
        "record"
    } else {
        "not_now"
    };
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(1));
        prompt::answer(answer.to_string());
    });
    crate::meeting::detect::simulate(app, MeetingEvent::Started { app: call.clone() });
    std::thread::sleep(Duration::from_secs(3));
    if mode != "prompt" {
        if let Err(e) = crate::meeting::start_meeting(app, Some("Test".into())) {
            warn!("Test mode: call end: the meeting didn't start: {e}");
            return;
        }
    }
    let Some(id) = manager().active_id() else {
        warn!("Test mode: call end ({mode}): nothing records");
        return;
    };
    std::thread::sleep(Duration::from_secs(8));
    info!("Test mode: call end ({mode}): the call ends");
    if mode == "keep" {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(2));
            prompt::answer("keep".to_string());
        });
    }
    // As the watcher sends it: `Released` on the first poll without the
    // mic, `Ended` 20 s later (`end_after`); "resume" takes the mic back
    // 2 s after letting go, as a reconnect would.
    let ended = Instant::now();
    crate::meeting::detect::simulate(app, MeetingEvent::Released { app: call.clone() });
    let (handle, later, resume) = (app.clone(), call.clone(), mode == "resume");
    std::thread::spawn(move || {
        if resume {
            std::thread::sleep(Duration::from_secs(2));
            crate::meeting::detect::simulate(&handle, MeetingEvent::Resumed { app: later });
            return;
        }
        std::thread::sleep(Duration::from_secs(20));
        crate::meeting::detect::simulate(
            &handle,
            MeetingEvent::Ended {
                app: later,
                after: Duration::from_secs(11),
            },
        );
    });
    while ended.elapsed() < Duration::from_secs(30) {
        if manager().active_id().as_deref() != Some(id.as_str()) {
            info!(
                "Test mode: call end ({mode}): stopped {:.1} s after the call ended",
                ended.elapsed().as_secs_f64()
            );
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    info!(
        "Test mode: call end ({mode}): still recording {:.1} s after the call ended",
        ended.elapsed().as_secs_f64()
    );
    let _ = crate::meeting::stop_meeting(app);
}

/// A second meeting right after the first, while the first is processed
/// (`SOKKI_TEST_SECOND_S`: its length in s; `SOKKI_TEST_GAP_S`: seconds
/// between the stop and the second start, default 2).
fn second_meeting() -> Option<(f64, f64)> {
    let secs = |name: &str| std::env::var(name).ok().and_then(|s| s.parse::<f64>().ok());
    let length = secs("SOKKI_TEST_SECOND_S").filter(|_| meeting())?;
    Some((length, secs("SOKKI_TEST_GAP_S").unwrap_or(2.0)))
}

/// `SOKKI_TEST_OWN_NOTES="12=Budget?|40=Druckerei bis Fr"`: types these
/// lines into the meeting's notes, each at its second into the recording,
/// below what is there, the way the notes field saves them.
fn type_own_notes(app: &tauri::AppHandle, id: &str) {
    use crate::meeting::store::MeetingStore;
    use tauri::Manager;
    let Ok(spec) = std::env::var("SOKKI_TEST_OWN_NOTES") else {
        return;
    };
    let lines: Vec<(f64, String)> = spec
        .split('|')
        .filter_map(|p| {
            let (t, text) = p.split_once('=')?;
            Some((t.trim().parse().ok()?, text.to_string()))
        })
        .collect();
    let store = app.state::<std::sync::Arc<MeetingStore>>().inner().clone();
    let id = id.to_string();
    std::thread::spawn(move || {
        let started = Instant::now();
        // Like the field: typing goes below what is there (a note the
        // meeting started from, `SOKKI_TEST_NOTE_FIRST`).
        let mut text = crate::meeting::own_notes::text(&store, &id);
        for (at, line) in lines {
            let wait = at - started.elapsed().as_secs_f64();
            if wait > 0.0 {
                std::thread::sleep(Duration::from_secs_f64(wait));
            }
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&line);
            let Some(record) = store.get(&id) else { return };
            match crate::meeting::own_notes::save(&store, &record, &text) {
                Ok(()) => info!("Test mode: own note typed at {at:.0}s"),
                Err(e) => warn!("Test mode: own note not saved: {e:#}"),
            }
        }
    });
}

/// `SOKKI_TEST_PILL_CLICK_AT_S=<s>`: clicks the recording pill this many
/// seconds into each test meeting, the way the pill's click does. The
/// hidden window's page then logs what it shows ("Meeting page on screen …")
/// and the test checks it is the meeting that records (`which`, `id`).
fn click_pill_later(app: &tauri::AppHandle, which: &'static str, id: &str) {
    let Some(at) = std::env::var("SOKKI_TEST_PILL_CLICK_AT_S")
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
    else {
        return;
    };
    let app = app.clone();
    let id = id.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs_f64(at));
        let open = crate::meeting::indicator::open_meeting(&app, "pill");
        info!(
            "Test mode: pill clicked {at:.0}s into the {which} meeting ({id}); it opens {}",
            open.id.as_deref().unwrap_or("none")
        );
    });
}

/// Logs the finished note's "Meine Notizen" section (made-up test lines).
fn log_own_notes(store: &crate::meeting::store::MeetingStore, id: &str) {
    if std::env::var_os("SOKKI_TEST_OWN_NOTES").is_none() {
        return;
    }
    let raw = crate::meeting::own_notes::read(store, id);
    info!(
        "Test mode: own notes file: {}",
        raw.iter()
            .map(|l| format!("{:?}@{:?}", l.text, l.t))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let Some(path) = store.get(id).and_then(|r| r.note_path) else {
        warn!("Test mode: own notes: no note");
        return;
    };
    let md = std::fs::read_to_string(&path).unwrap_or_default();
    let section = meeting_core::own_notes::section_of(&md);
    let added = section.lines().filter(|l| l.starts_with("  - ")).count();
    info!(
        "Test mode: own notes section: {} lines, {added} additions, front matter id {}: {}",
        section.lines().filter(|l| l.starts_with("- ")).count(),
        md.contains(&format!("\nid: {id}\n")),
        section.replace('\n', " ⏎ ")
    );
}

/// `SOKKI_TEST_NOTE_FIRST="Budget?|Druckerei bis Fr"`: makes a note
/// without a recording ("+ Notiz") with these lines; the first meeting then
/// starts from it ("Aufnahme starten"). Returns the note's id.
fn test_note(app: &tauri::AppHandle) -> Option<String> {
    use tauri::Manager;
    let spec = std::env::var("SOKKI_TEST_NOTE_FIRST").ok()?;
    let store = app.state::<std::sync::Arc<crate::meeting::store::MeetingStore>>();
    let note = match crate::meeting::own_notes::new_note(&store) {
        Ok(n) => n,
        Err(e) => {
            warn!("Test mode: the note wasn't made: {e:#}");
            return None;
        }
    };
    let text = spec.split('|').collect::<Vec<_>>().join("\n");
    if let Err(e) = crate::meeting::own_notes::save(&store, &note, &text) {
        warn!("Test mode: the note wasn't saved: {e:#}");
    }
    let title = store.get(&note.id).and_then(|r| r.title);
    info!(
        "Test mode: note {} made, title {:?}, {} lines",
        note.id,
        title,
        spec.split('|').count()
    );
    Some(note.id)
}

/// Starts a meeting the way the window's button does and logs how long
/// until it is recording (what the window and the pill show) and until the
/// microphone's first audio arrived.
fn start_timed(app: &tauri::AppHandle, which: &str) -> Option<String> {
    use std::sync::atomic::Ordering;
    let busy = crate::meeting::process::busy();
    let click_us = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(0);
    let click = Instant::now();
    let note = (which == "first").then(|| test_note(app)).flatten();
    let started = if let Some(note) = &note {
        crate::meeting::start_meeting_from_note(app, note)
    } else if which == "first"
        && with_screen()
        && std::env::var_os("SOKKI_TEST_SCREEN_REOPEN").is_some()
    {
        // Sokki was "reopened" by macOS after Screen Recording was allowed:
        // the waiting meeting with screen starts by itself at launch
        // (`video::resume_pending`); the test only watches for it.
        use tauri::Manager;
        let meetings = app.state::<std::sync::Arc<crate::meeting::MeetingManager>>();
        let waited = Instant::now();
        loop {
            if let Some(id) = meetings.active_id() {
                info!(
                    "Test mode: the meeting with screen started by itself after the reopen ({id})"
                );
                break Ok(id);
            }
            if waited.elapsed() > Duration::from_secs(30) {
                break Err("no meeting started after the reopen".to_string());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    } else if which == "first"
        && with_screen()
        && std::env::var_os("SOKKI_TEST_SCREEN_GRANT_AT_S").is_some()
    {
        // The window's button without Screen Recording: asks, then starts
        // by itself once it is allowed (`video::start_or_ask`).
        match video_start_or_ask(app) {
            Err(e) if e == "screen_permission_pending" => {
                info!("Test mode: the meeting with screen waits for Screen Recording");
                use tauri::Manager;
                let meetings = app.state::<std::sync::Arc<crate::meeting::MeetingManager>>();
                let waited = Instant::now();
                loop {
                    if let Some(id) = meetings.active_id() {
                        info!(
                            "Test mode: the waiting meeting with screen records {:.1}s after the click",
                            waited.elapsed().as_secs_f64()
                        );
                        break Ok(id);
                    }
                    if waited.elapsed() > Duration::from_secs(60) {
                        break Err("the waiting meeting never started".to_string());
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            other => other,
        }
    } else if which == "first" && with_screen() {
        video_start(app)
    } else {
        crate::meeting::start_meeting(app, Some("Test".into()))
    };
    let id = match started {
        Ok(id) => id,
        Err(e) => {
            warn!("Test mode: the {which} meeting didn't start: {e}");
            return None;
        }
    };
    let recording_ms = click.elapsed().as_secs_f64() * 1000.0;
    if let Some(note) = &note {
        use tauri::Manager;
        let store = app.state::<std::sync::Arc<crate::meeting::store::MeetingStore>>();
        info!(
            "Test mode: note {note} became meeting {id}: note gone {}, meeting has {} note lines",
            store.get(note).is_none(),
            crate::meeting::own_notes::read(&store, &id).len()
        );
    }
    // The fake microphone's first block lands within a block or two.
    let mut first_us = 0;
    while click.elapsed() < Duration::from_secs(5) {
        first_us = crate::meeting::MIC_FIRST_US.load(Ordering::Relaxed);
        if first_us != 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let audio_ms = if first_us == 0 {
        f64::NAN
    } else {
        // Its first sample, not its arrival: can be a little before the
        // start returned.
        (first_us as f64 - click_us as f64) / 1000.0
    };
    info!(
        "Test mode: {which} meeting recording {recording_ms:.1} ms after the click, first microphone sample at {audio_ms:.1} ms ({})",
        if busy { "an earlier meeting is processing" } else { "nothing processing" }
    );
    Some(id)
}

/// Waits until meeting `id` is done or failed and logs it.
fn wait_processed(app: &tauri::AppHandle, id: &str, which: &str, stopped: Instant) {
    use crate::meeting::store::{MeetingStatus, MeetingStore};
    use tauri::Manager;
    let store = app.state::<std::sync::Arc<MeetingStore>>().inner().clone();
    loop {
        std::thread::sleep(Duration::from_millis(200));
        match store.get(id).map(|r| r.status) {
            Some(MeetingStatus::Done) => {
                info!(
                    "Test mode: {which} meeting done {:.1}s after its stop",
                    stopped.elapsed().as_secs_f64()
                );
                return;
            }
            Some(MeetingStatus::Failed { error }) => {
                warn!("Test mode: the {which} meeting failed: {error}");
                return;
            }
            None => {
                info!("Test mode: no speech, the {which} meeting was removed");
                return;
            }
            _ => {}
        }
    }
}

/// Logs the meeting's title as the list shows it.
fn log_title(app: &tauri::AppHandle, id: &str, when: &str) {
    use crate::meeting::store::MeetingStore;
    use tauri::Manager;
    if let Some(r) = app.state::<std::sync::Arc<MeetingStore>>().get(id) {
        info!(
            "Test mode: Meeting title {when}: {:?} (provisional: {})",
            r.title, r.title_provisional
        );
    }
}

/// Records one meeting for `hold` seconds, then logs how long processing
/// took once the note is written. With [`second_meeting`], a second one
/// starts while the first is processed, as on 2026-11-23.
fn drive_meeting(app: &tauri::AppHandle, hold: f64) {
    use crate::meeting::store::{MeetingStatus, MeetingStore};
    use tauri::Manager;
    std::thread::sleep(Duration::from_secs(3));
    info!(
        "Test mode: meeting starts ({hold:.1}s, live transcript {})",
        if no_live() { "off" } else { "on" }
    );
    info!(
        "Test mode: dates follow {:?}",
        crate::commands::meeting::date_format_locale()
    );
    let Some(id) = start_timed(app, "first") else {
        return;
    };
    type_own_notes(app, &id);
    click_pill_later(app, "first", &id);
    #[cfg(meetings)]
    toggle_screen_later(app, &id);
    std::thread::sleep(Duration::from_secs_f64(hold));
    log_title(app, &id, "before the stop");
    let stopped = Instant::now();
    if let Err(e) = crate::meeting::stop_meeting(app) {
        warn!("Test mode: the meeting didn't stop: {e}");
        return;
    }
    if let Some((length, gap)) = second_meeting() {
        std::thread::sleep(Duration::from_secs_f64(gap));
        let Some(second) = start_timed(app, "second") else {
            return;
        };
        click_pill_later(app, "second", &second);
        std::thread::sleep(Duration::from_secs_f64(length));
        let second_stopped = Instant::now();
        if let Err(e) = crate::meeting::stop_meeting(app) {
            warn!("Test mode: the second meeting didn't stop: {e}");
            return;
        }
        wait_processed(app, &id, "first", stopped);
        wait_processed(app, &second, "second", second_stopped);
        info!("Test mode: meeting processed");
        return;
    }
    let store = app.state::<std::sync::Arc<MeetingStore>>().inner().clone();
    loop {
        std::thread::sleep(Duration::from_millis(200));
        match store.get(&id).map(|r| r.status) {
            Some(MeetingStatus::Done) => {
                log_title(app, &id, "when done");
                log_own_notes(&store, &id);
                #[cfg(meetings)]
                test_voices(app, &id);
                #[cfg(meetings)]
                test_fix_word(app, &id);
                #[cfg(meetings)]
                test_rewrite_summary(app, &id);
                info!(
                    "Test mode: meeting processed {:.1}s after the stop",
                    stopped.elapsed().as_secs_f64()
                );
                #[cfg(meetings)]
                if with_screen() || !screen_toggles().is_empty() {
                    log_video(&id, stopped);
                }
                return;
            }
            Some(MeetingStatus::Failed { error }) => {
                warn!("Test mode: the meeting failed: {error}");
                return;
            }
            // Only a meeting without speech leaves the list by itself.
            None => {
                info!(
                    "Test mode: no speech, the meeting was removed {:.1}s after the stop",
                    stopped.elapsed().as_secs_f64()
                );
                return;
            }
            _ => {}
        }
    }
}

/// "Meeting with screen" in the test (`crate::video`, macOS and Windows).
#[cfg(meetings)]
fn video_start_or_ask(app: &tauri::AppHandle) -> Result<String, String> {
    crate::video::start_or_ask(app, Some("Test".into()))
}
#[cfg(meetings)]
fn video_start(app: &tauri::AppHandle) -> Result<String, String> {
    crate::video::start(app, Some("Test".into()))
}
#[cfg(not(meetings))]
fn video_start_or_ask(_app: &tauri::AppHandle) -> Result<String, String> {
    Err("screen recording needs macOS or Windows".to_string())
}
#[cfg(not(meetings))]
fn video_start(_app: &tauri::AppHandle) -> Result<String, String> {
    Err("screen recording needs macOS or Windows".to_string())
}

/// Waits for the test meeting's screen video and logs where it is, for
/// `scripts/test-meeting.sh` to check its resolution, frame rate and size.
#[cfg(meetings)]
fn log_video(id: &str, stopped: Instant) {
    while stopped.elapsed() < Duration::from_secs(300) {
        let found: Vec<_> = crate::video::list()
            .into_iter()
            .filter(|m| m.meeting_id == id)
            .collect();
        // A screen that never started leaves no folder
        // (SOKKI_TEST_SCREEN_FAIL); the meeting was processed by now.
        if found.is_empty() && stopped.elapsed() > Duration::from_secs(5) {
            warn!("Test mode: the screen video: none for meeting {id}");
            return;
        }
        let finished = found
            .iter()
            .all(|m| m.status == "ready" || m.status == "failed");
        if !found.is_empty() && finished {
            // Oldest first: the order they were recorded in.
            for meta in found.iter().rev() {
                if meta.status == "failed" {
                    warn!("Test mode: the screen video failed: {:?}", meta.error);
                    continue;
                }
                let file = std::path::Path::new(&meta.folder)
                    .join(meta.rendered.as_deref().unwrap_or_default());
                let bytes = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
                info!(
                    "Test mode: screen video ready {:.1}s after the stop: {} ({bytes} bytes, {:.1}s recorded, {})",
                    stopped.elapsed().as_secs_f64(),
                    file.display(),
                    meta.duration_s,
                    if crate::video::test_capture() { "test file" } else { "real capture" }
                );
            }
            info!(
                "Test mode: {} screen video(s) for meeting {id}",
                found.len()
            );
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    warn!("Test mode: the screen video was not ready after 300 s");
}

/// "Neu" and "Vorherige zurück" at the summary, after a test meeting with
/// `SOKKI_TEST_REWRITE=1`: marks the summary as the old one, has it written
/// again, then takes the old one back. Logs whether the mark went and came
/// back, never the note's text.
#[cfg(meetings)]
fn test_rewrite_summary(app: &tauri::AppHandle, id: &str) {
    use crate::meeting::store::{MeetingStore, SummaryRedo};
    use tauri::Manager;
    if std::env::var_os("SOKKI_TEST_REWRITE").is_none() {
        return;
    }
    const MARK: &str = "- Stand vor dem Neuschreiben.";
    let store = app.state::<std::sync::Arc<MeetingStore>>().inner().clone();
    let Some(path) = store.get(id).and_then(|r| r.note_path) else {
        warn!("Test mode: rewrite: no note");
        return;
    };
    let read = || std::fs::read_to_string(&path).unwrap_or_default();
    // The first point under the first heading is the summary's.
    let md = read();
    let Some(point) = md
        .split_once("\n## ")
        .and_then(|(_, rest)| rest.lines().find(|l| l.starts_with("- ")))
    else {
        warn!("Test mode: rewrite: the note has no summary point");
        return;
    };
    let old = md.replacen(point, MARK, 1);
    if std::fs::write(&path, &old).is_err() {
        warn!("Test mode: rewrite: can't mark the note");
        return;
    }
    let clicked = Instant::now();
    if let Err(e) = crate::meeting::summary_redo::start(app, id) {
        warn!("Test mode: rewrite didn't start: {e}");
        return;
    }
    let answered = clicked.elapsed().as_secs_f64() * 1000.0;
    let state = || store.get(id).and_then(|r| r.summary_redo);
    info!(
        "Test mode: rewrite answered in {answered:.1} ms, state {:?}",
        state()
    );
    while state() == Some(SummaryRedo::Running) && clicked.elapsed() < Duration::from_secs(300) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let new = read();
    info!(
        "Test mode: rewrite {:?} after {:.1}s, old point gone {}, model {:?}",
        state(),
        clicked.elapsed().as_secs_f64(),
        !new.contains(MARK),
        store.get(id).and_then(|r| r.summary_model)
    );
    match crate::meeting::summary_redo::restore(app, id) {
        Ok(()) => info!(
            "Test mode: previous summary back, note as before {}, state {:?}",
            read() == old,
            state()
        ),
        Err(e) => warn!("Test mode: restore failed: {e}"),
    }
}

/// Correcting a misheard word (card fix-word-in-meeting), after a test
/// meeting: logs how often each form stands in the note, then
/// `SOKKI_TEST_FIX_WORD="Colibri=Kolibri"` corrects it as the card would
/// (everywhere in this meeting and the earlier test meetings, into the
/// Wörterbuch), takes it back, and does it again so the next test meeting
/// starts with the word learned. The words are made up; test mode only.
#[cfg(meetings)]
fn test_fix_word(app: &tauri::AppHandle, id: &str) {
    use crate::meeting::{fix_word, store::MeetingStore};
    use tauri::Manager;
    let Ok(pair) = std::env::var("SOKKI_TEST_FIX_WORD") else {
        return;
    };
    let Some((from, to)) = pair.split_once('=') else {
        return;
    };
    let store = app.state::<std::sync::Arc<MeetingStore>>().inner().clone();
    let counts = |w: &str| {
        store
            .get(id)
            .and_then(|r| r.note_path)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|md| meeting_core::fix_word::count_in_note(&md, w))
            .unwrap_or_default()
    };
    info!(
        "Test mode: fix word before: {from:?} {:?}, {to:?} {:?}",
        counts(from),
        counts(to)
    );
    let places = match fix_word::places(app, id, from) {
        Ok(p) => p,
        Err(e) => {
            warn!("Test mode: fix word places failed: {e}");
            return;
        }
    };
    info!(
        "Test mode: fix word places: here {} {} {}, other meetings {}, common word {}",
        places.title,
        places.summary,
        places.transcript,
        places.others.len(),
        places.common_word
    );
    let req = || fix_word::FixWord {
        id: id.to_string(),
        from: from.to_string(),
        to: to.to_string(),
        only: None,
        also: places.others.iter().map(|o| o.id.clone()).collect(),
        dictionary: true,
    };
    let heard = || {
        crate::settings::get_settings(app)
            .vocabulary_heard_as
            .iter()
            .any(|h| h.heard == from && h.word == to)
    };
    let in_dict = || {
        crate::settings::get_settings(app)
            .meetings
            .glossary
            .iter()
            .any(|w| w == to)
    };
    let first = match fix_word::fix(app, req()) {
        Ok(r) => {
            info!(
                "Test mode: fixed {} places in {} meetings; after: {from:?} {:?}, {to:?} {:?}; heard as {}, in Wörterbuch {}",
                r.changed,
                r.meetings,
                counts(from),
                counts(to),
                heard(),
                in_dict()
            );
            r.undo
        }
        Err(e) => {
            warn!("Test mode: fix word failed: {e}");
            return;
        }
    };
    match fix_word::undo(app, first) {
        Ok(()) => info!(
            "Test mode: undone; {from:?} {:?}, {to:?} {:?}; heard as {}, in Wörterbuch {}",
            counts(from),
            counts(to),
            heard(),
            in_dict()
        ),
        Err(e) => warn!("Test mode: undo failed: {e}"),
    }
    match fix_word::fix(app, req()) {
        Ok(r) => info!("Test mode: fixed again, {} places, kept", r.changed),
        Err(e) => warn!("Test mode: fix word failed: {e}"),
    }
}

/// Speaker names (board card speaker-names), after a test meeting: logs
/// its speakers, what Sokki proposes, a clip and the voices across the test
/// meetings. `SOKKI_TEST_NAME_SPEAKER="Speaker 2=Lena Vogt <lena@example.com>"`
/// (several with ";") then names them as a click would
/// (`SOKKI_TEST_CONSENT=1`: with the person's consent) and logs the speakers
/// again; `SOKKI_TEST_MAIL_DRY=1` then presses "Send to everyone" without
/// sending.
#[cfg(meetings)]
fn test_voices(app: &tauri::AppHandle, id: &str) {
    use crate::meeting::{store::MeetingStore, voices};
    use tauri::Manager;
    let store = app.state::<std::sync::Arc<MeetingStore>>().inner().clone();
    let speakers = || store.get(id).map(|r| r.speakers).unwrap_or_default();
    info!("Test mode: speakers {:?}", speakers());
    for p in voices::speaker_proposals(app, id) {
        let names: Vec<&str> = p.candidates.iter().map(|c| c.name.as_str()).collect();
        info!("Test mode: proposal for {}: {names:?}", p.speaker);
    }
    if let Some(sp) = speakers().into_iter().last() {
        match voices::clip(app, id, &sp, None) {
            Ok(url) => info!("Test mode: clip of {sp}: {} bytes", url.len()),
            Err(e) => warn!("Test mode: no clip of {sp}: {e:#}"),
        }
    }
    // Several with ";", each with an optional address:
    // "Speaker 2=Lena Vogt <lena@example.com>;Speaker 3=Jonas Weber".
    let naming = std::env::var("SOKKI_TEST_NAME_SPEAKER").unwrap_or_default();
    for one in naming.split(';').filter(|s| !s.trim().is_empty()) {
        let Some((from, to)) = one.split_once('=') else {
            continue;
        };
        let (from, to) = (from.trim().to_string(), to.trim());
        let (to, emails) = match to.split_once('<') {
            Some((n, e)) => (
                n.trim().to_string(),
                vec![e.trim_end_matches('>').trim().to_string()],
            ),
            None => (to.to_string(), Vec::new()),
        };
        let consent = std::env::var_os("SOKKI_TEST_CONSENT").is_some();
        let member = voices::VoiceMember {
            meeting_id: id.to_string(),
            speaker: from.clone(),
        };
        match voices::name_voice(app, &[member], &to, &emails, consent) {
            Ok(n) => info!(
                "Test mode: named {from} {to:?} (consent {consent}), {n} change(s); speakers {:?}",
                speakers()
            ),
            Err(e) => warn!("Test mode: naming {from} failed: {e:#}"),
        }
    }
    // "Kein Sprecher" for one speaker, then "Rückgängig" with
    // SOKKI_TEST_UNDO=1: logs the speakers and the transcript's line count
    // after each (speaker-echo-2026-11.md).
    if let Ok(junk) = std::env::var("SOKKI_TEST_NOT_A_SPEAKER") {
        let lines = || {
            store
                .get(id)
                .and_then(|r| r.note_path)
                .and_then(|p| std::fs::read_to_string(p).ok())
                .map_or(0, |md| md.lines().filter(|l| l.starts_with("**[")).count())
        };
        let before = lines();
        match voices::not_a_speaker(app, id, &junk) {
            Ok(n) => info!(
                "Test mode: {junk} is no speaker ({n} line(s)); speakers {:?}, transcript lines {before} -> {}",
                speakers(),
                lines()
            ),
            Err(e) => warn!("Test mode: no speaker {junk} failed: {e:#}"),
        }
        if std::env::var_os("SOKKI_TEST_UNDO").is_some() {
            match voices::undo_naming(app, id, &junk, "") {
                Ok(()) => info!(
                    "Test mode: undone; speakers {:?}, transcript lines {}",
                    speakers(),
                    lines()
                ),
                Err(e) => warn!("Test mode: undo failed: {e:#}"),
            }
        }
    }
    // "+ Person": someone who was there but said nothing,
    // SOKKI_TEST_ADD_PERSON="Mia Sand <mia@example.com>". Logs the
    // meeting's people and the note's participants (meeting-add-person).
    if let Ok(one) = std::env::var("SOKKI_TEST_ADD_PERSON") {
        let (name, emails) = match one.split_once('<') {
            Some((n, e)) => (
                n.trim().to_string(),
                vec![e.trim_end_matches('>').trim().to_string()],
            ),
            None => (one.trim().to_string(), Vec::new()),
        };
        let participants = || {
            store
                .get(id)
                .and_then(|r| r.note_path)
                .and_then(|p| std::fs::read_to_string(p).ok())
                .map(|md| {
                    md.lines()
                        .skip_while(|l| !l.starts_with("participants:"))
                        .skip(1)
                        .take_while(|l| l.starts_with("  - "))
                        .count()
                })
                .unwrap_or(0)
        };
        let before = participants();
        match crate::meeting::present::add(app, id, &name, emails) {
            Ok(r) => info!(
                "Test mode: added a silent person; speakers {}, present {}, note participants {before} -> {}",
                r.speakers.len(),
                r.present.len(),
                participants()
            ),
            Err(e) => warn!("Test mode: adding a person failed: {e:#}"),
        }
    }
    // "Send to everyone" after naming, as a click would; with
    // SOKKI_TEST_MAIL_DRY the send only logs who would get the notes.
    if std::env::var_os("SOKKI_TEST_MAIL_DRY").is_some() {
        match crate::meeting::mail::send(app, id, false) {
            Ok(m) => info!("Test mode: send button mailed {:?}", m.to),
            Err(e) => info!("Test mode: send button: {e}"),
        }
    }
    // The question at the end: whose voice Sokki may keep.
    let offer = voices::voice_offer(app, id);
    info!("Test mode: voice offer {offer:?}");
    if let Ok(keep) = std::env::var("SOKKI_TEST_KEEP_VOICES") {
        for name in offer
            .iter()
            .filter(|n| keep == "all" || keep.split(',').any(|k| k == *n))
        {
            let member = voices::VoiceMember {
                meeting_id: id.to_string(),
                speaker: name.clone(),
            };
            match voices::name_voice(app, &[member], name, &[], true) {
                Ok(_) => info!("Test mode: kept the voice of {name:?}"),
                Err(e) => warn!("Test mode: keeping {name:?} failed: {e:#}"),
            }
        }
        if let Err(e) = voices::voice_offer_done(app, id) {
            warn!("Test mode: answering the voice offer failed: {e:#}");
        }
        info!(
            "Test mode: voice offer after answering {:?}",
            voices::voice_offer(app, id)
        );
    }
    if let Some(note) = store.get(id).and_then(|r| r.note_path) {
        let md = std::fs::read_to_string(note).unwrap_or_default();
        let lines: Vec<&str> = md
            .lines()
            .filter(|l| l.starts_with("**["))
            .take(4)
            .collect();
        info!("Test mode: transcript starts {lines:?}");
    }
    let page = voices::page(app);
    for v in &page.voices {
        info!(
            "Test mode: voice {:?} in {} meeting(s), {} unnamed, remembered {}, suggestion {:?}, {} line(s)",
            v.name,
            v.meetings,
            v.unnamed,
            v.remembered,
            v.suggestion.as_ref().map(|s| (&s.name, s.invited, s.of)),
            v.lines.len()
        );
    }
    info!("Test mode: {} voice(s) heard once", page.once);
}

/// With `SOKKI_TEST_SAMPLE=1`: plays the sample meeting as its button does
/// (`meeting::sample`, silently in test mode), logs the live transcript as
/// it grows, and how long after the call's end the note was done. Logs
/// "Test mode: sample processed" or "Test mode: the sample failed".
fn drive_sample(app: &tauri::AppHandle) {
    use crate::meeting::store::{MeetingStatus, MeetingStore};
    use tauri::Manager;
    std::thread::sleep(Duration::from_secs(3));
    let started = Instant::now();
    let id = match crate::meeting::sample::start(app) {
        Ok(id) => id,
        Err(e) => {
            warn!("Test mode: the sample failed: {e}");
            return;
        }
    };
    info!("Test mode: sample {id} started");
    let meetings = app.state::<std::sync::Arc<crate::meeting::MeetingManager>>();
    let store = app.state::<std::sync::Arc<MeetingStore>>().inner().clone();
    let mut heard = 0;
    let mut stopped: Option<Instant> = None;
    loop {
        std::thread::sleep(Duration::from_millis(250));
        // Read as the meeting page does: by the meeting's id.
        if let Some(lines) = meetings.heard_for(&id).map(|h| h.lines()) {
            if heard == 0 && !lines.is_empty() {
                info!(
                    "Test mode: live text for another id: {} line(s)",
                    meetings
                        .heard_for("not-this-meeting")
                        .map_or(0, |h| h.lines().len())
                );
            }
            for (at, text) in lines.iter().skip(heard) {
                info!(
                    "Test mode: sample live at {:.1}s: [{at:.1}] {text}",
                    started.elapsed().as_secs_f64()
                );
            }
            heard = heard.max(lines.len());
        }
        let Some(record) = store.get(&id) else {
            warn!("Test mode: the sample failed: its record is gone");
            return;
        };
        if stopped.is_none() && !matches!(record.status, MeetingStatus::Recording) {
            stopped = Some(Instant::now());
            info!(
                "Test mode: sample stopped itself after {:.1}s",
                started.elapsed().as_secs_f64()
            );
        }
        match record.status {
            MeetingStatus::Done => {
                info!(
                    "Test mode: sample processed {:.1}s after the call ended; title {:?}, speakers {:?}, sample {}, warnings {:?}, note {:?}",
                    stopped.map_or(0.0, |s| s.elapsed().as_secs_f64()),
                    record.title,
                    record.speakers,
                    record.sample,
                    record.warnings,
                    record.note_path
                );
                return;
            }
            MeetingStatus::Failed { error } => {
                warn!("Test mode: the sample failed: {error}");
                return;
            }
            _ => {}
        }
    }
}

/// With `SOKKI_TEST_LLM` set: starts the built-in language model the way a
/// summary does (the server bundled with this app, the model in its data
/// folder), asks it one short question, stops it, and logs each step.
fn test_builtin_llm() {
    let settings = sokki_engine::llm::LlmSettings {
        provider: sokki_engine::llm::BUILTIN.into(),
        ..Default::default()
    };
    let t0 = Instant::now();
    let model = match sokki_engine::llm::open(&settings, "Ich") {
        Ok(m) => m,
        Err(e) => {
            warn!("Test mode: built-in language model did not start: {e:#}");
            return;
        }
    };
    let llm = meeting_core::summary::LlmSummarizer::new(model.config());
    match llm.chat_plain("Answer with the single word OK.", "Ping") {
        Ok(reply) => info!(
            "Test mode: built-in language model answered {reply:?} after {:.1}s",
            t0.elapsed().as_secs_f64()
        ),
        Err(e) => warn!("Test mode: built-in language model failed: {e:#}"),
    }
    drop(model);
    info!("Test mode: built-in language model done");
}

//! The dictation cleanup with the person's own Claude Code (Robin,
//! 3.12.2026), against `scripts/fake-llm-cli`: the live steps and the last
//! step go to Claude Code; a signed-out Claude Code hands over to the
//! built-in model instead of holding the dictation. Own test binary: the
//! built-in model's paths are set once per process.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use meeting_core::cli_llm::CliKind;
use sokki_engine::cleanup::{CliCleanup, Engine, Finished, Live};
use sokki_engine::llm;

fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sokki-cleanup-claude-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn fake(tag: &str, mode: &str) -> CliCleanup {
    let dir = temp(tag);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/fake-llm-cli");
    std::fs::copy(script, dir.join("claude")).unwrap();
    std::fs::write(dir.join("fake-cli-mode"), mode).unwrap();
    CliCleanup {
        kind: CliKind::Claude,
        binary: dir.join("claude"),
        model: "sonnet".into(),
    }
}

fn no_builtin() {
    // No built-in server: a fallback finds no model and fails at once.
    llm::set_builtin_paths(llm::BuiltinPaths {
        server: Some("/nonexistent/llama-server".into()),
        models_dir: Some(temp("models")),
    });
}

#[test]
fn claude_code_cleans_the_live_pieces_and_the_rest() {
    no_builtin();
    let engine = Engine::new(llm::CLEANUP_MODEL, Duration::from_secs(60));
    let live = Live::new(&[]).with_piece_words(5);
    let session = engine.begin_cli(live, "a test", Some(fake("ok", "ok")), || {});
    session.text("Also äh das ist der erste Satz. Und äh hier kommt der zweite Satz.");
    let t0 = Instant::now();
    let done = session.finish_by(
        "Also äh das ist der erste Satz. Und äh hier kommt der zweite Satz. Und der dritte äh.",
        Duration::from_secs(30),
        &|| false,
        None,
    );
    let Finished::Cleaned(text) = done else {
        panic!("not cleaned: {done:?}");
    };
    assert!(text.contains("[cleaned]"), "{text}");
    assert!(!text.contains(" äh "), "{text}");
    assert!(text.contains("dritte"), "the rest was cleaned too: {text}");
    assert!(t0.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_signed_out_claude_code_hands_over_instead_of_waiting() {
    no_builtin();
    let engine = Engine::new(llm::CLEANUP_MODEL, Duration::from_secs(60));
    let session = engine.begin_cli(
        Live::new(&[]),
        "a test",
        Some(fake("out", "logged_out")),
        || {},
    );
    let t0 = Instant::now();
    let done = session.finish_by("Hallo äh Welt.", Duration::from_secs(3), &|| false, None);
    // No built-in model here either: the dictation goes in as transcribed
    // (Failed or Late), within the deadline, never stuck.
    assert!(
        matches!(done, Finished::Failed(_) | Finished::Late(_)),
        "{done:?}"
    );
    assert!(t0.elapsed() < Duration::from_secs(5), "{:?}", t0.elapsed());
}

fn fake_copilot(tag: &str, mode: &str) -> (CliCleanup, PathBuf) {
    let dir = temp(tag);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/fake-llm-cli");
    std::fs::copy(script, dir.join("copilot")).unwrap();
    std::fs::write(dir.join("fake-cli-mode"), mode).unwrap();
    let cli = CliCleanup {
        kind: CliKind::Copilot,
        binary: dir.join("copilot"),
        model: "fake-copilot-1".into(),
    };
    (cli, dir.join("calls.log"))
}

#[test]
fn copilot_cleans_live_pieces_and_reuses_warm_server() {
    no_builtin();
    let engine = Engine::new(llm::CLEANUP_MODEL, Duration::from_secs(60));
    let (cli, log_path) = fake_copilot("copilot-ok", "ok");

    // First dictation: live pieces + tail.
    let live = Live::new(&[]).with_piece_words(5);
    let session = engine.begin_cli(live, "a test", Some(cli.clone()), || {});
    session.text("Also äh das ist der erste Satz. Und äh hier kommt der zweite Satz.");
    let t0 = Instant::now();
    let done = session.finish_by(
        "Also äh das ist der erste Satz. Und äh hier kommt der zweite Satz. Und der dritte äh.",
        Duration::from_secs(30),
        &|| false,
        None,
    );
    let Finished::Cleaned(text) = done else {
        panic!("not cleaned: {done:?}");
    };
    assert!(text.contains("[cleaned]"), "{text}");
    assert!(!text.contains(" äh "), "{text}");
    assert!(text.contains("dritte"), "the rest was cleaned too: {text}");
    assert!(t0.elapsed() < Duration::from_secs(20));

    // Second consecutive dictation reuses the exact same warm server.
    let session2 = engine.begin_cli(Live::new(&[]), "a test", Some(cli), || {});
    let done2 = session2.finish_by(
        "Noch äh ein Satz.",
        Duration::from_secs(30),
        &|| false,
        None,
    );
    let Finished::Cleaned(text2) = done2 else {
        panic!("second dictation not cleaned: {done2:?}");
    };
    assert!(text2.contains("[cleaned]"), "{text2}");
    assert!(!text2.contains(" äh "), "{text2}");

    engine.stop_copilot_sync();
    let log = std::fs::read_to_string(&log_path).unwrap_or_default();
    let spawns = log.lines().filter(|l| l.contains("--server")).count();
    assert_eq!(
        spawns, 1,
        "expected 1 warm server spawn across 2 dictations, log:\n{log}"
    );
}

#[test]
fn a_signed_out_copilot_hands_over_instead_of_waiting() {
    no_builtin();
    let engine = Engine::new(llm::CLEANUP_MODEL, Duration::from_secs(60));
    let (cli, _) = fake_copilot("copilot-out", "logged_out");
    let session = engine.begin_cli(Live::new(&[]), "a test", Some(cli), || {});
    let t0 = Instant::now();
    let done = session.finish_by("Hallo äh Welt.", Duration::from_secs(5), &|| false, None);
    engine.stop_copilot_sync();
    assert!(
        matches!(done, Finished::Failed(_) | Finished::Late(_)),
        "{done:?}"
    );
    assert!(t0.elapsed() < Duration::from_secs(8), "{:?}", t0.elapsed());
}

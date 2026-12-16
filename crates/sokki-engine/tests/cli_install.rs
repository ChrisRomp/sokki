//! Installing and signing in a CLI (`sokki_engine::cli_install`) against
//! `scripts/fake-cli-install` and `scripts/fake-llm-cli`: nothing is
//! downloaded, no browser opens, the CLIs on this Mac stay out of it
//! (`SOKKI_CLI_DIRS`). One test: the environment is the whole process's.

use std::path::Path;
use std::sync::Mutex;

use meeting_core::cli_llm::{logged_in, CliKind};
use sokki_engine::{cli_install, llm};

#[test]
fn install_then_sign_in_then_summarise() {
    let dir = std::env::temp_dir().join(format!("sokki-cli-install-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts");
    std::env::set_var("SOKKI_CLI_DIRS", &dir);
    std::env::set_var("SOKKI_CLI_INSTALL_SCRIPT", scripts.join("fake-cli-install"));

    // Nothing here yet.
    llm::forget_found(CliKind::Codex);
    assert!(llm::find_cli(CliKind::Codex, "").is_none());

    // A broken download is an error that says what the installer said.
    std::env::set_var("FAKE_CLI_INSTALL", "fail");
    let e = cli_install::install(CliKind::Codex, &|_| {}).unwrap_err();
    assert!(format!("{e:#}").contains("Connection reset"), "{e:#}");
    std::env::remove_var("FAKE_CLI_INSTALL");

    // Installed: found where the installer put it, signed out.
    let lines = Mutex::new(Vec::<String>::new());
    let path =
        cli_install::install(CliKind::Codex, &|l| lines.lock().unwrap().push(l.into())).unwrap();
    assert_eq!(path, dir.join("codex"));
    assert!(lines
        .lock()
        .unwrap()
        .iter()
        .any(|l| l.contains("installed")));
    assert_eq!(llm::find_cli(CliKind::Codex, ""), Some(path.clone()));
    assert_eq!(logged_in(CliKind::Codex, &path), Some(false));

    // A cancelled sign-in is an error.
    std::env::set_var("FAKE_CLI_LOGIN", "fail");
    assert!(cli_install::sign_in(CliKind::Codex, &path, &|_| {}).is_err());
    std::env::remove_var("FAKE_CLI_LOGIN");
    assert_eq!(logged_in(CliKind::Codex, &path), Some(false));

    // Signed in: the address came through, without anything after it.
    let url = Mutex::new(String::new());
    cli_install::sign_in(CliKind::Codex, &path, &|u| *url.lock().unwrap() = u.into()).unwrap();
    assert!(url
        .lock()
        .unwrap()
        .starts_with("https://auth.example.invalid/oauth/authorize"));
    assert_eq!(logged_in(CliKind::Codex, &path), Some(true));

    // And the summary goes through it.
    let found = llm::found_clis();
    assert!(found
        .iter()
        .any(|c| c.provider == "codex_cli" && c.logged_in == Some(true)));

    // Claude Code the same way (`claude auth login`).
    let claude = cli_install::install(CliKind::Claude, &|_| {}).unwrap();
    std::fs::write(dir.join("fake-cli-mode"), "logged_out").unwrap();
    assert_eq!(logged_in(CliKind::Claude, &claude), Some(false));
    cli_install::sign_in(CliKind::Claude, &claude, &|_| {}).unwrap();
    assert_eq!(logged_in(CliKind::Claude, &claude), Some(true));

    // GitHub Copilot: install via fake installer, verify SDK-backed post-login
    // auth verification rejects an exit-0 login that remains signed out, and
    // verify a real sign-in clears the cached Copilot model catalog.
    let copilot = cli_install::install(CliKind::Copilot, &|_| {}).unwrap();
    assert_eq!(copilot, dir.join("copilot"));
    assert_eq!(logged_in(CliKind::Copilot, &copilot), Some(false));

    std::fs::write(dir.join("fake-copilot-model"), "copilot-pre-login").unwrap();
    let copilot_settings = llm::LlmSettings {
        provider: "copilot_cli".into(),
        ..llm::LlmSettings::default()
    };
    let before_login = llm::copilot_models(&copilot_settings, false).unwrap();
    assert!(
        before_login.iter().any(|m| m.id == "copilot-pre-login"),
        "expected pre-login model in catalog: {before_login:?}"
    );
    // Change the model on disk and confirm the cache serves the pre-login entry
    // until sign-in invalidates it.
    std::fs::write(dir.join("fake-copilot-model"), "copilot-post-login").unwrap();
    let still_cached = llm::copilot_models(&copilot_settings, false).unwrap();
    assert!(
        still_cached.iter().any(|m| m.id == "copilot-pre-login"),
        "catalog should remain cached before sign-in: {still_cached:?}"
    );

    // A login command that exits 0 but leaves auth.getStatus signed out must fail
    // and leave the cached catalog untouched.
    std::env::set_var("FAKE_CLI_LOGIN", "stay_logged_out");
    let err = cli_install::sign_in(CliKind::Copilot, &copilot, &|_| {}).unwrap_err();
    std::env::remove_var("FAKE_CLI_LOGIN");
    assert!(
        format!("{err:#}").contains("still signed out"),
        "unexpected error for signed-out exit-0 login: {err:#}"
    );
    assert_eq!(logged_in(CliKind::Copilot, &copilot), Some(false));
    let after_failed_login = llm::copilot_models(&copilot_settings, false).unwrap();
    assert!(
        after_failed_login
            .iter()
            .any(|m| m.id == "copilot-pre-login"),
        "rejected sign-in should not invalidate cached catalog: {after_failed_login:?}"
    );

    // Successful sign-in updates auth.getStatus and clears the cached catalog so
    // the next non-forced fetch observes the post-login models.
    let copilot_url = Mutex::new(String::new());
    cli_install::sign_in(CliKind::Copilot, &copilot, &|u| {
        *copilot_url.lock().unwrap() = u.into();
    })
    .unwrap();
    assert!(copilot_url
        .lock()
        .unwrap()
        .starts_with("https://auth.example.invalid/oauth/authorize"));
    assert_eq!(logged_in(CliKind::Copilot, &copilot), Some(true));
    let after_login = llm::copilot_models(&copilot_settings, false).unwrap();
    assert!(
        after_login.iter().any(|m| m.id == "copilot-post-login")
            && !after_login.iter().any(|m| m.id == "copilot-pre-login"),
        "successful sign-in must clear the cached Copilot catalog: {after_login:?}"
    );

    let calls = std::fs::read_to_string(dir.join("calls.log")).unwrap();
    assert!(calls.contains("codex login\n"), "{calls}");
    assert!(calls.contains("claude auth login --claudeai\n"), "{calls}");
    assert!(calls.contains("copilot login\n"), "{calls}");

    let _ = std::fs::remove_dir_all(&dir);
}

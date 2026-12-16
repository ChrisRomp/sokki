//! Installs Claude Code or Codex for the person and signs them in, so a
//! better summary model is one click away (card notes-paths-styles,
//! `docs/research/notes-paths-2026-12.md`).
//!
//! - **Install:** the vendor's own installer, unchanged, as its docs say to
//!   run it: `curl -fsSL https://chatgpt.com/codex/install.sh | sh` (checks
//!   the SHA-256, puts `codex` in `~/.local/bin`) and `curl -fsSL
//!   https://claude.ai/install.sh | bash` (checks the checksum, `claude` in
//!   `~/.local/bin`). No terminal: the installers skip their questions
//!   without one (`CODEX_NON_INTERACTIVE=1`, no `/dev/tty`).
//! - **Sign in:** the CLI's own login (`codex login`, `claude auth login`).
//!   It opens the browser itself and ends when the person has signed in.
//!   Sokki never sees or keeps the credentials: Anthropic's terms allow "an
//!   end user signing in to the unmodified Claude Code binary with their own
//!   Claude subscription" and forbid an app to intermediate them
//!   (https://code.claude.com/docs/en/legal-and-compliance).
//!
//! Tests: `SOKKI_CLI_INSTALL_SCRIPT` replaces the installer with a local
//! script, and `SOKKI_CLI_DIRS` (in `llm::find_cli`) limits where CLIs are
//! looked for; `scripts/fake-cli-install` puts `scripts/fake-llm-cli` there.

use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use meeting_core::cli_llm::CliKind;

/// How long an install may take (a 100 MB download on a slow line).
const INSTALL_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// How long the person has to sign in in the browser.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// The vendor's install command for `kind`, for `sh -c` (on Windows for
/// PowerShell's `-Command`).
fn install_command(kind: CliKind) -> Option<String> {
    if let Ok(script) = std::env::var("SOKKI_CLI_INSTALL_SCRIPT") {
        if !script.trim().is_empty() {
            return Some(if cfg!(windows) {
                format!("& '{}' {}", script.trim(), kind.binary())
            } else {
                format!("/bin/sh '{}' {}", script.trim(), kind.binary())
            });
        }
    }
    // Windows: Claude Code's PowerShell installer (`claude.exe` in
    // `%USERPROFILE%\.local\bin`, https://code.claude.com/docs/en/setup).
    // Codex's docs give no Windows command Sokki could run.
    if cfg!(windows) {
        return match kind {
            CliKind::Claude => Some("irm https://claude.ai/install.ps1 | iex".into()),
            CliKind::Copilot => Some(
                "winget install --id GitHub.Copilot --accept-source-agreements --accept-package-agreements"
                    .into(),
            ),
            CliKind::Codex | CliKind::OpenCode => None,
        };
    }
    match kind {
        CliKind::Codex => Some("curl -fsSL https://chatgpt.com/codex/install.sh | sh".into()),
        CliKind::Claude => Some("curl -fsSL https://claude.ai/install.sh | bash".into()),
        CliKind::Copilot => Some("curl -fsSL https://gh.io/copilot-install | bash".into()),
        CliKind::OpenCode => None,
    }
}

/// Installs the CLI with its vendor's installer and returns where it is
/// now. Blocks for up to 15 minutes; call it off the main thread. Each
/// output line goes to `progress` (for the log and the app's status line).
pub fn install(kind: CliKind, progress: &dyn Fn(&str)) -> Result<PathBuf> {
    let cmd = install_command(kind)
        .with_context(|| format!("{} can't be installed by Sokki", kind.label()))?;
    log::info!("Installing {}: {cmd}", kind.label());
    let home = meeting_core::cli_llm::home_dir();
    let mut shell = if cfg!(windows) {
        let mut c = Command::new("powershell.exe");
        c.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &cmd,
        ]);
        c
    } else {
        let mut c = Command::new("/bin/sh");
        c.args(["-c", &cmd]);
        c
    };
    shell
        .env("CODEX_NON_INTERACTIVE", "1")
        .env(
            "PATH",
            meeting_core::cli_llm::child_path(&home.join(".local").join("bin").join(kind.binary())),
        )
        .current_dir(&home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    meeting_core::cli_llm::no_window(&mut shell);
    let mut child = shell.spawn().context("could not start the installer")?;
    let out = lines_of(&mut child);
    let started = Instant::now();
    let mut tail: Vec<String> = Vec::new();
    let status = loop {
        while let Ok(line) = out.try_recv() {
            log::info!("{} installer: {line}", kind.label());
            progress(&line);
            tail.push(line);
            if tail.len() > 8 {
                tail.remove(0);
            }
        }
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if started.elapsed() > INSTALL_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            bail!("the {} installer took longer than 15 minutes", kind.label());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    // The last lines, after the process ended.
    std::thread::sleep(Duration::from_millis(50));
    while let Ok(line) = out.try_recv() {
        log::info!("{} installer: {line}", kind.label());
        tail.push(line);
    }
    if !status.success() {
        bail!(
            "the {} installer failed ({status}): {}",
            kind.label(),
            tail.join(" | ")
        );
    }
    crate::llm::forget_found(kind);
    if kind == CliKind::Copilot {
        crate::llm::forget_copilot_models();
    }
    let path = crate::llm::find_cli(kind, "").with_context(|| {
        format!(
            "the {} installer ended, but Sokki can't find `{}` (last lines: {})",
            kind.label(),
            kind.binary(),
            tail.join(" | ")
        )
    })?;
    log::info!("{} installed at {}", kind.label(), path.display());
    Ok(path)
}

/// Signs the person in with the CLI's own login: it opens the browser and
/// ends once they've signed in. `url` gets the sign-in address the CLI
/// prints, for a "browser didn't open?" link. Blocks for up to 15 minutes.
pub fn sign_in(kind: CliKind, path: &std::path::Path, url: &dyn Fn(&str)) -> Result<()> {
    let args: &[&str] = match kind {
        CliKind::Codex | CliKind::Copilot => &["login"],
        CliKind::Claude => &["auth", "login", "--claudeai"],
        CliKind::OpenCode => bail!("OpenCode signs in in its own settings"),
    };
    log::info!(
        "Signing in to {}: {} {}",
        kind.label(),
        path.display(),
        args.join(" ")
    );
    let home = meeting_core::cli_llm::home_dir();
    let mut login = Command::new(path);
    login
        .args(args)
        .env("PATH", meeting_core::cli_llm::child_path(path))
        .current_dir(&home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    meeting_core::cli_llm::no_window(&mut login);
    let mut child = login
        .spawn()
        .with_context(|| format!("could not start {}", path.display()))?;
    let out = lines_of(&mut child);
    let started = Instant::now();
    let mut said_url = false;
    let mut tail: Vec<String> = Vec::new();
    let status = loop {
        while let Ok(line) = out.try_recv() {
            // The address is the one thing worth passing on; the rest goes
            // to the log without query strings (they hold one-time codes).
            if let Some(u) = line.split_whitespace().find(|w| w.starts_with("https://")) {
                if !said_url {
                    url(u);
                    said_url = true;
                }
            }
            log::info!(
                "{} login: {}",
                kind.label(),
                line.split('?').next().unwrap_or("")
            );
            tail.push(line.split('?').next().unwrap_or("").to_string());
            if tail.len() > 6 {
                tail.remove(0);
            }
        }
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if started.elapsed() > LOGIN_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            bail!("no sign-in within 15 minutes");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if !status.success() {
        bail!(
            "{} sign-in failed ({status}): {}",
            kind.label(),
            tail.join(" | ")
        );
    }
    match meeting_core::cli_llm::logged_in(kind, path) {
        Some(false) => bail!("{} says it is still signed out", kind.label()),
        _ => {
            if kind == CliKind::Copilot {
                crate::llm::forget_copilot_models();
            }
            Ok(())
        }
    }
}

/// Every stdout and stderr line of `child`, as they come.
fn lines_of(child: &mut std::process::Child) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    fn pump(r: impl Read + Send + 'static, tx: mpsc::Sender<String>) {
        std::thread::spawn(move || {
            for line in BufReader::new(r).lines().map_while(Result::ok) {
                let line = strip_ansi(&line);
                if !line.trim().is_empty() && tx.send(line).is_err() {
                    break;
                }
            }
        });
    }
    if let Some(o) = child.stdout.take() {
        pump(o, tx.clone());
    }
    if let Some(e) = child.stderr.take() {
        pump(e, tx);
    }
    rx
}

/// The line without terminal colour codes.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_colours() {
        assert_eq!(strip_ansi("\u{1b}[32m✓\u{1b}[0m done"), "✓ done");
    }

    #[test]
    #[cfg(windows)]
    fn vendor_installers_on_windows() {
        if std::env::var_os("SOKKI_CLI_INSTALL_SCRIPT").is_some() {
            return;
        }
        assert_eq!(
            install_command(CliKind::Claude).unwrap(),
            "irm https://claude.ai/install.ps1 | iex"
        );
        assert_eq!(
            install_command(CliKind::Copilot).unwrap(),
            "winget install --id GitHub.Copilot --accept-source-agreements --accept-package-agreements"
        );
        assert!(install_command(CliKind::Codex).is_none());
    }

    #[test]
    #[cfg(not(windows))]
    fn vendor_installers() {
        if std::env::var_os("SOKKI_CLI_INSTALL_SCRIPT").is_some() {
            return;
        }
        assert_eq!(
            install_command(CliKind::Codex).unwrap(),
            "curl -fsSL https://chatgpt.com/codex/install.sh | sh"
        );
        assert_eq!(
            install_command(CliKind::Claude).unwrap(),
            "curl -fsSL https://claude.ai/install.sh | bash"
        );
        assert_eq!(
            install_command(CliKind::Copilot).unwrap(),
            "curl -fsSL https://gh.io/copilot-install | bash"
        );
        assert!(install_command(CliKind::OpenCode).is_none());
    }
}

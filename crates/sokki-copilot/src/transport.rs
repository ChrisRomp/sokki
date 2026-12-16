//! Out-of-process stdio subprocess management for the user's `copilot` CLI.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use copilot_sdk::{Client, ClientMode};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

use crate::error::{classify_error, CopilotError, FailureKind};

const STDERR_RING_LIMIT: usize = 16;

/// CLI arguments used to launch `copilot` as an isolated stdio JSON-RPC server.
///
/// Built-in MCP servers, custom instructions, auto-updates, client telemetry,
/// interactive `ask_user`, and disk logs are disabled so session startup stays
/// fast (~30 ms) and deterministic.
pub fn spawn_args() -> Vec<OsString> {
    [
        "--server",
        "--stdio",
        "--no-auto-update",
        "--disable-client-telemetry",
        "--disable-builtin-mcps",
        "--no-custom-instructions",
        "--no-ask-user",
        "--log-level",
        "none",
    ]
    .into_iter()
    .map(OsString::from)
    .collect()
}

/// Owned child process and ephemeral working directory.
///
/// Dropping this guard terminates the child process if it is still running and
/// removes the temporary scratch directory.
pub struct ChildGuard {
    child: Option<Child>,
    temp_dir: Option<PathBuf>,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
}

impl ChildGuard {
    /// Return the last few lines written to stderr by the child process.
    pub fn stderr_summary(&self) -> String {
        let Ok(buf) = self.stderr_tail.lock() else {
            return String::new();
        };
        buf.iter().cloned().collect::<Vec<_>>().join(" | ")
    }

    /// Gracefully stop the client and terminate/reap the child process.
    pub async fn shutdown(mut self, client: Client) {
        let _ = tokio::time::timeout(Duration::from_secs(2), client.stop()).await;
        if let Some(mut child) = self.child.take() {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
        }
        if let Some(dir) = self.temp_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.start_kill();
        }
        if let Some(dir) = self.temp_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Create an isolated ephemeral scratch directory containing `work/` and `config/`.
pub fn create_scratch_dirs() -> Result<(PathBuf, PathBuf, PathBuf), CopilotError> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "sokki-copilot-{}-{seq}-{nanos}",
        std::process::id()
    ));
    let work_dir = root.join("work");
    let config_dir = root.join("config");
    std::fs::create_dir_all(&work_dir)
        .and_then(|()| std::fs::create_dir_all(&config_dir))
        .map_err(|e| CopilotError::new(FailureKind::Failed, format!("scratch dir failed: {e}")))?;
    Ok((root, work_dir, config_dir))
}

/// Spawn `binary` in stdio server mode and complete the SDK protocol handshake.
pub async fn spawn_client(
    binary: &Path,
    background: bool,
    startup_timeout: Duration,
) -> Result<(Client, ChildGuard, PathBuf, PathBuf), CopilotError> {
    let (root, work_dir, config_dir) = create_scratch_dirs()?;
    let args = spawn_args();

    let mut cmd = build_command(binary, &args, background);
    cmd.current_dir(&work_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd.spawn().map_err(|e| {
        let _ = std::fs::remove_dir_all(&root);
        if e.kind() == std::io::ErrorKind::NotFound {
            CopilotError::new(
                FailureKind::Missing,
                format!("{} not found: {e}", binary.display()),
            )
        } else {
            classify_error(&format!("failed to start {}: {e}", binary.display()), "")
        }
    })?;

    let stdout = child.stdout.take().ok_or_else(|| {
        let _ = child.start_kill();
        let _ = std::fs::remove_dir_all(&root);
        CopilotError::new(FailureKind::Failed, "copilot stdout pipe missing")
    })?;
    let stdin = child.stdin.take().ok_or_else(|| {
        let _ = child.start_kill();
        let _ = std::fs::remove_dir_all(&root);
        CopilotError::new(FailureKind::Failed, "copilot stdin pipe missing")
    })?;
    let stderr = child.stderr.take();

    let stderr_tail = Arc::new(Mutex::new(VecDeque::with_capacity(STDERR_RING_LIMIT)));
    if let Some(stderr) = stderr {
        let tail = Arc::clone(&stderr_tail);
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                log::debug!("copilot stderr: {trimmed}");
                if let Ok(mut guard) = tail.lock() {
                    if guard.len() >= STDERR_RING_LIMIT {
                        guard.pop_front();
                    }
                    guard.push_back(trimmed.to_string());
                }
            }
        });
    }

    let guard = ChildGuard {
        child: Some(child),
        temp_dir: Some(root),
        stderr_tail,
    };

    let client = Client::from_streams(ClientMode::Empty, stdout, stdin, work_dir.clone())
        .map_err(|e| classify_error(&e.to_string(), &guard.stderr_summary()))?;

    match tokio::time::timeout(startup_timeout, client.verify_protocol_version()).await {
        Ok(Ok(())) => Ok((client, guard, work_dir, config_dir)),
        Ok(Err(e)) => {
            let stderr = guard.stderr_summary();
            guard.shutdown(client).await;
            Err(classify_error(&e.to_string(), &stderr))
        }
        Err(_) => {
            let stderr = guard.stderr_summary();
            guard.shutdown(client).await;
            Err(CopilotError::new(
                FailureKind::Timeout,
                if stderr.is_empty() {
                    format!(
                        "copilot server handshake timed out after {}s",
                        startup_timeout.as_secs()
                    )
                } else {
                    format!("copilot server handshake timed out: {stderr}")
                },
            ))
        }
    }
}

fn build_command(binary: &Path, args: &[OsString], background: bool) -> Command {
    #[cfg(target_os = "macos")]
    if background && Path::new("/usr/sbin/taskpolicy").exists() {
        let mut cmd = Command::new("/usr/sbin/taskpolicy");
        cmd.arg("-b").arg(binary).args(args);
        return cmd;
    }

    #[cfg(not(target_os = "macos"))]
    let _ = background;

    let mut cmd = Command::new(binary);
    cmd.args(args);

    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_args_enforce_stdio_and_isolation() {
        let args: Vec<String> = spawn_args()
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--server".to_string()));
        assert!(args.contains(&"--stdio".to_string()));
        assert!(args.contains(&"--no-auto-update".to_string()));
        assert!(args.contains(&"--disable-client-telemetry".to_string()));
        assert!(args.contains(&"--disable-builtin-mcps".to_string()));
        assert!(args.contains(&"--no-custom-instructions".to_string()));
        assert!(args.contains(&"--no-ask-user".to_string()));
        assert!(!args.contains(&"-p".to_string()));
    }
}

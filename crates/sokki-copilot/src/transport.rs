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
/// Dropping this guard terminates the entire child process group/tree if still
/// running and removes the temporary scratch directory.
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

    /// Gracefully stop the client and terminate/reap the entire child process tree.
    pub async fn shutdown(mut self, client: Client) {
        let _ = tokio::time::timeout(Duration::from_secs(2), client.stop()).await;
        if let Some(mut child) = self.child.take() {
            stop_child_tree(&mut child).await;
        }
        if let Some(dir) = self.temp_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            kill_child_tree_now(&mut child);
        }
        if let Some(dir) = self.temp_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Gracefully signal the child's process group/tree, escalate to SIGKILL if
/// anything remains alive, and reap the leader child process.
async fn stop_child_tree(child: &mut Child) {
    #[cfg(unix)]
    if let Some(pgid) = child.id() {
        // The leader has not been reaped yet, so its PID/PGID cannot be reused
        // while we signal the process group.
        let target = format!("-{pgid}");
        let _ = tokio::process::Command::new("/bin/kill")
            .args(["-TERM", &target])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;

        let deadline = tokio::time::Instant::now() + Duration::from_millis(300);
        while tokio::time::Instant::now() < deadline {
            if !process_group_alive(pgid).await {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }

        let _ = tokio::process::Command::new("/bin/kill")
            .args(["-KILL", &target])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
    }

    #[cfg(windows)]
    if let Some(pid) = child.id() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut kill = tokio::process::Command::new("taskkill");
        kill.args(["/T", "/F", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        let _ = kill.status().await;
    }

    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
}

/// Synchronous process-tree kill used from `Drop` and early spawn-failure paths.
fn kill_child_tree_now(child: &mut Child) {
    #[cfg(unix)]
    if let Some(pgid) = child.id() {
        let _ = std::process::Command::new("/bin/kill")
            .args(["-KILL", &format!("-{pgid}")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    #[cfg(windows)]
    if let Some(pid) = child.id() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }

    let _ = child.start_kill();
}

#[cfg(unix)]
async fn process_group_alive(pgid: u32) -> bool {
    tokio::process::Command::new("/bin/kill")
        .args(["-0", &format!("-{pgid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .is_ok_and(|s| s.success())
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
///
/// When `env_path` is provided, it is set as the child's `PATH` so launchers
/// (Homebrew, npm, nvm, Volta, Windows shims) can resolve their runtime even
/// when Sokki was launched from Finder with a minimal inherited `PATH`.
pub async fn spawn_client(
    binary: &Path,
    background: bool,
    startup_timeout: Duration,
    env_path: Option<&str>,
) -> Result<(Client, ChildGuard, PathBuf, PathBuf), CopilotError> {
    let (root, work_dir, config_dir) = create_scratch_dirs()?;
    let args = spawn_args();

    let mut cmd = build_command(binary, &args, background, env_path);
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
        kill_child_tree_now(&mut child);
        let _ = std::fs::remove_dir_all(&root);
        CopilotError::new(FailureKind::Failed, "copilot stdout pipe missing")
    })?;
    let stdin = child.stdin.take().ok_or_else(|| {
        kill_child_tree_now(&mut child);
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
            // Give the stderr reader task a brief tick to drain final lines
            // written right before the child exited.
            tokio::time::sleep(Duration::from_millis(25)).await;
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

fn build_command(
    binary: &Path,
    args: &[OsString],
    background: bool,
    env_path: Option<&str>,
) -> Command {
    #[cfg(target_os = "macos")]
    let mut cmd = if background && Path::new("/usr/sbin/taskpolicy").exists() {
        let mut c = Command::new("/usr/sbin/taskpolicy");
        c.arg("-b").arg(binary).args(args);
        c
    } else {
        let mut c = Command::new(binary);
        c.args(args);
        c
    };

    #[cfg(not(target_os = "macos"))]
    let mut cmd = {
        let _ = background;
        let mut c = Command::new(binary);
        c.args(args);
        c
    };

    if let Some(path) = env_path.filter(|p| !p.trim().is_empty()) {
        cmd.env("PATH", path);
    }

    #[cfg(unix)]
    {
        cmd.process_group(0);
    }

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

    #[tokio::test]
    async fn spawn_client_missing_binary_returns_missing() {
        let err = match spawn_client(
            Path::new("/nonexistent/sokki-copilot-missing-bin"),
            false,
            Duration::from_secs(2),
            None,
        )
        .await
        {
            Ok(_) => panic!("expected Missing error"),
            Err(err) => err,
        };
        assert_eq!(err.failure, FailureKind::Missing);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn spawn_client_timeout_stops_process_tree_passes_path_and_cleans_scratch() {
        use std::os::unix::fs::PermissionsExt;

        let fixture_dir = std::env::temp_dir().join(format!(
            "sokki-copilot-transport-test-hang-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&fixture_dir);
        std::fs::create_dir_all(&fixture_dir).unwrap();

        let marker = fixture_dir.join("marker.txt");
        let script = fixture_dir.join("fake-copilot.sh");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\n\
                 /bin/sleep 60 &\n\
                 CHILD_PID=$!\n\
                 printf '%s\\n%s\\n%s\\n%s\\n' \"$$\" \"$CHILD_PID\" \"$PWD\" \"$PATH\" > \"{}\"\n\
                 /bin/sleep 60\n",
                marker.display()
            ),
        )
        .unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();

        let custom_path = "/custom/nvm/bin:/usr/bin:/bin";
        let err = match spawn_client(
            &script,
            false,
            Duration::from_millis(600),
            Some(custom_path),
        )
        .await
        {
            Ok(_) => panic!("expected Timeout error"),
            Err(err) => err,
        };
        assert_eq!(err.failure, FailureKind::Timeout, "unexpected error: {err}");

        let info = std::fs::read_to_string(&marker).expect("fake script wrote marker");
        let lines: Vec<&str> = info.lines().collect();
        assert_eq!(lines.len(), 4, "unexpected marker contents: {info:?}");
        let leader_pid: u32 = lines[0].parse().unwrap();
        let grandchild_pid: u32 = lines[1].parse().unwrap();
        let work_dir = PathBuf::from(lines[2]);
        let seen_path = lines[3];

        assert_eq!(seen_path, custom_path, "extended PATH must reach child");

        // Scratch root (parent of work/) must be cleaned up.
        let scratch_root = work_dir.parent().unwrap();
        assert!(
            !scratch_root.exists(),
            "scratch root {} was not removed",
            scratch_root.display()
        );

        // Both the leader and its background grandchild must be dead.
        for pid in [leader_pid, grandchild_pid] {
            let mut alive = true;
            for _ in 0..20 {
                let status = std::process::Command::new("/bin/kill")
                    .args(["-0", &pid.to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .unwrap();
                if !status.success() {
                    alive = false;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            assert!(!alive, "process {pid} survived timeout shutdown");
        }

        let _ = std::fs::remove_dir_all(&fixture_dir);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn spawn_client_early_exit_classifies_stderr_and_cleans_scratch() {
        use std::os::unix::fs::PermissionsExt;

        let fixture_dir = std::env::temp_dir().join(format!(
            "sokki-copilot-transport-test-exit-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&fixture_dir);
        std::fs::create_dir_all(&fixture_dir).unwrap();

        let marker = fixture_dir.join("pwd.txt");
        let script = fixture_dir.join("fake-copilot-exit.sh");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\n\
                 printf '%s' \"$PWD\" > \"{}\"\n\
                 echo 'HTTP 401 Unauthorized: please run copilot login' >&2\n\
                 exit 1\n",
                marker.display()
            ),
        )
        .unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();

        let err = match spawn_client(&script, false, Duration::from_secs(5), None).await {
            Ok(_) => panic!("expected LoggedOut error"),
            Err(err) => err,
        };
        assert_eq!(
            err.failure,
            FailureKind::LoggedOut,
            "unexpected error: {err}"
        );

        let work_dir = PathBuf::from(std::fs::read_to_string(&marker).unwrap());
        let scratch_root = work_dir.parent().unwrap();
        assert!(
            !scratch_root.exists(),
            "scratch root {} was not removed after early exit",
            scratch_root.display()
        );

        let _ = std::fs::remove_dir_all(&fixture_dir);
    }
}

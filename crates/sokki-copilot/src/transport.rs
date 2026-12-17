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
#[cfg(test)]
use tokio::sync::Notify;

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
    #[cfg(windows)]
    job: Option<win_job::WinJob>,
    temp_dir: Option<PathBuf>,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
    #[cfg(test)]
    stderr_notify: Arc<Notify>,
}

impl ChildGuard {
    /// Return the last few lines written to stderr by the child process.
    ///
    /// Intended for single-owner child lifetimes (one-shot calls and warm-server
    /// startup handshakes before any turn runs). Multi-turn warm servers must
    /// not attribute process-wide stderr to individual turns.
    pub fn stderr_summary(&self) -> String {
        let Ok(ring) = self.stderr_tail.lock() else {
            return String::new();
        };
        ring.iter().cloned().collect::<Vec<_>>().join(" | ")
    }

    /// Wait until the background stderr reader has buffered a line matching
    /// `needle`, or `timeout` elapses. Used by regression tests to eliminate
    /// scheduling races between stdout responses and stderr ingestion.
    #[cfg(test)]
    pub(crate) async fn wait_for_stderr_contains(&self, needle: &str, timeout: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let notified = self.stderr_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.stderr_summary().contains(needle) {
                return true;
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return false;
            }
            if tokio::time::timeout(remaining, notified).await.is_err() {
                return self.stderr_summary().contains(needle);
            }
        }
    }

    /// Returns `true` if the underlying child process has exited (or was
    /// already reaped/cleared), without reaping a Unix process-group leader so
    /// its PGID stays reserved until [`shutdown`](Self::shutdown).
    pub fn has_exited(&mut self) -> bool {
        let Some(child) = self.child.as_mut() else {
            return true;
        };
        #[cfg(unix)]
        {
            let Some(pid) = child.id() else {
                return true;
            };
            // SAFETY: `siginfo_t` is POD; zero-initialization before `waitid`
            // is standard POSIX usage and `WNOWAIT` guarantees the child is not
            // reaped so its PGID cannot be reused prematurely.
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            let rc = unsafe {
                libc::waitid(
                    libc::P_PID,
                    pid,
                    &mut info,
                    libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                )
            };
            if rc != 0 {
                let err = std::io::Error::last_os_error();
                err.raw_os_error() == Some(libc::ECHILD)
            } else {
                info.si_signo != 0
            }
        }
        #[cfg(not(unix))]
        {
            matches!(child.try_wait(), Ok(Some(_)))
        }
    }

    /// Immediately terminate the entire child process tree, reap the leader
    /// process, and remove the ephemeral scratch directory. Used when startup
    /// is cancelled mid-handshake so callers (e.g. `WarmClient::force_close`)
    /// never return while the child is still exiting or unreaped.
    pub async fn kill_and_wait(mut self) {
        if let Some(child) = self.child.as_mut() {
            #[cfg(windows)]
            if let Some(job) = self.job.take() {
                job.terminate();
                drop(job);
            }
            #[cfg(unix)]
            if let Some(pgid) = child.id() {
                let _ = signal_process_group(pgid, libc::SIGKILL);
            }
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
            self.child = None;
        } else {
            #[cfg(windows)]
            if let Some(job) = self.job.take() {
                job.terminate();
            }
        }
        if let Some(dir) = self.temp_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Gracefully stop the client and terminate/reap the entire child process tree.
    pub async fn shutdown(mut self, client: Client) {
        let _ = tokio::time::timeout(Duration::from_secs(2), client.stop()).await;
        if let Some(child) = self.child.as_mut() {
            #[cfg(windows)]
            stop_child_tree(child, self.job.as_ref()).await;
            #[cfg(not(windows))]
            stop_child_tree(child).await;
            self.child = None;
            #[cfg(windows)]
            {
                self.job = None;
            }
        } else {
            #[cfg(windows)]
            if let Some(job) = self.job.take() {
                job.terminate();
            }
        }
        if let Some(dir) = self.temp_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        let job = self.job.take();
        if let Some(mut child) = self.child.take() {
            #[cfg(windows)]
            kill_child_tree_now(&mut child, job);
            #[cfg(not(windows))]
            kill_child_tree_now(&mut child);
        } else {
            #[cfg(windows)]
            if let Some(job) = job {
                job.terminate();
            }
        }
        if let Some(dir) = self.temp_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[cfg(unix)]
fn signal_process_group(pgid: u32, sig: libc::c_int) -> std::io::Result<()> {
    let Ok(pgid_t) = libc::pid_t::try_from(pgid) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid pgid",
        ));
    };
    if pgid_t <= 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "non-positive pgid",
        ));
    }
    // SAFETY: `pgid_t` is the leader PID of a process group created by this
    // process via `process_group(0)` and has not yet been reaped, so its PGID
    // cannot be reused while we signal `-pgid_t`.
    let rc = unsafe { libc::kill(-pgid_t, sig) };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Returns `true` if any live (non-zombie) process remains in process group
/// `pgid`, without reaping the leader (so `pgid` stays reserved until the final
/// `SIGKILL`).
#[cfg(target_os = "linux")]
fn process_group_has_live_members(pgid: u32) -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return signal_process_group(pgid, 0).is_ok();
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        let Some(rparen) = stat.rfind(')') else {
            continue;
        };
        let mut fields = stat[rparen + 1..].split_ascii_whitespace();
        let Some(state) = fields.next() else {
            continue;
        };
        let _ppid = fields.next();
        let Some(pgrp) = fields.next().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        if pgrp == pgid && !matches!(state, "Z" | "X" | "x") {
            return true;
        }
    }
    false
}

/// Returns `true` if any live (non-zombie) process remains in process group
/// `pgid`, without reaping the leader (so `pgid` stays reserved until the final
/// `SIGKILL`).
#[cfg(target_os = "macos")]
fn process_group_has_live_members(pgid: u32) -> bool {
    const PROC_PGRP_ONLY: u32 = 2;

    if signal_process_group(pgid, 0).is_err() {
        return false;
    }

    // Check whether the leader itself is still running without reaping it.
    // SAFETY: `siginfo_t` is POD and zero-initializing it before `waitid` is
    // standard POSIX usage; `WNOWAIT` guarantees the child is not reaped.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let rc = unsafe {
        libc::waitid(
            libc::P_PID,
            pgid,
            &mut info,
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        )
    };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() != Some(libc::ECHILD) {
            return true;
        }
    } else if info.si_pid == 0 {
        // Leader has not exited yet.
        return true;
    }

    // Leader has exited (now a zombie, still pinning `pgid`). Check whether
    // any other process remains in process group `pgid`.
    let mut buf = vec![0 as libc::pid_t; 64];
    loop {
        let buf_bytes = (buf.len() * std::mem::size_of::<libc::pid_t>()) as libc::c_int;
        // SAFETY: `buf` is a valid writable buffer of `buf_bytes` bytes.
        let bytes = unsafe {
            libc::proc_listpids(PROC_PGRP_ONLY, pgid, buf.as_mut_ptr().cast(), buf_bytes)
        };
        if bytes <= 0 {
            return false;
        }
        let count = (bytes as usize) / std::mem::size_of::<libc::pid_t>();
        if buf[..count]
            .iter()
            .any(|&pid| pid > 0 && pid as u32 != pgid)
        {
            return true;
        }
        if count < buf.len() {
            return false;
        }
        if buf.len() >= 4096 {
            return true;
        }
        buf.resize(buf.len() * 2, 0);
    }
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
fn process_group_has_live_members(pgid: u32) -> bool {
    signal_process_group(pgid, 0).is_ok()
}

/// Gracefully signal the child's process group/tree, escalate to SIGKILL if
/// anything remains alive, and reap the leader child process.
#[cfg(not(windows))]
async fn stop_child_tree(child: &mut Child) {
    #[cfg(unix)]
    if let Some(pgid) = child.id() {
        // The leader has not been reaped yet, so its PID/PGID cannot be reused
        // while we signal the process group.
        let term_res = signal_process_group(pgid, libc::SIGTERM);
        let gone = matches!(
            term_res,
            Err(ref e) if e.raw_os_error() == Some(libc::ESRCH)
        );
        if !gone {
            let deadline = tokio::time::Instant::now() + Duration::from_millis(300);
            while tokio::time::Instant::now() < deadline {
                if !process_group_has_live_members(pgid) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            let _ = signal_process_group(pgid, libc::SIGKILL);
        }
    }

    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
}

/// Gracefully stop the Windows child process tree via its kill-on-close Job
/// Object, then reap the leader child process.
#[cfg(windows)]
async fn stop_child_tree(child: &mut Child, job: Option<&win_job::WinJob>) {
    if let Some(job) = job {
        // Give the root a brief moment to exit cleanly on its own after
        // `client.stop()`, then terminate the entire Job Object so any
        // helper descendants are killed even if the root launcher exited early.
        let _ = tokio::time::timeout(Duration::from_millis(300), child.wait()).await;
        job.terminate();
    }

    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
}

/// Synchronous process-tree kill used from `Drop` and early spawn-failure paths.
#[cfg(not(windows))]
fn kill_child_tree_now(child: &mut Child) {
    #[cfg(unix)]
    if let Some(pgid) = child.id() {
        let _ = signal_process_group(pgid, libc::SIGKILL);
    }

    let _ = child.start_kill();
}

/// Synchronous process-tree kill on Windows used from `Drop` and early failure paths.
#[cfg(windows)]
fn kill_child_tree_now(child: &mut Child, job: Option<win_job::WinJob>) {
    if let Some(job) = job {
        job.terminate();
        drop(job);
    }

    let _ = child.start_kill();
}

#[cfg(windows)]
mod win_job {
    use std::mem::size_of;
    use std::ptr::null;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

    /// RAII wrapper around a kill-on-close Windows Job Object handle.
    pub struct WinJob(HANDLE);

    // SAFETY: Win32 Job Object handles are kernel handles that can be moved
    // across threads and terminated/closed from any thread.
    unsafe impl Send for WinJob {}
    unsafe impl Sync for WinJob {}

    impl WinJob {
        pub fn create_kill_on_close() -> Option<Self> {
            // SAFETY: Creating an anonymous Job Object with default security.
            let handle = unsafe { CreateJobObjectW(null(), null()) };
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: `info` matches `JobObjectExtendedLimitInformation` and its
            // exact byte size is passed.
            let ok = unsafe {
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok == 0 {
                unsafe {
                    CloseHandle(handle);
                }
                return None;
            }
            Some(Self(handle))
        }

        pub fn assign(&self, process_handle: HANDLE) -> bool {
            // SAFETY: `self.0` is an owned Job Object handle and `process_handle`
            // is a live child process handle from `tokio::process::Child`.
            unsafe { AssignProcessToJobObject(self.0, process_handle) != 0 }
        }

        pub fn terminate(&self) {
            // SAFETY: Terminates all processes in this Job Object.
            unsafe {
                let _ = TerminateJobObject(self.0, 1);
            }
        }
    }

    impl Drop for WinJob {
        fn drop(&mut self) {
            self.terminate();
            // SAFETY: `self.0` is exclusively owned by `WinJob` and closed once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    /// Resume the primary thread(s) of a process created with `CREATE_SUSPENDED`.
    pub fn resume_process_threads(pid: u32) -> bool {
        // SAFETY: Taking a thread snapshot of the system is read-only.
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snap.is_null() || snap == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut resumed = false;
        // SAFETY: `entry.dwSize` is initialized before calling `Thread32First`/`Next`.
        if unsafe { Thread32First(snap, &mut entry) } != 0 {
            loop {
                if entry.th32OwnerProcessID == pid {
                    let thread =
                        unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
                    if !thread.is_null() && thread != INVALID_HANDLE_VALUE {
                        if unsafe { ResumeThread(thread) } != u32::MAX {
                            resumed = true;
                        }
                        unsafe {
                            let _ = CloseHandle(thread);
                        }
                    }
                }
                entry.dwSize = size_of::<THREADENTRY32>() as u32;
                if unsafe { Thread32Next(snap, &mut entry) } == 0 {
                    break;
                }
            }
        }
        unsafe {
            let _ = CloseHandle(snap);
        }
        resumed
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

/// Spawn `binary` in stdio server mode (`ClientMode::Empty`, ephemeral scratch
/// working directory) and complete the SDK protocol handshake.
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
    spawn_client_with_options(
        binary,
        background,
        startup_timeout,
        env_path,
        ClientMode::Empty,
        None,
    )
    .await
}

/// Spawn `binary` in stdio server mode with an explicit [`ClientMode`] and
/// optional caller-owned `working_dir`.
///
/// Even when `working_dir` is provided, an isolated ephemeral scratch directory
/// is still created for `config_dir` and removed on shutdown/drop; the caller's
/// `working_dir` itself is never deleted.
pub async fn spawn_client_with_options(
    binary: &Path,
    background: bool,
    startup_timeout: Duration,
    env_path: Option<&str>,
    mode: ClientMode,
    working_dir: Option<&Path>,
) -> Result<(Client, ChildGuard, PathBuf, PathBuf), CopilotError> {
    spawn_client_inner(
        binary,
        background,
        startup_timeout,
        env_path,
        mode,
        working_dir,
        None,
    )
    .await
}

/// Spawn `binary` in stdio server mode (`ClientMode::Empty`) with cooperative
/// startup cancellation. If `cancel_rx` becomes `true` before the protocol
/// handshake finishes, the spawned process tree is immediately terminated and
/// reaped and its scratch directory is removed before this future returns.
pub async fn spawn_client_cancellable(
    binary: &Path,
    background: bool,
    startup_timeout: Duration,
    env_path: Option<&str>,
    cancel_rx: tokio::sync::watch::Receiver<bool>,
) -> Result<(Client, ChildGuard, PathBuf, PathBuf), CopilotError> {
    spawn_client_inner(
        binary,
        background,
        startup_timeout,
        env_path,
        ClientMode::Empty,
        None,
        Some(cancel_rx),
    )
    .await
}

async fn wait_for_cancel(cancel_rx: Option<&mut tokio::sync::watch::Receiver<bool>>) {
    match cancel_rx {
        Some(rx) => loop {
            if *rx.borrow() {
                return;
            }
            if rx.changed().await.is_err() {
                return;
            }
        },
        None => std::future::pending::<()>().await,
    }
}

async fn spawn_client_inner(
    binary: &Path,
    background: bool,
    startup_timeout: Duration,
    env_path: Option<&str>,
    mode: ClientMode,
    working_dir: Option<&Path>,
    mut cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
) -> Result<(Client, ChildGuard, PathBuf, PathBuf), CopilotError> {
    if cancel_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
        return Err(CopilotError::new(
            FailureKind::Failed,
            "warm copilot client closed during startup",
        ));
    }
    let (root, scratch_work_dir, config_dir) = create_scratch_dirs()?;
    let effective_work_dir = match working_dir {
        Some(dir) => dir.to_path_buf(),
        None => scratch_work_dir,
    };
    let args = spawn_args();

    let mut cmd = build_command(binary, &args, background, env_path);
    cmd.current_dir(&effective_work_dir)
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

    // On Windows the process starts suspended (`CREATE_SUSPENDED`), so assign
    // it to a kill-on-close Job Object BEFORE resuming it to ensure no helper
    // process can escape the job tree even if the launcher exits early. If job
    // creation or assignment fails, terminate the still-suspended child and
    // fail startup rather than resuming an untracked process tree.
    #[cfg(windows)]
    let job = {
        let Some(job) = win_job::WinJob::create_kill_on_close().and_then(|job| {
            let handle = child.raw_handle()?;
            if job.assign(handle) {
                Some(job)
            } else {
                log::debug!("copilot: failed to assign child to Windows Job Object");
                None
            }
        }) else {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
            let _ = std::fs::remove_dir_all(&root);
            return Err(CopilotError::new(
                FailureKind::Failed,
                "failed to assign spawned copilot process to Windows Job Object",
            ));
        };
        let resumed = child.id().is_some_and(win_job::resume_process_threads);
        if !resumed {
            kill_child_tree_now(&mut child, Some(job));
            let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
            let _ = std::fs::remove_dir_all(&root);
            return Err(CopilotError::new(
                FailureKind::Failed,
                "failed to resume spawned copilot process",
            ));
        }
        Some(job)
    };

    let stdout = match child.stdout.take() {
        Some(stdout) => stdout,
        None => {
            #[cfg(windows)]
            kill_child_tree_now(&mut child, job);
            #[cfg(not(windows))]
            kill_child_tree_now(&mut child);
            let _ = std::fs::remove_dir_all(&root);
            return Err(CopilotError::new(
                FailureKind::Failed,
                "copilot stdout pipe missing",
            ));
        }
    };
    let stdin = match child.stdin.take() {
        Some(stdin) => stdin,
        None => {
            #[cfg(windows)]
            kill_child_tree_now(&mut child, job);
            #[cfg(not(windows))]
            kill_child_tree_now(&mut child);
            let _ = std::fs::remove_dir_all(&root);
            return Err(CopilotError::new(
                FailureKind::Failed,
                "copilot stdin pipe missing",
            ));
        }
    };
    let stderr = child.stderr.take();

    let stderr_tail = Arc::new(Mutex::new(VecDeque::with_capacity(STDERR_RING_LIMIT)));
    #[cfg(test)]
    let stderr_notify = Arc::new(Notify::new());
    if let Some(stderr) = stderr {
        let tail = Arc::clone(&stderr_tail);
        #[cfg(test)]
        let notify = Arc::clone(&stderr_notify);
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                log::debug!("copilot stderr: {trimmed}");
                if let Ok(mut ring) = tail.lock() {
                    if ring.len() >= STDERR_RING_LIMIT {
                        ring.pop_front();
                    }
                    ring.push_back(trimmed.to_string());
                }
                #[cfg(test)]
                notify.notify_waiters();
            }
        });
    }

    let guard = ChildGuard {
        child: Some(child),
        #[cfg(windows)]
        job,
        temp_dir: Some(root),
        stderr_tail,
        #[cfg(test)]
        stderr_notify,
    };

    let client = match Client::from_streams(mode, stdout, stdin, effective_work_dir.clone()) {
        Ok(client) => client,
        Err(e) => {
            let stderr = guard.stderr_summary();
            guard.kill_and_wait().await;
            return Err(classify_error(&e.to_string(), &stderr));
        }
    };

    let handshake = tokio::time::timeout(startup_timeout, client.verify_protocol_version());
    tokio::select! {
        res = handshake => match res {
            Ok(Ok(())) => Ok((client, guard, effective_work_dir, config_dir)),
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
        },
        _ = wait_for_cancel(cancel_rx.as_mut()) => {
            drop(client);
            guard.kill_and_wait().await;
            Err(CopilotError::new(
                FailureKind::Failed,
                "warm copilot client closed during startup",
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
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
    }

    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn pid_is_alive(pid: u32) -> bool {
        let Ok(pid_t) = libc::pid_t::try_from(pid) else {
            return false;
        };
        // SAFETY: signal 0 only checks process existence.
        unsafe { libc::kill(pid_t, 0) == 0 }
    }

    #[cfg(windows)]
    fn pid_is_alive(pid: u32) -> bool {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, STILL_ACTIVE};
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        // SAFETY: Read-only liveness query for the recorded PID.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut exit_code: u32 = 0;
        let ok = unsafe { GetExitCodeProcess(handle, &mut exit_code) };
        unsafe {
            let _ = CloseHandle(handle);
        }
        ok != 0 && exit_code == STILL_ACTIVE as u32
    }

    #[cfg(any(unix, windows))]
    async fn assert_pid_dead(pid: u32, label: &str) {
        let mut alive = true;
        for _ in 0..20 {
            if !pid_is_alive(pid) {
                alive = false;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!alive, "process {pid} survived {label}");
    }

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
        assert_pid_dead(leader_pid, "timeout shutdown").await;
        assert_pid_dead(grandchild_pid, "timeout shutdown").await;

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

    #[cfg(unix)]
    #[tokio::test]
    async fn dropping_guard_after_handshake_kills_descendant_and_cleans_scratch() {
        use std::os::unix::fs::PermissionsExt;

        let fixture_dir = std::env::temp_dir().join(format!(
            "sokki-copilot-transport-test-drop-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&fixture_dir);
        std::fs::create_dir_all(&fixture_dir).unwrap();

        let marker = fixture_dir.join("marker.txt");
        let script = fixture_dir.join("fake-copilot-handshake.sh");
        let proto = copilot_sdk::SDK_PROTOCOL_VERSION;
        // Minimal POSIX sh stdio JSON-RPC server that answers the SDK's initial
        // `connect` handshake while keeping a background descendant alive.
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\n\
                 sleep 60 &\n\
                 CHILD_PID=$!\n\
                 printf '%s\\n%s\\n%s\\n' \"$$\" \"$CHILD_PID\" \"$PWD\" > \"{}\"\n\
                 LEN=0\n\
                 while IFS= read -r LINE; do\n\
                   CLEAN=$(printf '%s' \"$LINE\" | tr -d '\\r')\n\
                   [ -z \"$CLEAN\" ] && break\n\
                   case \"$CLEAN\" in\n\
                     Content-Length:*|content-length:*)\n\
                       LEN=$(printf '%s' \"$CLEAN\" | sed 's/^[^:]*:[[:space:]]*//')\n\
                       ;;\n\
                   esac\n\
                 done\n\
                 PAYLOAD=$(dd bs=1 count=\"$LEN\" 2>/dev/null)\n\
                 REQ_ID=$(printf '%s' \"$PAYLOAD\" | sed -n 's/.*\"id\"[[:space:]]*:[[:space:]]*\\([^,}}]*\\).*/\\1/p')\n\
                 [ -z \"$REQ_ID\" ] && REQ_ID=1\n\
                 RESP=$(printf '{{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{{\"ok\":true,\"protocolVersion\":{},\"version\":\"1.0.128-mock\"}}}}' \"$REQ_ID\")\n\
                 printf 'Content-Length: %d\\r\\n\\r\\n%s' \"${{#RESP}}\" \"$RESP\"\n\
                 sleep 60\n",
                marker.display(),
                proto
            ),
        )
        .unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();

        let (client, guard, work_dir, _config_dir) =
            spawn_client(&script, false, Duration::from_secs(5), None)
                .await
                .expect("handshake succeeds");

        let info = std::fs::read_to_string(&marker).expect("marker written");
        let lines: Vec<&str> = info.lines().collect();
        assert_eq!(lines.len(), 3, "unexpected marker contents: {info:?}");
        let leader_pid: u32 = lines[0].parse().unwrap();
        let grandchild_pid: u32 = lines[1].parse().unwrap();
        let scratch_root = work_dir.parent().unwrap().to_path_buf();

        assert!(scratch_root.exists(), "scratch dir should exist while live");
        assert!(
            pid_is_alive(grandchild_pid),
            "descendant {grandchild_pid} should still be alive after handshake"
        );

        // Drop the guard directly without calling `shutdown()` to exercise `Drop`.
        drop(guard);
        drop(client);

        assert!(
            !scratch_root.exists(),
            "scratch root {} must be removed on Drop",
            scratch_root.display()
        );
        assert_pid_dead(leader_pid, "ChildGuard::drop").await;
        assert_pid_dead(grandchild_pid, "ChildGuard::drop").await;

        let _ = std::fs::remove_dir_all(&fixture_dir);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cancelling_shutdown_still_kills_descendant_and_cleans_scratch() {
        use std::os::unix::fs::PermissionsExt;

        let fixture_dir = std::env::temp_dir().join(format!(
            "sokki-copilot-transport-test-cancel-shutdown-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&fixture_dir);
        std::fs::create_dir_all(&fixture_dir).unwrap();

        let marker = fixture_dir.join("marker.txt");
        let script = fixture_dir.join("fake-copilot-trap-term.sh");
        let proto = copilot_sdk::SDK_PROTOCOL_VERSION;
        // Ignores SIGTERM so `shutdown()` suspends during the 300 ms grace
        // window, giving us a deterministic point to cancel the future.
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\n\
                 trap '' TERM\n\
                 (trap '' TERM; sleep 60) &\n\
                 CHILD_PID=$!\n\
                 printf '%s\\n%s\\n%s\\n' \"$$\" \"$CHILD_PID\" \"$PWD\" > \"{}\"\n\
                 LEN=0\n\
                 while IFS= read -r LINE; do\n\
                   CLEAN=$(printf '%s' \"$LINE\" | tr -d '\\r')\n\
                   [ -z \"$CLEAN\" ] && break\n\
                   case \"$CLEAN\" in\n\
                     Content-Length:*|content-length:*)\n\
                       LEN=$(printf '%s' \"$CLEAN\" | sed 's/^[^:]*:[[:space:]]*//')\n\
                       ;;\n\
                   esac\n\
                 done\n\
                 PAYLOAD=$(dd bs=1 count=\"$LEN\" 2>/dev/null)\n\
                 REQ_ID=$(printf '%s' \"$PAYLOAD\" | sed -n 's/.*\"id\"[[:space:]]*:[[:space:]]*\\([^,}}]*\\).*/\\1/p')\n\
                 [ -z \"$REQ_ID\" ] && REQ_ID=1\n\
                 RESP=$(printf '{{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{{\"ok\":true,\"protocolVersion\":{},\"version\":\"1.0.128-mock\"}}}}' \"$REQ_ID\")\n\
                 printf 'Content-Length: %d\\r\\n\\r\\n%s' \"${{#RESP}}\" \"$RESP\"\n\
                 sleep 60\n",
                marker.display(),
                proto
            ),
        )
        .unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();

        let (client, guard, work_dir, _config_dir) =
            spawn_client(&script, false, Duration::from_secs(5), None)
                .await
                .expect("handshake succeeds");

        let info = std::fs::read_to_string(&marker).expect("marker written");
        let lines: Vec<&str> = info.lines().collect();
        assert_eq!(lines.len(), 3, "unexpected marker contents: {info:?}");
        let leader_pid: u32 = lines[0].parse().unwrap();
        let grandchild_pid: u32 = lines[1].parse().unwrap();
        let scratch_root = work_dir.parent().unwrap().to_path_buf();

        // Cancel `shutdown()` mid-flight (during `stop_child_tree`'s 300 ms
        // SIGTERM grace window); `ChildGuard::drop` must still SIGKILL the
        // entire process group and remove the scratch directory.
        let timed_out = tokio::time::timeout(Duration::from_millis(80), guard.shutdown(client))
            .await
            .is_err();
        assert!(
            timed_out,
            "shutdown should still be in grace window when cancelled"
        );

        assert!(
            !scratch_root.exists(),
            "scratch root {} must be removed when shutdown() is cancelled",
            scratch_root.display()
        );
        assert_pid_dead(leader_pid, "cancelled shutdown").await;
        assert_pid_dead(grandchild_pid, "cancelled shutdown").await;

        let _ = std::fs::remove_dir_all(&fixture_dir);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn shutdown_skips_grace_wait_when_leader_exited_without_descendants() {
        use std::os::unix::fs::PermissionsExt;

        let fixture_dir = std::env::temp_dir().join(format!(
            "sokki-copilot-transport-test-fast-exit-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&fixture_dir);
        std::fs::create_dir_all(&fixture_dir).unwrap();

        let script = fixture_dir.join("fake-copilot-fast-exit.sh");
        let proto = copilot_sdk::SDK_PROTOCOL_VERSION;
        // Completes the handshake and exits immediately with no descendants.
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\n\
                 LEN=0\n\
                 while IFS= read -r LINE; do\n\
                   CLEAN=$(printf '%s' \"$LINE\" | tr -d '\\r')\n\
                   [ -z \"$CLEAN\" ] && break\n\
                   case \"$CLEAN\" in\n\
                     Content-Length:*|content-length:*)\n\
                       LEN=$(printf '%s' \"$CLEAN\" | sed 's/^[^:]*:[[:space:]]*//')\n\
                       ;;\n\
                   esac\n\
                 done\n\
                 PAYLOAD=$(dd bs=1 count=\"$LEN\" 2>/dev/null)\n\
                 REQ_ID=$(printf '%s' \"$PAYLOAD\" | sed -n 's/.*\"id\"[[:space:]]*:[[:space:]]*\\([^,}}]*\\).*/\\1/p')\n\
                 [ -z \"$REQ_ID\" ] && REQ_ID=1\n\
                 RESP=$(printf '{{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{{\"ok\":true,\"protocolVersion\":{},\"version\":\"1.0.128-mock\"}}}}' \"$REQ_ID\")\n\
                 printf 'Content-Length: %d\\r\\n\\r\\n%s' \"${{#RESP}}\" \"$RESP\"\n\
                 exit 0\n",
                proto
            ),
        )
        .unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();

        let (client, guard, work_dir, _config_dir) =
            spawn_client(&script, false, Duration::from_secs(5), None)
                .await
                .expect("handshake succeeds");
        let scratch_root = work_dir.parent().unwrap().to_path_buf();

        // Give the leader a brief tick to finish exiting into a zombie state.
        tokio::time::sleep(Duration::from_millis(50)).await;

        let started = std::time::Instant::now();
        guard.shutdown(client).await;
        let elapsed = started.elapsed();

        assert!(
            elapsed < Duration::from_millis(250),
            "shutdown waited {elapsed:?} for an already-exited zombie leader"
        );
        assert!(
            !scratch_root.exists(),
            "scratch root {} must be removed on shutdown",
            scratch_root.display()
        );

        let _ = std::fs::remove_dir_all(&fixture_dir);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn spawn_client_timeout_stops_process_tree_and_cleans_scratch_windows() {
        let fixture_dir = std::env::temp_dir().join(format!(
            "sokki-copilot-transport-test-win-hang-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&fixture_dir);
        std::fs::create_dir_all(&fixture_dir).unwrap();

        let marker = fixture_dir.join("marker.txt");
        let script = fixture_dir.join("fake-copilot.cmd");
        // Avoid expanding `%PATH%` in CMD (parentheses such as `Program Files (x86)`
        // break parenthesized blocks) and record both the PowerShell child PID and
        // its detached `ping.exe` grandchild PID so we verify full Job Object
        // process-tree termination.
        std::fs::write(
            &script,
            format!(
                "@echo off\r\n\
                 setlocal EnableDelayedExpansion\r\n\
                 set \"SOKKI_TEST_MARKER={}\"\r\n\
                 powershell -NoProfile -ExecutionPolicy Bypass -Command \"$child = Start-Process -FilePath 'ping.exe' -ArgumentList '-n','60','127.0.0.1' -WindowStyle Hidden -PassThru; [System.IO.File]::WriteAllLines($env:SOKKI_TEST_MARKER, @([string]$PID, [string]$child.Id, (Get-Location).Path, $env:PATH)); Start-Sleep -Seconds 60\"\r\n",
                marker.display()
            ),
        )
        .unwrap();

        let base_path = std::env::var("PATH").unwrap_or_default();
        let custom_path = format!(r"C:\sokki-custom-bin;{base_path}");
        let err =
            match spawn_client(&script, false, Duration::from_secs(4), Some(&custom_path)).await {
                Ok(_) => panic!("expected Timeout error"),
                Err(err) => err,
            };
        assert_eq!(err.failure, FailureKind::Timeout, "unexpected error: {err}");

        let info = std::fs::read_to_string(&marker).expect("fake cmd wrote marker");
        let lines: Vec<&str> = info.lines().collect();
        assert_eq!(lines.len(), 4, "unexpected marker contents: {info:?}");
        let child_pid: u32 = lines[0].trim().parse().unwrap();
        let grandchild_pid: u32 = lines[1].trim().parse().unwrap();
        let work_dir = PathBuf::from(lines[2].trim());
        assert!(
            lines[3].contains(r"C:\sokki-custom-bin"),
            "extended PATH must reach Windows child: {}",
            lines[3]
        );

        let scratch_root = work_dir.parent().unwrap();
        assert!(
            !scratch_root.exists(),
            "scratch root {} was not removed",
            scratch_root.display()
        );
        assert_pid_dead(child_pid, "Windows timeout shutdown").await;
        assert_pid_dead(grandchild_pid, "Windows timeout shutdown").await;

        let _ = std::fs::remove_dir_all(&fixture_dir);
    }
}

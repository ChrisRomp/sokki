//! Warm persistent Copilot stdio client for low-latency dictation cleanup and
//! writing mode.
//!
//! Spawning `copilot --server --stdio` and completing the protocol handshake
//! takes ~0.5–1.0 s cold, whereas creating a fresh `ClientMode::Empty` session
//! on an already-running server takes ~30 ms. [`WarmClient`] keeps one
//! isolated server process alive across requests until `idle_ttl` elapses or
//! the handle is dropped/closed:
//!
//! - Every [`WarmClient::ask`] call opens a fresh `ClientMode::Empty` session
//!   (zero tools, no config discovery, no MCP servers) and disconnects it when
//!   the turn completes, so no dictation step ever sees another step's text.
//! - Multiple concurrent [`WarmClient::ask`] calls (such as parallel final-step
//!   dictation chunks) share the single warm server process concurrently.
//! - [`WarmClient::prime`] starts the server in the background without blocking
//!   the caller; an overlapping `ask` coalesces onto the in-flight startup.
//! - If a previously-warm server died while idle, `ask` evicts the dead
//!   process and retries session creation once on a fresh server.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex, Weak};
use std::time::{Duration, Instant};

use copilot_sdk::session_events::AssistantMessageData;
use copilot_sdk::{Client, CreateSessionOptions, MessageOptions, SystemMessageConfig};
use serde::Deserialize;
use tokio::sync::{watch, Mutex as AsyncMutex, Notify};

use crate::error::{self, CopilotError, FailureKind};
use crate::transport::{self, ChildGuard};
use crate::{Answer, STARTUP_TIMEOUT};

/// Default idle lifetime before a warm server shuts down automatically
/// (matches `src-tauri/src/dictation_cleanup.rs`'s 2-minute `IDLE`).
pub const DEFAULT_IDLE_TTL: Duration = Duration::from_secs(120);

const MIN_REAPER_POLL: Duration = Duration::from_millis(50);
const MAX_REAPER_POLL: Duration = Duration::from_secs(15);

/// A warm persistent `copilot --server --stdio` process shared across
/// independent single-turn sessions.
pub struct WarmClient {
    inner: Arc<WarmInner>,
}

struct WarmInner {
    binary: PathBuf,
    model: String,
    env_path: Option<String>,
    idle_ttl: Duration,
    closed: AtomicBool,
    cancel_tx: watch::Sender<bool>,
    state: AsyncMutex<Option<Arc<LiveClient>>>,
    retired: StdMutex<Vec<Weak<LiveClient>>>,
    reaper_running: AtomicBool,
}

impl WarmInner {
    fn track_retired(&self, live: &Arc<LiveClient>) {
        if let Ok(mut list) = self.retired.lock() {
            list.retain(|w| w.strong_count() > 0);
            if !list.iter().any(|w| {
                w.upgrade()
                    .is_some_and(|existing| Arc::ptr_eq(&existing, live))
            }) {
                list.push(Arc::downgrade(live));
            }
        }
    }

    fn take_and_retire_locked(
        &self,
        slot: &mut Option<Arc<LiveClient>>,
    ) -> Option<Arc<LiveClient>> {
        let live = slot.take()?;
        self.track_retired(&live);
        Some(live)
    }

    fn snapshot_retired(&self) -> Vec<Arc<LiveClient>> {
        let mut out = Vec::new();
        if let Ok(mut list) = self.retired.lock() {
            list.retain(|w| w.strong_count() > 0);
            for w in list.iter() {
                if let Some(live) = w.upgrade() {
                    if !out.iter().any(|existing| Arc::ptr_eq(existing, &live)) {
                        out.push(live);
                    }
                }
            }
        }
        out
    }

    fn has_live_retired(&self) -> bool {
        if let Ok(mut list) = self.retired.lock() {
            list.retain(|w| w.strong_count() > 0);
            !list.is_empty()
        } else {
            true
        }
    }
}

struct LiveClient {
    client: Client,
    guard: AsyncMutex<Option<ChildGuard>>,
    work_dir: PathBuf,
    config_dir: PathBuf,
    active: AtomicUsize,
    retiring: AtomicBool,
    shutting_down: AtomicBool,
    shutdown_finished: AtomicBool,
    shutdown_done: Notify,
    last_used: StdMutex<Instant>,
}

impl LiveClient {
    fn touch(&self) {
        if let Ok(mut ts) = self.last_used.lock() {
            *ts = Instant::now();
        }
    }

    fn idle_elapsed(&self) -> Duration {
        self.last_used
            .lock()
            .map(|ts| ts.elapsed())
            .unwrap_or_default()
    }

    async fn has_exited(&self) -> bool {
        let mut guard = self.guard.lock().await;
        guard.as_mut().map(ChildGuard::has_exited).unwrap_or(true)
    }

    async fn shutdown(&self) {
        if self.shutting_down.swap(true, Ordering::SeqCst) {
            self.wait_shutdown().await;
            return;
        }
        let guard = self.guard.lock().await.take();
        if let Some(guard) = guard {
            guard.shutdown(self.client.clone()).await;
        }
        self.shutdown_finished.store(true, Ordering::SeqCst);
        self.shutdown_done.notify_waiters();
    }

    async fn wait_shutdown(&self) {
        if self.shutdown_finished.load(Ordering::SeqCst) {
            return;
        }
        let notified = self.shutdown_done.notified();
        if self.shutdown_finished.load(Ordering::SeqCst) {
            return;
        }
        notified.await;
    }

    async fn force_shutdown(&self) {
        self.retiring.store(true, Ordering::SeqCst);
        self.shutdown().await;
    }
}

struct ActiveGuard {
    live: Arc<LiveClient>,
}

impl ActiveGuard {
    fn acquire_locked(live: &Arc<LiveClient>) -> Self {
        live.active.fetch_add(1, Ordering::SeqCst);
        live.touch();
        Self {
            live: Arc::clone(live),
        }
    }
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.live.touch();
        let prev = self.live.active.fetch_sub(1, Ordering::SeqCst);
        if prev == 1 && self.live.retiring.load(Ordering::SeqCst) {
            let live = Arc::clone(&self.live);
            if let Ok(rt) = crate::runtime() {
                rt.spawn(async move {
                    live.shutdown().await;
                });
            }
        }
    }
}

impl WarmClient {
    /// Create a warm client handle for `binary` and `model`. Does not spawn
    /// the subprocess until [`prime`](Self::prime) or [`ask`](Self::ask) is
    /// called.
    pub fn new(
        binary: impl Into<PathBuf>,
        model: impl Into<String>,
        env_path: Option<String>,
        idle_ttl: Duration,
    ) -> Self {
        let (cancel_tx, _) = watch::channel(false);
        Self {
            inner: Arc::new(WarmInner {
                binary: binary.into(),
                model: model.into(),
                env_path,
                idle_ttl: if idle_ttl.is_zero() {
                    DEFAULT_IDLE_TTL
                } else {
                    idle_ttl
                },
                closed: AtomicBool::new(false),
                cancel_tx,
                state: AsyncMutex::new(None),
                retired: StdMutex::new(Vec::new()),
                reaper_running: AtomicBool::new(false),
            }),
        }
    }

    #[cfg(test)]
    fn wait_for_stderr_contains(&self, needle: &str, timeout: Duration) -> bool {
        let Ok(rt) = crate::runtime() else {
            return false;
        };
        rt.block_on(async {
            let live = self.inner.state.lock().await.clone();
            let Some(live) = live else {
                return false;
            };
            let guard = live.guard.lock().await;
            match guard.as_ref() {
                Some(guard) => guard.wait_for_stderr_contains(needle, timeout).await,
                None => false,
            }
        })
    }

    /// Create a warm client handle that starts permanently closed and never
    /// spawns a subprocess. Used by callers whose shutdown gate has already
    /// closed (e.g. during synchronous app-exit teardown).
    pub fn new_closed(binary: impl Into<PathBuf>, model: impl Into<String>) -> Self {
        let (cancel_tx, _) = watch::channel(true);
        Self {
            inner: Arc::new(WarmInner {
                binary: binary.into(),
                model: model.into(),
                env_path: None,
                idle_ttl: DEFAULT_IDLE_TTL,
                closed: AtomicBool::new(true),
                cancel_tx,
                state: AsyncMutex::new(None),
                retired: StdMutex::new(Vec::new()),
                reaper_running: AtomicBool::new(false),
            }),
        }
    }

    /// Start the `copilot --server --stdio` subprocess in the background if it
    /// is not already running. Non-blocking and idempotent.
    pub fn prime(&self) {
        if self.inner.closed.load(Ordering::Acquire) {
            return;
        }
        let Ok(rt) = crate::runtime() else {
            return;
        };
        let inner = Arc::clone(&self.inner);
        rt.spawn(async move {
            let mut slot = inner.state.lock().await;
            if inner.closed.load(Ordering::Acquire) {
                return;
            }
            if let Some(live) = slot.as_ref() {
                live.touch();
                return;
            }
            match spawn_live(&inner, STARTUP_TIMEOUT).await {
                Ok(live) => {
                    if inner.closed.load(Ordering::Acquire) {
                        inner.track_retired(&live);
                        drop(slot);
                        live.shutdown().await;
                        return;
                    }
                    *slot = Some(live);
                    drop(slot);
                    ensure_reaper(inner);
                }
                Err(e) => {
                    log::debug!("copilot warm prime failed: {e}");
                }
            }
        });
    }

    /// Run a single isolated turn on the warm server (spawning on demand if
    /// cold) and return the assistant's trimmed response.
    ///
    /// Never retains conversation history across calls: every call creates a
    /// fresh `ClientMode::Empty` session and disconnects it before returning.
    pub fn ask(
        &self,
        system: &str,
        prompt: &str,
        timeout: Duration,
    ) -> Result<Answer, CopilotError> {
        let rt = crate::runtime()?;
        let inner = Arc::clone(&self.inner);
        rt.block_on(ask_async(inner, system, prompt, timeout))
    }

    /// Shut down any warm server subprocess and prevent future spawns.
    /// Blocks until the idle subprocess has exited and its scratch directory
    /// has been removed. If a request is still in flight, the subprocess is
    /// retired and shut down automatically once the last active request ends.
    pub fn close(&self) {
        self.inner.closed.store(true, Ordering::Release);
        let _ = self.inner.cancel_tx.send(true);
        let Ok(rt) = crate::runtime() else {
            return;
        };
        let inner = Arc::clone(&self.inner);
        rt.block_on(async move {
            let live = {
                let mut slot = inner.state.lock().await;
                inner.take_and_retire_locked(&mut slot)
            };
            if let Some(live) = live {
                retire_live(live).await;
            }
        });
    }

    /// Exit-specific synchronous teardown: permanently closes this handle,
    /// cancels any in-flight startup handshake, waits up to `drain` for active
    /// turns to complete, and then synchronously shuts down every live or
    /// previously retired subprocess tree and removes its scratch directory
    /// before returning.
    pub fn force_close(&self, drain: Duration) {
        self.inner.closed.store(true, Ordering::Release);
        let _ = self.inner.cancel_tx.send(true);
        let Ok(rt) = crate::runtime() else {
            return;
        };
        let inner = Arc::clone(&self.inner);
        rt.block_on(async move {
            let deadline = Instant::now() + drain;
            let mut clients = Vec::new();
            // Acquiring `state` waits for any in-flight `spawn_live` (which
            // reacts to `cancel_tx` immediately, drops its ChildGuard, and
            // cleans up its process tree + scratch dir) or any concurrent
            // retirement publishing into `retired`. Never return before
            // startup acknowledges cancellation and finishes cleanup.
            let mut slot = inner.state.lock().await;
            if let Some(live) = inner.take_and_retire_locked(&mut slot) {
                clients.push(live);
            }
            drop(slot);
            for live in inner.snapshot_retired() {
                if !clients.iter().any(|existing| Arc::ptr_eq(existing, &live)) {
                    clients.push(live);
                }
            }
            for live in &clients {
                live.retiring.store(true, Ordering::SeqCst);
            }
            while clients.iter().any(|c| c.active.load(Ordering::SeqCst) > 0)
                && Instant::now() < deadline
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            for live in clients {
                live.force_shutdown().await;
            }
        });
    }

    /// Returns `true` if this handle is still open or still has any active,
    /// starting, or shutting-down subprocess.
    pub fn has_live_process(&self) -> bool {
        if !self.inner.closed.load(Ordering::Acquire) {
            return true;
        }
        match self.inner.state.try_lock() {
            Ok(slot) => {
                if slot.is_some() {
                    return true;
                }
            }
            Err(_) => return true,
        }
        self.inner.has_live_retired()
    }

    /// Path to the configured `copilot` binary.
    pub fn binary(&self) -> &Path {
        &self.inner.binary
    }

    /// Configured model name (empty or `"auto"` = Copilot Auto).
    pub fn model(&self) -> &str {
        &self.inner.model
    }
}

impl Drop for WarmClient {
    fn drop(&mut self) {
        self.inner.closed.store(true, Ordering::Release);
        let _ = self.inner.cancel_tx.send(true);
        let inner = Arc::clone(&self.inner);
        if let Ok(rt) = crate::runtime() {
            rt.spawn(async move {
                let live = {
                    let mut slot = inner.state.lock().await;
                    inner.take_and_retire_locked(&mut slot)
                };
                if let Some(live) = live {
                    retire_live(live).await;
                }
            });
        }
    }
}

async fn retire_live(live: Arc<LiveClient>) {
    live.retiring.store(true, Ordering::SeqCst);
    if live.active.load(Ordering::SeqCst) == 0 {
        live.shutdown().await;
    }
}

/// Returns `true` when an SDK error string indicates the underlying stdio
/// transport or child process died (as opposed to an application/model error
/// from a healthy server).
fn is_transport_broken_error(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    [
        "broken pipe",
        "connection closed",
        "connection reset",
        "transport closed",
        "transport error",
        "unexpected eof",
        "eof",
        "channel closed",
        "client is not running",
        "client not running",
        "client stopped",
        "client closed",
        "stdin closed",
        "stdout closed",
        "process exited",
        "closed unexpectedly",
        "write failed",
        "read failed",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

async fn spawn_live(
    inner: &WarmInner,
    startup_timeout: Duration,
) -> Result<Arc<LiveClient>, CopilotError> {
    let cancel_rx = inner.cancel_tx.subscribe();
    if *cancel_rx.borrow() || inner.closed.load(Ordering::Acquire) {
        return Err(CopilotError::new(
            FailureKind::Failed,
            "warm copilot client is closed",
        ));
    }
    let (client, guard, work_dir, config_dir) = transport::spawn_client_cancellable(
        &inner.binary,
        false,
        startup_timeout,
        inner.env_path.as_deref(),
        cancel_rx,
    )
    .await?;
    Ok(Arc::new(LiveClient {
        client,
        guard: AsyncMutex::new(Some(guard)),
        work_dir,
        config_dir,
        active: AtomicUsize::new(0),
        retiring: AtomicBool::new(false),
        shutting_down: AtomicBool::new(false),
        shutdown_finished: AtomicBool::new(false),
        shutdown_done: Notify::new(),
        last_used: StdMutex::new(Instant::now()),
    }))
}

fn ensure_reaper(inner: Arc<WarmInner>) {
    if inner
        .reaper_running
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let Ok(rt) = crate::runtime() else {
        inner.reaper_running.store(false, Ordering::Release);
        return;
    };
    rt.spawn(async move {
        let poll = (inner.idle_ttl / 2).clamp(MIN_REAPER_POLL, MAX_REAPER_POLL);
        loop {
            tokio::time::sleep(poll).await;
            let mut slot = inner.state.lock().await;
            if inner.closed.load(Ordering::Acquire) {
                let live = inner.take_and_retire_locked(&mut slot);
                inner.reaper_running.store(false, Ordering::Release);
                drop(slot);
                if let Some(live) = live {
                    retire_live(live).await;
                }
                return;
            }
            let Some(live) = slot.as_ref() else {
                inner.reaper_running.store(false, Ordering::Release);
                return;
            };
            if live.active.load(Ordering::Acquire) == 0 && live.idle_elapsed() >= inner.idle_ttl {
                let stale = inner.take_and_retire_locked(&mut slot);
                inner.reaper_running.store(false, Ordering::Release);
                drop(slot);
                if let Some(stale) = stale {
                    log::debug!("copilot warm server idle timeout; shutting down");
                    retire_live(stale).await;
                }
                return;
            }
        }
    });
}

async fn acquire_live(
    inner: &Arc<WarmInner>,
    deadline: Instant,
) -> Result<(ActiveGuard, bool), CopilotError> {
    let remaining = remaining_or_timeout(deadline, "timed out waiting for warm copilot server")?;
    let mut slot = tokio::time::timeout(remaining, inner.state.lock())
        .await
        .map_err(|_| {
            CopilotError::new(
                FailureKind::Timeout,
                "timed out waiting for warm copilot server",
            )
        })?;

    if inner.closed.load(Ordering::Acquire) {
        return Err(CopilotError::new(
            FailureKind::Failed,
            "warm copilot client is closed",
        ));
    }

    if let Some(live) = slot.as_ref() {
        return Ok((ActiveGuard::acquire_locked(live), true));
    }

    let startup_budget =
        remaining_or_timeout(deadline, "copilot server startup timed out")?.min(STARTUP_TIMEOUT);
    let live = spawn_live(inner, startup_budget).await?;
    if inner.closed.load(Ordering::Acquire) {
        inner.track_retired(&live);
        drop(slot);
        live.shutdown().await;
        return Err(CopilotError::new(
            FailureKind::Failed,
            "warm copilot client is closed",
        ));
    }
    let guard = ActiveGuard::acquire_locked(&live);
    *slot = Some(live);
    drop(slot);
    ensure_reaper(Arc::clone(inner));
    Ok((guard, false))
}

async fn evict_if_same(inner: &Arc<WarmInner>, dead: &Arc<LiveClient>) {
    let removed = {
        let mut slot = inner.state.lock().await;
        if slot.as_ref().is_some_and(|cur| Arc::ptr_eq(cur, dead)) {
            inner.take_and_retire_locked(&mut slot)
        } else {
            None
        }
    };
    if let Some(removed) = removed {
        retire_live(removed).await;
    }
}

/// Classify an RPC error from the warm server strictly from the turn-correlated
/// JSON-RPC error text.
///
/// A long-lived warm server multiplexes sequential and concurrent sessions over
/// a single child process whose `stderr` pipe is unstructured and ingested
/// asynchronously. Attributing shared process `stderr` to an individual turn
/// risks cross-turn misclassification (both from delayed ingestion of a prior
/// turn's warning and from overlapping concurrent turns) and can suppress
/// dead-server recovery. Startup failures still inspect `stderr` in
/// `transport::spawn_client_cancellable`, where the child has a single owner.
fn classify_turn_rpc_error(raw: &str) -> CopilotError {
    error::classify_error(raw, "")
}

async fn ask_async(
    inner: Arc<WarmInner>,
    system: &str,
    prompt: &str,
    timeout: Duration,
) -> Result<Answer, CopilotError> {
    let started = Instant::now();
    let deadline = started + timeout;

    let mut retried_after_dead = false;
    loop {
        let (active, was_warm) = acquire_live(&inner, deadline).await?;
        let live = Arc::clone(&active.live);

        let mut opts = CreateSessionOptions::default();
        opts.working_directory = Some(live.work_dir.clone());
        opts.config_directory = Some(live.config_dir.clone());
        opts.enable_config_discovery = Some(false);
        opts.mcp.servers = Some(Default::default());
        opts.tools = opts.tools.with_available_tools(Vec::<String>::new());

        let requested_model = inner.model.trim();
        if !requested_model.is_empty() && !requested_model.eq_ignore_ascii_case("auto") {
            opts.model = Some(requested_model.to_string());
        }
        if !system.is_empty() {
            opts.system_message = Some(
                SystemMessageConfig::new()
                    .with_mode("replace")
                    .with_content(system),
            );
        }

        let session_budget =
            remaining_or_timeout(deadline, "session creation timed out")?.min(STARTUP_TIMEOUT);
        let session =
            match tokio::time::timeout(session_budget, live.client.create_session(opts)).await {
                Ok(Ok(s)) => s,
                Ok(Err(e)) => {
                    let raw = e.to_string();
                    let exited = live.has_exited().await;
                    let err = classify_turn_rpc_error(&raw);
                    let dead_transport = exited || is_transport_broken_error(&raw);
                    drop(active);
                    if dead_transport {
                        evict_if_same(&inner, &live).await;
                        if err.failure == FailureKind::Failed && was_warm && !retried_after_dead {
                            retried_after_dead = true;
                            continue;
                        }
                    }
                    return Err(err);
                }
                Err(_) => {
                    drop(active);
                    evict_if_same(&inner, &live).await;
                    return Err(CopilotError::new(
                        FailureKind::Timeout,
                        "session creation timed out",
                    ));
                }
            };

        let send_budget = remaining_or_timeout(deadline, "Copilot request timed out")?;
        let mut msg = MessageOptions::new(prompt);
        msg.wait_timeout = Some(send_budget);

        let send_res = tokio::time::timeout(
            send_budget + Duration::from_secs(1),
            session.send_and_wait(msg),
        )
        .await;
        let _ = tokio::time::timeout(Duration::from_secs(2), session.disconnect()).await;

        let event = match send_res {
            Ok(Ok(Some(ev))) => ev,
            Ok(Ok(None)) => {
                return Err(CopilotError::new(
                    FailureKind::Failed,
                    "Copilot session ended without an assistant response",
                ));
            }
            Ok(Err(e)) => {
                let raw = e.to_string();
                let exited = live.has_exited().await;
                let err = classify_turn_rpc_error(&raw);
                let dead_transport = exited || is_transport_broken_error(&raw);
                drop(active);
                if dead_transport {
                    evict_if_same(&inner, &live).await;
                }
                return Err(err);
            }
            Err(_) => {
                drop(active);
                return Err(CopilotError::new(
                    FailureKind::Timeout,
                    "Copilot request timed out",
                ));
            }
        };

        let data = AssistantMessageData::deserialize(&event.data).map_err(|e| {
            CopilotError::new(
                FailureKind::Failed,
                format!("failed to decode assistant message: {e}"),
            )
        })?;

        let text = data.content.trim().to_string();
        if text.is_empty() {
            return Err(CopilotError::new(
                FailureKind::Failed,
                "Copilot returned an empty response",
            ));
        }

        let model = data
            .model
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| {
                if requested_model.is_empty() {
                    "auto".to_string()
                } else {
                    requested_model.to_string()
                }
            });

        return Ok(Answer {
            text,
            model,
            elapsed: started.elapsed(),
        });
    }
}

fn remaining_or_timeout(deadline: Instant, msg: &str) -> Result<Duration, CopilotError> {
    let now = Instant::now();
    if now >= deadline {
        Err(CopilotError::new(FailureKind::Timeout, msg))
    } else {
        Ok(deadline.duration_since(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn write_mock_warm_server(
        dir: &Path,
        spawn_log: &Path,
        fail_after_creates: Option<usize>,
    ) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;

        let script = dir.join("mock-warm-copilot");
        let fail_py = match fail_after_creates {
            Some(n) => format!("{n}"),
            None => "None".to_string(),
        };
        let body = format!(
            r#"#!/usr/bin/env python3
import json, os, sys

with open({spawn_log:?}, "a", encoding="utf-8") as f:
    f.write(f"{{os.getpid()}}\n")

def send(obj):
    data = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {{len(data)}}\r\n\r\n".encode("ascii") + data)
    sys.stdout.buffer.flush()

def read_msg():
    headers = {{}}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        if b":" in line:
            k, v = line.decode("ascii").split(":", 1)
            headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length", "0"))
    if n <= 0:
        return None
    return json.loads(sys.stdin.buffer.read(n).decode("utf-8"))

creates = 0
fail_after = {fail_py}
sessions = {{}}

while True:
    msg = read_msg()
    if msg is None:
        break
    mid = msg.get("id")
    method = msg.get("method")
    params = msg.get("params") or {{}}
    if method == "ping":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"message": "pong", "timestamp": 1, "protocolVersion": {proto}}}}})
    elif method == "connect":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "protocolVersion": {proto}, "version": "1.0.128-mock"}}}})
    elif method == "session.create":
        creates += 1
        if fail_after is not None and creates > fail_after:
            sys.exit(1)
        sid = params.get("sessionId") or f"sess-{{os.getpid()}}-{{creates}}"
        sessions[sid] = params.get("model") or "auto"
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"sessionId": sid}}}})
    elif method == "session.sendAndWait":
        sid = params.get("sessionId")
        prompt = params.get("prompt", "")
        model = sessions.get(sid, "auto")
        send({{
            "jsonrpc": "2.0",
            "id": mid,
            "result": {{
                "aborted": False,
                "messageId": f"m-{{creates}}",
                "response": {{
                    "id": f"e1-{{creates}}",
                    "timestamp": "2026-12-16T00:00:00Z",
                    "type": "assistant.message",
                    "data": {{
                        "messageId": f"m-{{creates}}",
                        "content": f"cleaned:{{os.getpid()}}:{{prompt}}",
                        "model": model,
                    }},
                }},
            }},
        }})
    elif method in ("session.disconnect", "session.detach", "session.destroy"):
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"success": True}}}})
    elif mid is not None:
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "success": True}}}})
"#,
            spawn_log = spawn_log.to_string_lossy().as_ref(),
            fail_py = fail_py,
            proto = copilot_sdk::SDK_PROTOCOL_VERSION,
        );
        std::fs::write(&script, body).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    #[cfg(unix)]
    #[test]
    fn reuses_single_warm_process_across_serial_and_concurrent_asks() {
        let dir =
            std::env::temp_dir().join(format!("sokki-copilot-warm-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let spawn_log = dir.join("spawns.log");
        let bin = write_mock_warm_server(&dir, &spawn_log, None);

        let warm = Arc::new(WarmClient::new(
            &bin,
            "gpt-4.1",
            None,
            Duration::from_secs(30),
        ));
        warm.prime();

        let a1 = warm
            .ask("system", "first chunk", Duration::from_secs(10))
            .expect("first ask");
        assert!(a1.text.ends_with(":first chunk"), "got: {}", a1.text);
        assert_eq!(a1.model, "gpt-4.1");

        // Concurrent asks share the same warm process without spawning another.
        let handles: Vec<_> = (0..4)
            .map(|i| {
                let w = Arc::clone(&warm);
                std::thread::spawn(move || {
                    w.ask("system", &format!("part-{i}"), Duration::from_secs(10))
                        .expect("concurrent ask")
                })
            })
            .collect();
        for (i, h) in handles.into_iter().enumerate() {
            let ans = h.join().unwrap();
            assert!(
                ans.text.ends_with(&format!(":part-{i}")),
                "unexpected reply: {}",
                ans.text
            );
        }

        warm.close();
        let spawns: Vec<String> = std::fs::read_to_string(&spawn_log)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(
            spawns.len(),
            1,
            "expected exactly 1 copilot process for prime + 5 asks, got {spawns:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn idle_reaper_shuts_down_server_and_respawns_on_next_ask() {
        let dir =
            std::env::temp_dir().join(format!("sokki-copilot-warm-idle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let spawn_log = dir.join("spawns.log");
        let bin = write_mock_warm_server(&dir, &spawn_log, None);

        let warm = WarmClient::new(&bin, "", None, Duration::from_millis(150));
        let a1 = warm
            .ask("sys", "before-idle", Duration::from_secs(10))
            .expect("before idle");
        assert!(a1.text.ends_with(":before-idle"));

        // Wait past idle_ttl + reaper poll interval.
        std::thread::sleep(Duration::from_millis(350));

        let a2 = warm
            .ask("sys", "after-idle", Duration::from_secs(10))
            .expect("after idle");
        assert!(a2.text.ends_with(":after-idle"));
        warm.close();

        let spawns: Vec<String> = std::fs::read_to_string(&spawn_log)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(
            spawns.len(),
            2,
            "expected idle reaper to shut down and next ask to respawn; spawns={spawns:?}"
        );
        assert_ne!(spawns[0], spawns[1]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn recovers_once_when_warm_server_dies_between_turns() {
        let dir =
            std::env::temp_dir().join(format!("sokki-copilot-warm-recover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let spawn_log = dir.join("spawns.log");
        // Exit on the 2nd session.create so the warm server dies right when the 2nd ask arrives.
        let bin = write_mock_warm_server(&dir, &spawn_log, Some(1));

        let warm = WarmClient::new(&bin, "", None, Duration::from_secs(30));
        let a1 = warm
            .ask("sys", "turn-1", Duration::from_secs(10))
            .expect("turn 1");
        assert!(a1.text.ends_with(":turn-1"));

        let a2 = warm
            .ask("sys", "turn-2", Duration::from_secs(10))
            .expect("turn 2 should auto-recover on fresh warm process");
        assert!(a2.text.ends_with(":turn-2"));
        warm.close();

        let spawns: Vec<String> = std::fs::read_to_string(&spawn_log)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(spawns.len(), 2, "expected respawn after crash: {spawns:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    fn assert_pid_dead_sync(pid: u32, label: &str) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let alive = unsafe { libc::kill(pid as libc::pid_t, 0) == 0 };
            if !alive {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("{label} pid {pid} is still alive after timeout");
    }

    #[cfg(unix)]
    fn assert_path_removed_sync(path: &Path, label: &str) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !path.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("{label} path {} still exists after timeout", path.display());
    }

    #[cfg(unix)]
    #[test]
    fn healthy_server_application_error_does_not_restart_warm_process() {
        use std::os::unix::fs::PermissionsExt;

        let dir =
            std::env::temp_dir().join(format!("sokki-copilot-warm-apperr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let spawn_log = dir.join("spawns.log");
        let bin = dir.join("mock-copilot-apperr");

        let script = format!(
            r#"#!/usr/bin/env python3
import json, os, sys

with open({spawn_log:?}, "a", encoding="utf-8") as f:
    f.write(f"{{os.getpid()}}\n")

def send(obj):
    raw = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {{len(raw)}}\r\n\r\n".encode("ascii") + raw)
    sys.stdout.buffer.flush()

def recv():
    headers = {{}}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        k, _, v = line.decode("ascii").partition(":")
        headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length", "0"))
    return json.loads(sys.stdin.buffer.read(n).decode("utf-8"))

while True:
    msg = recv()
    if msg is None:
        break
    method = msg.get("method")
    mid = msg.get("id")
    params = msg.get("params") or {{}}
    if method == "ping":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"message": "pong", "timestamp": 0, "protocolVersion": {proto}}}}})
    elif method == "connect":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "protocolVersion": {proto}, "version": "1.0.128-mock"}}}})
    elif method == "session.create":
        if params.get("model") == "bad-model":
            send({{"jsonrpc": "2.0", "id": mid, "error": {{"code": -32602, "message": "unknown model: bad-model"}}}})
        else:
            sid = params.get("sessionId") or "s-ok"
            send({{"jsonrpc": "2.0", "id": mid, "result": {{"sessionId": sid}}}})
    elif method == "session.sendAndWait":
        prompt = params.get("prompt", "")
        if prompt == "fail-turn":
            send({{"jsonrpc": "2.0", "id": mid, "error": {{"code": -32000, "message": "content policy rejected"}}}})
        else:
            send({{"jsonrpc": "2.0", "id": mid, "result": {{"aborted": False, "messageId": "m-1", "response": {{"id": "e1", "timestamp": "2026-12-16T00:00:00Z", "type": "assistant.message", "data": {{"messageId": "m-1", "content": f"pid={{os.getpid()}}:{{prompt}}", "model": "gpt-5.4"}}}}}}}})
    elif mid is not None:
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "success": True}}}})
"#,
            spawn_log = spawn_log.to_string_lossy().as_ref(),
            proto = copilot_sdk::SDK_PROTOCOL_VERSION,
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let warm = WarmClient::new(&bin, "", None, Duration::from_secs(30));
        let a1 = warm
            .ask("sys", "first", Duration::from_secs(10))
            .expect("first ok");

        let err = warm
            .ask("sys", "fail-turn", Duration::from_secs(10))
            .expect_err("application error should propagate");
        assert_eq!(err.failure, FailureKind::Failed);

        let a2 = warm
            .ask("sys", "second", Duration::from_secs(10))
            .expect("second ok on same warm process");
        assert_eq!(
            a1.text.split(':').next(),
            a2.text.split(':').next(),
            "healthy warm process should not have restarted: a1={a1:?} a2={a2:?}"
        );

        warm.close();
        let spawns: Vec<String> = std::fs::read_to_string(&spawn_log)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(spawns.len(), 1, "expected exactly 1 spawn, got {spawns:?}");

        // Also verify create_session application error on a warm server does not trigger a restart.
        let warm_bad = WarmClient::new(&bin, "bad-model", None, Duration::from_secs(30));
        let err = warm_bad
            .ask("sys", "ignored", Duration::from_secs(10))
            .expect_err("bad model error");
        assert_eq!(err.failure, FailureKind::Failed);
        warm_bad.close();

        let spawns: Vec<String> = std::fs::read_to_string(&spawn_log)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(
            spawns.len(),
            2,
            "bad-model create_session error must not respawn: {spawns:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn close_during_active_request_terminates_process_and_removes_scratch_dir() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "sokki-copilot-warm-close-active-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let meta_file = dir.join("meta.json");
        let gate_file = dir.join("release.gate");
        let bin = dir.join("mock-copilot-gated");

        let script = format!(
            r#"#!/usr/bin/env python3
import json, os, sys, time

def send(obj):
    raw = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {{len(raw)}}\r\n\r\n".encode("ascii") + raw)
    sys.stdout.buffer.flush()

def recv():
    headers = {{}}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        k, _, v = line.decode("ascii").partition(":")
        headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length", "0"))
    return json.loads(sys.stdin.buffer.read(n).decode("utf-8"))

while True:
    msg = recv()
    if msg is None:
        break
    method = msg.get("method")
    mid = msg.get("id")
    params = msg.get("params") or {{}}
    if method == "ping":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"message": "pong", "timestamp": 0, "protocolVersion": {proto}}}}})
    elif method == "connect":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "protocolVersion": {proto}, "version": "1.0.128-mock"}}}})
    elif method == "session.create":
        sid = params.get("sessionId") or "s-1"
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"sessionId": sid}}}})
    elif method == "session.sendAndWait":
        with open({meta_file:?}, "w", encoding="utf-8") as f:
            json.dump({{"pid": os.getpid(), "cwd": os.getcwd()}}, f)
        while not os.path.exists({gate_file:?}):
            time.sleep(0.02)
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"aborted": False, "messageId": "m-1", "response": {{"id": "e1", "timestamp": "2026-12-16T00:00:00Z", "type": "assistant.message", "data": {{"messageId": "m-1", "content": "done-after-close", "model": "gpt-5.4"}}}}}}}})
    elif mid is not None:
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "success": True}}}})
"#,
            meta_file = meta_file.to_string_lossy().as_ref(),
            gate_file = gate_file.to_string_lossy().as_ref(),
            proto = copilot_sdk::SDK_PROTOCOL_VERSION,
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let warm = Arc::new(WarmClient::new(&bin, "", None, Duration::from_secs(30)));
        let warm_bg = Arc::clone(&warm);
        let handle =
            std::thread::spawn(move || warm_bg.ask("sys", "hold", Duration::from_secs(10)));

        let deadline = Instant::now() + Duration::from_secs(5);
        while !meta_file.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&meta_file).unwrap()).unwrap();
        let pid = meta["pid"].as_u64().unwrap() as u32;
        let cwd = PathBuf::from(meta["cwd"].as_str().unwrap());

        // Close while the request is actively in flight.
        warm.close();
        // Release the in-flight request.
        std::fs::write(&gate_file, "go").unwrap();

        let ans = handle.join().unwrap().expect("in-flight ask should finish");
        assert_eq!(ans.text, "done-after-close");

        assert_pid_dead_sync(pid, "retired warm child");
        assert_path_removed_sync(&cwd, "retired warm scratch dir");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn drop_during_startup_terminates_process_and_removes_scratch_dir() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "sokki-copilot-warm-drop-startup-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let meta_file = dir.join("meta.json");
        let gate_file = dir.join("release.gate");
        let bin = dir.join("mock-copilot-slow-start");

        let script = format!(
            r#"#!/usr/bin/env python3
import json, os, sys, time

with open({meta_file:?}, "w", encoding="utf-8") as f:
    json.dump({{"pid": os.getpid(), "cwd": os.getcwd()}}, f)

def send(obj):
    raw = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {{len(raw)}}\r\n\r\n".encode("ascii") + raw)
    sys.stdout.buffer.flush()

def recv():
    headers = {{}}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        k, _, v = line.decode("ascii").partition(":")
        headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length", "0"))
    return json.loads(sys.stdin.buffer.read(n).decode("utf-8"))

while not os.path.exists({gate_file:?}):
    time.sleep(0.02)

while True:
    msg = recv()
    if msg is None:
        break
    method = msg.get("method")
    mid = msg.get("id")
    if method == "ping":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"message": "pong", "timestamp": 0, "protocolVersion": {proto}}}}})
    elif mid is not None:
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "success": True}}}})
"#,
            meta_file = meta_file.to_string_lossy().as_ref(),
            gate_file = gate_file.to_string_lossy().as_ref(),
            proto = copilot_sdk::SDK_PROTOCOL_VERSION,
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let warm = WarmClient::new(&bin, "", None, Duration::from_secs(30));
        warm.prime();

        let deadline = Instant::now() + Duration::from_secs(5);
        while !meta_file.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&meta_file).unwrap()).unwrap();
        let pid = meta["pid"].as_u64().unwrap() as u32;
        let cwd = PathBuf::from(meta["cwd"].as_str().unwrap());

        // Drop WarmClient while prime() is still waiting on handshake.
        drop(warm);
        std::fs::write(&gate_file, "go").unwrap();

        assert_pid_dead_sync(pid, "dropped-during-startup child");
        assert_path_removed_sync(&cwd, "dropped-during-startup scratch dir");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn force_close_during_active_request_and_startup_terminates_synchronously() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "sokki-copilot-warm-force-close-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let meta_file = dir.join("meta.json");
        let entered_file = dir.join("entered.flag");
        let bin = dir.join("mock-copilot-stuck");

        let script = format!(
            r#"#!/usr/bin/env python3
import json, os, sys, time

with open({meta_file:?}, "w", encoding="utf-8") as f:
    json.dump({{"pid": os.getpid(), "cwd": os.getcwd()}}, f)

def send(obj):
    raw = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {{len(raw)}}\r\n\r\n".encode("ascii") + raw)
    sys.stdout.buffer.flush()

def recv():
    headers = {{}}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        k, _, v = line.decode("ascii").partition(":")
        headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length", "0"))
    return json.loads(sys.stdin.buffer.read(n).decode("utf-8"))

while True:
    msg = recv()
    if msg is None:
        break
    method = msg.get("method")
    mid = msg.get("id")
    params = msg.get("params") or {{}}
    if method == "ping":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"message": "pong", "timestamp": 0, "protocolVersion": {proto}}}}})
    elif method == "connect":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "protocolVersion": {proto}, "version": "1.0.128-mock"}}}})
    elif method == "session.create":
        sid = params.get("sessionId") or "s-1"
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"sessionId": sid}}}})
    elif method == "session.sendAndWait":
        open({entered_file:?}, "w").close()
        time.sleep(30)
    elif mid is not None:
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "success": True}}}})
"#,
            meta_file = meta_file.to_string_lossy().as_ref(),
            entered_file = entered_file.to_string_lossy().as_ref(),
            proto = copilot_sdk::SDK_PROTOCOL_VERSION,
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let warm = Arc::new(WarmClient::new(&bin, "", None, Duration::from_secs(30)));
        let warm_bg = Arc::clone(&warm);
        let req_thread =
            std::thread::spawn(move || warm_bg.ask("sys", "hang", Duration::from_secs(20)));

        let deadline = Instant::now() + Duration::from_secs(5);
        while !entered_file.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            entered_file.exists(),
            "in-flight request never reached server"
        );
        let meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&meta_file).unwrap()).unwrap();
        let pid = meta["pid"].as_u64().unwrap() as u32;
        let cwd = PathBuf::from(meta["cwd"].as_str().unwrap());

        // `force_close` must synchronously terminate the child and remove its
        // scratch dir even while the turn is still in flight.
        warm.force_close(Duration::from_millis(100));
        assert_pid_dead_sync(pid, "force-closed child");
        assert!(
            !cwd.exists(),
            "force_close must remove scratch dir before returning"
        );
        let res = req_thread.join().unwrap();
        assert!(res.is_err(), "in-flight turn should fail after force_close");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn force_close_terminates_client_retired_by_close_while_active() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "sokki-copilot-warm-retired-force-close-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let meta_file = dir.join("meta.json");
        let entered_file = dir.join("entered.flag");
        let bin = dir.join("mock-copilot-retired");

        let script = format!(
            r#"#!/usr/bin/env python3
import json, os, sys, time

with open({meta_file:?}, "w", encoding="utf-8") as f:
    json.dump({{"pid": os.getpid(), "cwd": os.getcwd()}}, f)

def send(obj):
    raw = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {{len(raw)}}\r\n\r\n".encode("ascii") + raw)
    sys.stdout.buffer.flush()

def recv():
    headers = {{}}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        k, _, v = line.decode("ascii").partition(":")
        headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length", "0"))
    return json.loads(sys.stdin.buffer.read(n).decode("utf-8"))

while True:
    msg = recv()
    if msg is None:
        break
    method = msg.get("method")
    mid = msg.get("id")
    params = msg.get("params") or {{}}
    if method == "ping":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"message": "pong", "timestamp": 0, "protocolVersion": {proto}}}}})
    elif method == "connect":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "protocolVersion": {proto}, "version": "1.0.128-mock"}}}})
    elif method == "session.create":
        sid = params.get("sessionId") or "s-1"
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"sessionId": sid}}}})
    elif method == "session.sendAndWait":
        open({entered_file:?}, "w").close()
        time.sleep(30)
    elif mid is not None:
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "success": True}}}})
"#,
            meta_file = meta_file.to_string_lossy().as_ref(),
            entered_file = entered_file.to_string_lossy().as_ref(),
            proto = copilot_sdk::SDK_PROTOCOL_VERSION,
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let warm = Arc::new(WarmClient::new(&bin, "", None, Duration::from_secs(30)));
        let warm_bg = Arc::clone(&warm);
        let req_thread =
            std::thread::spawn(move || warm_bg.ask("sys", "hang", Duration::from_secs(20)));

        let deadline = Instant::now() + Duration::from_secs(5);
        while !entered_file.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(entered_file.exists(), "in-flight turn never reached server");
        let meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&meta_file).unwrap()).unwrap();
        let pid = meta["pid"].as_u64().unwrap() as u32;
        let cwd = PathBuf::from(meta["cwd"].as_str().unwrap());

        // `close()` retires the live client without killing it while the turn is active.
        warm.close();
        assert!(
            warm.has_live_process(),
            "retired client with active turn must still report a live process"
        );

        // `force_close()` must still find that retired client and synchronously tear it down.
        warm.force_close(Duration::from_millis(80));
        assert_pid_dead_sync(pid, "retired then force-closed child");
        assert!(
            !cwd.exists(),
            "force_close must remove retired client's scratch dir before returning"
        );
        let res = req_thread.join().unwrap();
        assert!(res.is_err());

        let stop_deadline = Instant::now() + Duration::from_secs(2);
        while warm.has_live_process() && Instant::now() < stop_deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            !warm.has_live_process(),
            "handle must report no live processes once teardown completes"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn dead_transport_with_classified_auth_error_still_evicts_on_create_and_send() {
        use std::os::unix::fs::PermissionsExt;

        for fail_on in ["session.create", "session.sendAndWait"] {
            let dir = std::env::temp_dir().join(format!(
                "sokki-warm-dead-auth-{}-{}-{}",
                fail_on.replace('.', "-"),
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let bin = dir.join("fake-copilot-dead-auth");
            let spawns_file = dir.join("spawns.log");

            let script = format!(
                r#"#!/usr/bin/env python3
import json, os, sys

with open({spawns_file:?}, "a") as f:
    f.write(f"{{os.getpid()}}\n")
with open({spawns_file:?}, "r") as f:
    spawn_num = len([line for line in f if line.strip()])

def send(obj):
    data = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {{len(data)}}\r\n\r\n".encode("ascii") + data)
    sys.stdout.buffer.flush()

def recv():
    headers = {{}}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        k, _, v = line.decode("ascii", errors="ignore").partition(":")
        headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length", "0"))
    return json.loads(sys.stdin.buffer.read(n).decode("utf-8"))

while True:
    msg = recv()
    if msg is None:
        break
    method = msg.get("method")
    mid = msg.get("id")
    params = msg.get("params") or {{}}
    if method == "ping":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"message": "pong", "timestamp": 0, "protocolVersion": {proto}}}}})
    elif method == "connect":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "protocolVersion": {proto}, "version": "1.0.128-mock"}}}})
    elif method == "session.create":
        if spawn_num == 1 and {fail_on:?} == "session.create":
            send({{"jsonrpc": "2.0", "id": mid, "error": {{"code": -32000, "message": "not authenticated: connection closed"}}}})
            os._exit(1)
        sid = params.get("sessionId") or "s-1"
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"sessionId": sid}}}})
    elif method == "session.sendAndWait":
        if spawn_num == 1 and {fail_on:?} == "session.sendAndWait":
            send({{"jsonrpc": "2.0", "id": mid, "error": {{"code": -32000, "message": "not authenticated: connection closed"}}}})
            os._exit(1)
        send({{
            "jsonrpc": "2.0",
            "id": mid,
            "result": {{
                "aborted": False,
                "messageId": "m1",
                "response": {{
                    "id": "e1",
                    "timestamp": "2026-12-16T00:00:00Z",
                    "type": "assistant.message",
                    "data": {{"messageId": "m1", "content": "recovered ok"}},
                }},
            }},
        }})
    elif mid is not None:
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "success": True}}}})
"#,
                spawns_file = spawns_file.to_string_lossy().as_ref(),
                fail_on = fail_on,
                proto = copilot_sdk::SDK_PROTOCOL_VERSION,
            );
            std::fs::write(&bin, script).unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

            let warm = WarmClient::new(&bin, "", None, Duration::from_secs(30));
            // First ask: server returns a turn-correlated auth RPC error and exits.
            // Must return LoggedOut (not retry automatically) AND evict the dead server.
            let first = warm.ask("sys", "first", Duration::from_secs(10));
            let err = first.expect_err("first ask must fail with LoggedOut");
            assert_eq!(
                err.failure,
                FailureKind::LoggedOut,
                "{fail_on}: expected LoggedOut classification, got {err:?}"
            );
            let spawns_after_first = std::fs::read_to_string(&spawns_file)
                .unwrap()
                .lines()
                .count();
            assert_eq!(
                spawns_after_first, 1,
                "{fail_on}: Auth failure must NOT trigger automatic retry"
            );

            // Second ask: because the dead server was evicted, this must spawn a fresh
            // server (spawn #2) and succeed instead of reusing the dead transport.
            let second = warm
                .ask("sys", "second", Duration::from_secs(10))
                .unwrap_or_else(|e| {
                    panic!("{fail_on}: second ask should spawn fresh server: {e:?}")
                });
            assert_eq!(second.text, "recovered ok");
            let spawns_after_second = std::fs::read_to_string(&spawns_file)
                .unwrap()
                .lines()
                .count();
            assert_eq!(
                spawns_after_second, 2,
                "{fail_on}: dead server must have been evicted so second ask spawns fresh server"
            );

            warm.force_close(Duration::from_millis(200));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[cfg(unix)]
    #[test]
    fn force_close_during_blocked_handshake_waits_for_exit_and_scratch_cleanup_with_zero_drain() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "sokki-warm-blocked-handshake-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let meta_file = dir.join("meta.json");
        let bin = dir.join("mock-copilot-hang-handshake");

        let script = format!(
            r#"#!/usr/bin/env python3
import json, os, sys, time

with open({meta_file:?}, "w", encoding="utf-8") as f:
    json.dump({{"pid": os.getpid(), "cwd": os.getcwd()}}, f)

# Block indefinitely before replying to the initial ping handshake.
time.sleep(60)
"#,
            meta_file = meta_file.to_string_lossy().as_ref(),
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let warm = WarmClient::new(&bin, "", None, Duration::from_secs(30));
        warm.prime();

        let deadline = Instant::now() + Duration::from_secs(5);
        while !meta_file.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(meta_file.exists(), "startup child never launched");
        let meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&meta_file).unwrap()).unwrap();
        let pid = meta["pid"].as_u64().unwrap() as u32;
        let cwd = PathBuf::from(meta["cwd"].as_str().unwrap());
        assert!(cwd.exists(), "scratch dir should exist during handshake");

        // Call force_close with ZERO drain while startup handshake is blocked.
        // Assert immediately (no polling/sleep) that the child is already reaped
        // and its scratch directory is already removed when force_close returns.
        warm.force_close(Duration::ZERO);
        let still_alive = unsafe { libc::kill(pid as libc::pid_t, 0) == 0 };
        assert!(
            !still_alive,
            "force_close must reap cancelled startup child before returning (pid {pid} still alive)"
        );
        assert!(
            !cwd.exists(),
            "force_close must remove cancelled startup scratch dir before returning"
        );
        assert!(
            !warm.has_live_process(),
            "warm client must report no live process immediately after force_close"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn delayed_prior_turn_stderr_does_not_misclassify_later_turn_or_suppress_dead_retry() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "sokki-warm-delayed-stderr-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("fake-copilot-delayed-stderr");
        let spawns_file = dir.join("spawns.log");

        // Deterministic delayed-ingestion simulation (zero fixed sleeps):
        // Turn 1 returns its JSON-RPC success response without flushing stderr yet.
        // When Turn 2's `session.create` arrives on spawn #1, the server writes the
        // delayed Turn 1 rate-limit warning to stderr right before dying. Because
        // turn classification uses turn-correlated RPC diagnostics rather than
        // shared process stderr, Turn 2 must NOT be misclassified as Limit and must
        // transparently retry on spawn #2.
        let script = format!(
            r#"#!/usr/bin/env python3
import json, os, sys

with open({spawns_file:?}, "a") as f:
    f.write(f"{{os.getpid()}}\n")
with open({spawns_file:?}, "r") as f:
    spawn_num = len([line for line in f if line.strip()])

def send(obj):
    data = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {{len(data)}}\r\n\r\n".encode("ascii") + data)
    sys.stdout.buffer.flush()

def recv():
    headers = {{}}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        k, _, v = line.decode("ascii", errors="ignore").partition(":")
        headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length", "0"))
    return json.loads(sys.stdin.buffer.read(n).decode("utf-8"))

creates = 0
while True:
    msg = recv()
    if msg is None:
        break
    method = msg.get("method")
    mid = msg.get("id")
    params = msg.get("params") or {{}}
    if method == "ping":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"message": "pong", "timestamp": 0, "protocolVersion": {proto}}}}})
    elif method == "connect":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "protocolVersion": {proto}, "version": "1.0.128-mock"}}}})
    elif method == "session.create":
        creates += 1
        if spawn_num == 1 and creates == 2:
            # Deterministically deliver Turn 1's delayed stderr warning AFTER
            # Turn 2 has already started its RPC, then crash the transport.
            sys.stderr.write("warning: 429 rate limit exceeded on previous probe\n")
            sys.stderr.flush()
            os._exit(1)
        sid = params.get("sessionId") or f"s-{{creates}}"
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"sessionId": sid}}}})
    elif method == "session.sendAndWait":
        text = "turn 1 ok" if (spawn_num == 1 and creates == 1) else "turn 2 recovered"
        send({{"jsonrpc": "2.0", "id": mid, "result": {{
            "aborted": False,
            "messageId": f"m-{{creates}}",
            "response": {{
                "id": f"e-{{creates}}",
                "timestamp": "2026-12-16T00:00:00Z",
                "type": "assistant.message",
                "data": {{"messageId": f"m-{{creates}}", "content": text}},
            }},
        }}}})
    elif mid is not None:
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "success": True}}}})
"#,
            spawns_file = spawns_file.to_string_lossy().as_ref(),
            proto = copilot_sdk::SDK_PROTOCOL_VERSION,
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let warm = WarmClient::new(&bin, "", None, Duration::from_secs(30));
        let first = warm
            .ask("sys", "first", Duration::from_secs(10))
            .expect("turn 1 should succeed");
        assert_eq!(first.text, "turn 1 ok");

        let second = warm
            .ask("sys", "second", Duration::from_secs(10))
            .expect("turn 2 should retry on fresh server instead of inheriting delayed stderr");
        assert_eq!(second.text, "turn 2 recovered");

        let spawn_count = std::fs::read_to_string(&spawns_file)
            .unwrap()
            .lines()
            .count();
        assert_eq!(spawn_count, 2, "expected fresh server respawn for turn 2");

        warm.force_close(Duration::from_millis(200));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn concurrent_turn_stderr_never_misclassifies_other_turns_while_overlapping_or_exiting() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "sokki-warm-concurrent-stderr-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("fake-copilot-concurrent-stderr");
        let spawns_file = dir.join("spawns.log");
        let release_b = dir.join("release_b.flag");

        // Subcase A (spawn 1, prompts "overlap-a" & "overlap-b"):
        //   Both turns enter `session.sendAndWait` concurrently. The server emits
        //   a 429 rate-limit warning on stderr and succeeds "overlap-a" first.
        //   Only after the caller confirms "overlap-a" has finished (so active == 1)
        //   and writes `release_b`, the server returns a generic RPC error to
        //   "overlap-b". "overlap-b" must classify as Failed (NOT Limit).
        // Subcase B (spawn 1, prompts "exit-a" & "exit-b"):
        //   Both turns enter `session.sendAndWait` concurrently. The server emits
        //   a 429 rate-limit warning on stderr and exits immediately while both
        //   turns are active. Both must classify as Failed (NOT Limit), evict the
        //   dead server, and a follow-up turn must spawn #2 and succeed.
        let script = format!(
            r#"#!/usr/bin/env python3
import json, os, sys, threading, time

with open({spawns_file:?}, "a") as f:
    f.write(f"{{os.getpid()}}\n")
with open({spawns_file:?}, "r") as f:
    spawn_num = len([line for line in f if line.strip()])

release_b = {release_b:?}
send_lock = threading.Lock()
state_lock = threading.Lock()
pending = {{}}

def send(obj):
    data = json.dumps(obj).encode("utf-8")
    frame = f"Content-Length: {{len(data)}}\r\n\r\n".encode("ascii") + data
    with send_lock:
        sys.stdout.buffer.write(frame)
        sys.stdout.buffer.flush()

def recv():
    headers = {{}}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        k, _, v = line.decode("ascii", errors="ignore").partition(":")
        headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length", "0"))
    return json.loads(sys.stdin.buffer.read(n).decode("utf-8"))

def ok_resp(mid, text):
    send({{"jsonrpc": "2.0", "id": mid, "result": {{
        "aborted": False,
        "messageId": f"m-{{mid}}",
        "response": {{
            "id": f"e-{{mid}}",
            "timestamp": "2026-12-16T00:00:00Z",
            "type": "assistant.message",
            "data": {{"messageId": f"m-{{mid}}", "content": text}},
        }},
    }}}})

def finish_overlap_b(mid_b):
    deadline = time.monotonic() + 10.0
    while not os.path.exists(release_b) and time.monotonic() < deadline:
        time.sleep(0.01)
    send({{"jsonrpc": "2.0", "id": mid_b, "error": {{"code": -32000, "message": "internal server error"}}}})

creates = 0
while True:
    msg = recv()
    if msg is None:
        break
    method = msg.get("method")
    mid = msg.get("id")
    params = msg.get("params") or {{}}
    if method == "ping":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"message": "pong", "timestamp": 0, "protocolVersion": {proto}}}}})
    elif method == "connect":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "protocolVersion": {proto}, "version": "1.0.128-mock"}}}})
    elif method == "session.create":
        creates += 1
        sid = params.get("sessionId") or f"s-{{creates}}"
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"sessionId": sid}}}})
    elif method == "session.sendAndWait":
        prompt = params.get("prompt") or ""
        if spawn_num == 1 and prompt in ("overlap-a", "overlap-b"):
            with state_lock:
                pending[prompt] = mid
                if "overlap-a" in pending and "overlap-b" in pending:
                    mid_a = pending.pop("overlap-a")
                    mid_b = pending.pop("overlap-b")
                    sys.stderr.write("warning: 429 rate limit exceeded on overlapping turn A\n")
                    sys.stderr.flush()
                    ok_resp(mid_a, "overlap A ok")
                    threading.Thread(target=finish_overlap_b, args=(mid_b,), daemon=True).start()
        elif spawn_num == 1 and prompt in ("exit-a", "exit-b"):
            with state_lock:
                pending[prompt] = mid
                if "exit-a" in pending and "exit-b" in pending:
                    sys.stderr.write("warning: 429 rate limit exceeded right before exit\n")
                    sys.stderr.flush()
                    os._exit(1)
        else:
            ok_resp(mid, f"recovered:{{prompt}}")
    elif mid is not None:
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "success": True}}}})
"#,
            spawns_file = spawns_file.to_string_lossy().as_ref(),
            release_b = release_b.to_string_lossy().as_ref(),
            proto = copilot_sdk::SDK_PROTOCOL_VERSION,
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let warm = WarmClient::new(&bin, "", None, Duration::from_secs(30));

        // Subcase A: overlapping turn A emits 429 stderr and completes before turn B fails.
        let (res_a, res_b) = std::thread::scope(|s| {
            let h_a = s.spawn(|| warm.ask("sys", "overlap-a", Duration::from_secs(10)));
            let h_b = s.spawn(|| warm.ask("sys", "overlap-b", Duration::from_secs(10)));
            let a = h_a.join().unwrap();
            // Confirm turn A has returned (active count dropped to 1) AND that
            // the separate stderr reader task has already buffered turn A's 429
            // warning before releasing turn B.
            assert_eq!(a.as_ref().unwrap().text, "overlap A ok");
            assert!(
                warm.wait_for_stderr_contains("429 rate limit exceeded", Duration::from_secs(5)),
                "stderr reader must buffer turn A's warning before releasing turn B"
            );
            std::fs::write(&release_b, "go").unwrap();
            let b = h_b.join().unwrap();
            (a, b)
        });
        assert!(res_a.is_ok());
        let err_b = res_b.expect_err("overlap-b must fail with RPC error");
        assert_eq!(
            err_b.failure,
            FailureKind::Failed,
            "overlapping turn A's stderr must not misclassify turn B as Limit: {err_b:?}"
        );

        // Subcase B: server emits 429 stderr and exits while both exit-a and exit-b are active.
        let (exit_a, exit_b) = std::thread::scope(|s| {
            let h_a = s.spawn(|| warm.ask("sys", "exit-a", Duration::from_secs(10)));
            let h_b = s.spawn(|| warm.ask("sys", "exit-b", Duration::from_secs(10)));
            (h_a.join().unwrap(), h_b.join().unwrap())
        });
        for (label, res) in [("exit-a", exit_a), ("exit-b", exit_b)] {
            let err = res.expect_err("exiting server must fail active concurrent turn");
            assert_eq!(
                err.failure,
                FailureKind::Failed,
                "{label}: unattributed stderr on concurrent exit must not misclassify as Limit: {err:?}"
            );
        }

        // Dead server was evicted; next turn spawns server #2 and succeeds.
        let after = warm
            .ask("sys", "after-crash", Duration::from_secs(10))
            .expect("post-crash turn should respawn warm server");
        assert_eq!(after.text, "recovered:after-crash");
        let spawn_count = std::fs::read_to_string(&spawns_file)
            .unwrap()
            .lines()
            .count();
        assert_eq!(spawn_count, 2, "expected fresh server respawn after crash");

        warm.force_close(Duration::from_millis(200));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

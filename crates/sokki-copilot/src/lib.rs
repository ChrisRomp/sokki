//! Synchronous out-of-process GitHub Copilot SDK bridge for Sokki.
//!
//! Spawns the user's installed `copilot` CLI binary in `--server --stdio` mode
//! and drives it over JSON-RPC via `copilot-sdk` (`default-features = false`).
//! All calls run in `ClientMode::Empty` with built-in tools disabled, full
//! system-prompt replacement (`mode: "replace"`), and provider-native
//! `response_schema` structured output when requested.

pub mod agent;
pub mod error;
pub mod transport;
pub mod warm;

use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use copilot_sdk::session_events::AssistantMessageData;
use copilot_sdk::{Client, CreateSessionOptions, MessageOptions, SystemMessageConfig};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use agent::{default_agent_flags, AgentOptions, AgentPolicy};
pub use error::{CopilotError, FailureKind};
pub use warm::{WarmClient, DEFAULT_IDLE_TTL};

/// Startup handshake timeout for spawning the local `copilot` stdio server.
pub(crate) const STARTUP_TIMEOUT: Duration = Duration::from_secs(15);
/// Timeout for lightweight metadata RPCs (`auth.getStatus`, `models.list`, `account.getQuota`).
const META_TIMEOUT: Duration = Duration::from_secs(15);

/// One non-agent LLM request routed through the Copilot SDK.
pub struct Request<'a> {
    /// Path to the user's `copilot` executable.
    pub binary: &'a Path,
    /// Model ID (e.g. `"claude-sonnet-4.6"`), or empty / `"auto"` for Copilot Fusion (Auto).
    pub model: &'a str,
    /// System prompt replacing the default CLI prompt completely.
    pub system: &'a str,
    /// User prompt text.
    pub prompt: &'a str,
    /// Optional JSON Schema enforced via provider-native `response_format`.
    pub schema: Option<&'a Value>,
    /// Maximum time to wait for the model's final response.
    pub timeout: Duration,
    /// Run at macOS background QoS (`taskpolicy -b`) while a meeting records.
    pub background: bool,
    /// Optional `PATH` override so npm/nvm/Homebrew launchers find their runtime
    /// even when Sokki was started from Finder with a minimal `PATH`.
    pub env_path: Option<&'a str>,
}

/// Successful response from a Copilot SDK turn.
#[derive(Debug, Clone)]
pub struct Answer {
    /// Assistant output text (raw JSON when `Request::schema` was set).
    pub text: String,
    /// Effective model ID reported by Copilot, if returned.
    pub model: String,
    /// Wall-clock duration of the call.
    pub elapsed: Duration,
}

/// Zero-token authentication status from `auth.getStatus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopilotAuth {
    /// Whether the `copilot` CLI has a valid signed-in account.
    pub logged_in: bool,
    /// GitHub username (`login`), when authenticated.
    pub login: Option<String>,
    /// Auth source type reported by Copilot (e.g. `"user"`, `"env"`).
    pub auth_type: Option<String>,
    /// Optional status message from Copilot.
    pub message: Option<String>,
}

/// One account-entitled model returned by `models.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopilotModel {
    /// Model identifier passed to `session.create` (e.g. `"auto"`, `"claude-sonnet-4.6"`).
    pub id: String,
    /// Display name returned by Copilot (e.g. `"Auto"`, `"Claude Sonnet 4.6"`).
    pub name: String,
    /// True when this entry represents Copilot's Auto routing entry.
    pub is_auto: bool,
}

/// Zero-token account quota snapshot from `account.getQuota`.
#[derive(Debug, Clone, PartialEq)]
pub struct QuotaStatus {
    /// True if any tracked quota snapshot reports zero remaining capacity.
    pub exhausted: bool,
    /// Earliest known reset timestamp (Unix seconds), if present.
    pub resets_at: Option<i64>,
    /// Minimum remaining percentage across finite snapshots, if any.
    pub remaining_pct: Option<f64>,
}

fn runtime() -> Result<&'static tokio::runtime::Runtime, CopilotError> {
    static RT: OnceLock<Result<tokio::runtime::Runtime, String>> = OnceLock::new();
    match RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("sokki-copilot")
            .enable_all()
            .build()
            .map_err(|e| e.to_string())
    }) {
        Ok(rt) => Ok(rt),
        Err(msg) => Err(CopilotError::new(
            FailureKind::Failed,
            format!("failed to start async runtime: {msg}"),
        )),
    }
}

/// Execute a single isolated non-agent turn against the user's `copilot` CLI.
pub fn run(req: &Request<'_>) -> Result<Answer, CopilotError> {
    let rt = runtime()?;
    rt.block_on(run_async(req))
}

/// Execute a workspace-scoped Workflows agent turn against the user's `copilot`
/// CLI (`ClientMode::CodingAgent`) with explicit permission-handler enforcement.
pub fn run_agent(req: &Request<'_>, agent: &AgentOptions<'_>) -> Result<Answer, CopilotError> {
    let rt = runtime()?;
    rt.block_on(agent::run_agent_async(req, agent))
}

/// Check zero-token authentication status via `auth.getStatus`.
pub fn auth_status(binary: &Path) -> Result<CopilotAuth, CopilotError> {
    auth_status_with_path(binary, None)
}

/// Check zero-token authentication status via `auth.getStatus` with an explicit child `PATH`.
pub fn auth_status_with_path(
    binary: &Path,
    env_path: Option<&str>,
) -> Result<CopilotAuth, CopilotError> {
    let rt = runtime()?;
    rt.block_on(auth_status_async(binary, env_path))
}

/// List models available to the signed-in Copilot account via `models.list`.
pub fn list_models(binary: &Path) -> Result<Vec<CopilotModel>, CopilotError> {
    list_models_with_path(binary, None)
}

/// List models available to the signed-in Copilot account via `models.list` with an explicit child `PATH`.
pub fn list_models_with_path(
    binary: &Path,
    env_path: Option<&str>,
) -> Result<Vec<CopilotModel>, CopilotError> {
    let rt = runtime()?;
    rt.block_on(list_models_async(binary, env_path))
}

/// Inspect zero-token account quota status via `account.getQuota`.
pub fn quota_status(binary: &Path) -> Result<QuotaStatus, CopilotError> {
    quota_status_with_path(binary, None)
}

/// Inspect zero-token account quota status via `account.getQuota` with an explicit child `PATH`.
pub fn quota_status_with_path(
    binary: &Path,
    env_path: Option<&str>,
) -> Result<QuotaStatus, CopilotError> {
    let rt = runtime()?;
    rt.block_on(quota_status_async(binary, env_path))
}

async fn run_async(req: &Request<'_>) -> Result<Answer, CopilotError> {
    let started = Instant::now();
    let (client, guard, work_dir, config_dir) =
        transport::spawn_client(req.binary, req.background, STARTUP_TIMEOUT, req.env_path).await?;

    let result = run_on_client(&client, req, &work_dir, &config_dir, started).await;
    let stderr = guard.stderr_summary();
    guard.shutdown(client).await;

    result.map_err(|e| {
        if e.failure == FailureKind::Failed && !stderr.is_empty() {
            error::classify_error(&e.detail, &stderr)
        } else {
            e
        }
    })
}

async fn run_on_client(
    client: &Client,
    req: &Request<'_>,
    work_dir: &Path,
    config_dir: &Path,
    started: Instant,
) -> Result<Answer, CopilotError> {
    let mut opts = CreateSessionOptions::default();
    opts.working_directory = Some(work_dir.to_path_buf());
    opts.config_directory = Some(config_dir.to_path_buf());
    opts.enable_config_discovery = Some(false);
    opts.mcp.servers = Some(Default::default());
    opts.tools = opts.tools.with_available_tools(Vec::<String>::new());

    let requested_model = req.model.trim();
    if !requested_model.is_empty() && !requested_model.eq_ignore_ascii_case("auto") {
        opts.model = Some(requested_model.to_string());
    }

    if !req.system.is_empty() {
        opts.system_message = Some(
            SystemMessageConfig::new()
                .with_mode("replace")
                .with_content(req.system),
        );
    }

    let session = tokio::time::timeout(STARTUP_TIMEOUT, client.create_session(opts))
        .await
        .map_err(|_| CopilotError::new(FailureKind::Timeout, "session creation timed out"))?
        .map_err(|e| error::classify_error(&e.to_string(), ""))?;

    let mut msg = MessageOptions::new(req.prompt);
    msg.wait_timeout = Some(req.timeout);
    if let Some(schema) = req.schema {
        msg = msg.with_response_schema(schema.clone());
    }

    let send_res = session.send_and_wait(msg).await;
    let _ = tokio::time::timeout(Duration::from_secs(2), session.disconnect()).await;

    let event = send_res
        .map_err(|e| error::classify_error(&e.to_string(), ""))?
        .ok_or_else(|| {
            CopilotError::new(
                FailureKind::Failed,
                "Copilot session ended without an assistant response",
            )
        })?;

    let data = AssistantMessageData::deserialize(&event.data).map_err(|e| {
        CopilotError::new(
            FailureKind::Failed,
            format!("failed to decode assistant message: {e}"),
        )
    })?;

    let text = if req.schema.is_some() {
        error::extract_json_payload(&data.content)?
    } else {
        let trimmed = data.content.trim().to_string();
        if trimmed.is_empty() {
            return Err(CopilotError::new(
                FailureKind::Failed,
                "Copilot returned an empty response",
            ));
        }
        trimmed
    };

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

    Ok(Answer {
        text,
        model,
        elapsed: started.elapsed(),
    })
}

async fn auth_status_async(
    binary: &Path,
    env_path: Option<&str>,
) -> Result<CopilotAuth, CopilotError> {
    let (client, guard, _, _) =
        transport::spawn_client(binary, false, STARTUP_TIMEOUT, env_path).await?;
    let res = auth_status_on_client(&client).await;
    let stderr = guard.stderr_summary();
    guard.shutdown(client).await;
    res.map_err(|e| error::classify_error(&e.detail, &stderr))
}

async fn auth_status_on_client(client: &Client) -> Result<CopilotAuth, CopilotError> {
    let resp = tokio::time::timeout(META_TIMEOUT, client.get_auth_status())
        .await
        .map_err(|_| CopilotError::new(FailureKind::Timeout, "auth check timed out"))?
        .map_err(|e| error::classify_error(&e.to_string(), ""))?;

    Ok(CopilotAuth {
        logged_in: resp.is_authenticated,
        login: resp.login.filter(|s| !s.trim().is_empty()),
        auth_type: resp.auth_type.filter(|s| !s.trim().is_empty()),
        message: resp.status_message.filter(|s| !s.trim().is_empty()),
    })
}

async fn list_models_async(
    binary: &Path,
    env_path: Option<&str>,
) -> Result<Vec<CopilotModel>, CopilotError> {
    let (client, guard, _, _) =
        transport::spawn_client(binary, false, STARTUP_TIMEOUT, env_path).await?;
    let res = list_models_on_client(&client).await;
    let stderr = guard.stderr_summary();
    guard.shutdown(client).await;
    res.map_err(|e| error::classify_error(&e.detail, &stderr))
}

async fn list_models_on_client(client: &Client) -> Result<Vec<CopilotModel>, CopilotError> {
    let resp = tokio::time::timeout(META_TIMEOUT, client.rpc().models().list())
        .await
        .map_err(|_| CopilotError::new(FailureKind::Timeout, "model list timed out"))?
        .map_err(|e| error::classify_error(&e.to_string(), ""))?;

    let models = resp
        .models
        .into_iter()
        .map(|m| {
            let is_auto = m.id.eq_ignore_ascii_case("auto");
            CopilotModel {
                id: m.id,
                name: m.name,
                is_auto,
            }
        })
        .collect();
    Ok(models)
}

async fn quota_status_async(
    binary: &Path,
    env_path: Option<&str>,
) -> Result<QuotaStatus, CopilotError> {
    let (client, guard, _, _) =
        transport::spawn_client(binary, false, STARTUP_TIMEOUT, env_path).await?;
    let res = quota_status_on_client(&client).await;
    let stderr = guard.stderr_summary();
    guard.shutdown(client).await;
    res.map_err(|e| error::classify_error(&e.detail, &stderr))
}

async fn quota_status_on_client(client: &Client) -> Result<QuotaStatus, CopilotError> {
    let resp = tokio::time::timeout(META_TIMEOUT, client.rpc().account().get_quota())
        .await
        .map_err(|_| CopilotError::new(FailureKind::Timeout, "quota check timed out"))?
        .map_err(|e| error::classify_error(&e.to_string(), ""))?;

    let mut exhausted = false;
    let mut resets_at: Option<i64> = None;
    let mut min_pct: Option<f64> = None;

    for snap in resp.quota_snapshots.values() {
        if !snap.is_unlimited_entitlement {
            let pct = snap.remaining_percentage;
            min_pct = Some(min_pct.map_or(pct, |cur| cur.min(pct)));
            if pct <= 0.0
                && !snap.overage_allowed_with_exhausted_quota
                && !snap.usage_allowed_with_exhausted_quota
            {
                exhausted = true;
            }
            if let Some(ref reset) = snap.reset_date {
                if let Some(ts) = error::extract_reset_timestamp(reset) {
                    resets_at = Some(resets_at.map_or(ts, |cur| cur.min(ts)));
                }
            }
        }
    }

    Ok(QuotaStatus {
        exhausted,
        resets_at,
        remaining_pct: min_pct,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use copilot_sdk::{Client, ClientMode, SDK_PROTOCOL_VERSION};
    use serde_json::{json, Value};
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    use super::*;

    async fn read_rpc_frame<R: tokio::io::AsyncRead + Unpin>(
        reader: &mut BufReader<R>,
    ) -> Option<Value> {
        let mut content_length: Option<usize> = None;
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line).await.ok()?;
            if n == 0 {
                return None;
            }
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if trimmed.is_empty() {
                break;
            }
            if let Some(val) = trimmed.strip_prefix("Content-Length:") {
                content_length = val.trim().parse::<usize>().ok();
            }
        }
        let len = content_length?;
        let mut buf = vec![0u8; len];
        reader.read_exact(&mut buf).await.ok()?;
        serde_json::from_slice(&buf).ok()
    }

    async fn write_rpc_frame<W: tokio::io::AsyncWrite + Unpin>(writer: &mut W, msg: &Value) {
        let body = serde_json::to_vec(msg).unwrap();
        let header = format!("Content-Length: {}\r\n\r\n", body.len());
        let _ = writer.write_all(header.as_bytes()).await;
        let _ = writer.write_all(&body).await;
        let _ = writer.flush().await;
    }

    #[tokio::test]
    async fn mock_stdio_stream_verifies_auth_models_and_structured_turn() {
        let (client_read, server_write) = tokio::io::duplex(64 * 1024);
        let (server_read, client_write) = tokio::io::duplex(64 * 1024);

        let captured = Arc::new(Mutex::new(Vec::<(String, Value)>::new()));
        let captured_srv = Arc::clone(&captured);

        let server = tokio::spawn(async move {
            let mut reader = BufReader::new(server_read);
            let mut writer = server_write;
            while let Some(msg) = read_rpc_frame(&mut reader).await {
                let id = msg.get("id").cloned();
                let method = msg
                    .get("method")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let params = msg.get("params").cloned().unwrap_or(json!({}));
                captured_srv
                    .lock()
                    .unwrap()
                    .push((method.clone(), params.clone()));

                let Some(id) = id else { continue };
                match method.as_str() {
                    "ping" => {
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "message": "pong",
                                    "timestamp": 1,
                                    "protocolVersion": SDK_PROTOCOL_VERSION
                                }
                            }),
                        )
                        .await;
                    }
                    "connect" => {
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "ok": true,
                                    "protocolVersion": SDK_PROTOCOL_VERSION,
                                    "version": "1.0.128-mock"
                                }
                            }),
                        )
                        .await;
                    }
                    "auth.getStatus" => {
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "isAuthenticated": true,
                                    "authType": "user",
                                    "login": "octocat",
                                    "statusMessage": "Signed in"
                                }
                            }),
                        )
                        .await;
                    }
                    "models.list" => {
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "models": [
                                        {
                                            "id": "auto",
                                            "name": "Auto",
                                            "capabilities": {
                                                "supports": { "vision": false, "reasoningEffort": false },
                                                "limits": { "max_context_window_tokens": 128000 }
                                            }
                                        },
                                        {
                                            "id": "claude-sonnet-4.6",
                                            "name": "Claude Sonnet 4.6",
                                            "capabilities": {
                                                "supports": { "vision": true, "reasoningEffort": true },
                                                "limits": { "max_context_window_tokens": 200000 }
                                            }
                                        }
                                    ]
                                }
                            }),
                        )
                        .await;
                    }
                    "session.create" => {
                        let sid = params
                            .get("sessionId")
                            .and_then(Value::as_str)
                            .unwrap_or("sess-1");
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "sessionId": sid
                                }
                            }),
                        )
                        .await;
                    }
                    "session.sendAndWait" => {
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "aborted": false,
                                    "messageId": "msg-1",
                                    "response": {
                                        "id": "ev-1",
                                        "timestamp": "2026-12-16T12:00:00Z",
                                        "type": "assistant.message",
                                        "data": {
                                            "messageId": "a-1",
                                            "originatingMessageId": "msg-1",
                                            "model": "claude-sonnet-4.6",
                                            "content": "{\"ok\":true}"
                                        }
                                    }
                                }
                            }),
                        )
                        .await;
                    }
                    "session.send" => {
                        let sid = params
                            .get("sessionId")
                            .and_then(Value::as_str)
                            .unwrap_or("sess-1");
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "messageId": "msg-1"
                                }
                            }),
                        )
                        .await;
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "method": "session.event",
                                "params": {
                                    "sessionId": sid,
                                    "event": {
                                        "id": "ev-1",
                                        "timestamp": "2026-12-16T12:00:00Z",
                                        "type": "assistant.message",
                                        "data": {
                                            "messageId": "a-1",
                                            "originatingMessageId": "msg-1",
                                            "model": "claude-sonnet-4.6",
                                            "content": "{\"ok\":true}"
                                        }
                                    }
                                }
                            }),
                        )
                        .await;
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "method": "session.event",
                                "params": {
                                    "sessionId": sid,
                                    "event": {
                                        "id": "ev-2",
                                        "timestamp": "2026-12-16T12:00:01Z",
                                        "type": "session.idle",
                                        "data": {}
                                    }
                                }
                            }),
                        )
                        .await;
                    }
                    "session.detach" | "session.destroy" => {
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": { "success": true }
                            }),
                        )
                        .await;
                    }
                    _ => {
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": { "success": true }
                            }),
                        )
                        .await;
                    }
                }
            }
        });

        let temp = PathBuf::from("/tmp");
        let client =
            Client::from_streams(ClientMode::Empty, client_read, client_write, temp.clone())
                .unwrap();
        client.verify_protocol_version().await.unwrap();

        let auth = auth_status_on_client(&client).await.unwrap();
        assert!(auth.logged_in);
        assert_eq!(auth.login.as_deref(), Some("octocat"));

        let models = list_models_on_client(&client).await.unwrap();
        assert_eq!(models.len(), 2);
        assert!(models[0].is_auto);
        assert_eq!(models[1].id, "claude-sonnet-4.6");

        let schema = json!({
            "type": "object",
            "required": ["ok"],
            "properties": { "ok": { "type": "boolean" } }
        });
        let req = Request {
            binary: Path::new("copilot"),
            model: "",
            system: "Strict JSON only.",
            prompt: "Return ok=true",
            schema: Some(&schema),
            timeout: Duration::from_secs(5),
            background: false,
            env_path: None,
        };
        let ans = run_on_client(&client, &req, &temp, &temp, Instant::now())
            .await
            .unwrap();
        assert_eq!(ans.text, r#"{"ok":true}"#);
        assert_eq!(ans.model, "claude-sonnet-4.6");

        // Verify wire contract sent by sokki-copilot.
        let calls = captured.lock().unwrap().clone();
        let create = calls
            .iter()
            .find(|(m, _)| m == "session.create")
            .expect("session.create sent");
        assert_eq!(create.1["systemMessage"]["mode"], "replace");
        assert_eq!(create.1["systemMessage"]["content"], "Strict JSON only.");
        assert_eq!(create.1["tools"]["availableTools"], json!([]));
        assert!(create.1.get("model").is_none());

        let send = calls
            .iter()
            .find(|(m, _)| m == "session.send" || m == "session.sendAndWait")
            .expect("session.send or session.sendAndWait sent");
        assert_eq!(send.1["responseFormat"]["type"], "json_schema");

        drop(client);
        let _ = server.await;
    }

    #[tokio::test]
    async fn mock_stdio_stream_verifies_quota_snapshot_aggregation() {
        let scenarios: Vec<Value> = vec![
            // 1. Unlimited entitlements only: not exhausted, no finite remaining %, no reset date.
            json!({
                "quotaSnapshots": {
                    "chat": {
                        "entitlementRequests": -1,
                        "isUnlimitedEntitlement": true,
                        "overage": 0.0,
                        "overageAllowedWithExhaustedQuota": false,
                        "remainingPercentage": 100.0,
                        "resetDate": "2027-02-01T00:00:00Z",
                        "usageAllowedWithExhaustedQuota": true,
                        "usedRequests": 10
                    }
                }
            }),
            // 2. Exhausted finite quota WITH overage allowed + unlimited entitlement:
            //    not marked exhausted, minimum remaining % is 0.0, reset timestamp captured.
            json!({
                "quotaSnapshots": {
                    "chat": {
                        "entitlementRequests": -1,
                        "isUnlimitedEntitlement": true,
                        "overage": 0.0,
                        "overageAllowedWithExhaustedQuota": false,
                        "remainingPercentage": 100.0,
                        "usageAllowedWithExhaustedQuota": true,
                        "usedRequests": 0
                    },
                    "completions": {
                        "entitlementRequests": 100,
                        "isUnlimitedEntitlement": false,
                        "overage": 5.0,
                        "overageAllowedWithExhaustedQuota": true,
                        "remainingPercentage": 0.0,
                        "resetDate": "2027-03-15T12:00:00Z",
                        "usageAllowedWithExhaustedQuota": false,
                        "usedRequests": 105
                    }
                }
            }),
            // 3. Exhausted finite quota WITHOUT overage + another finite quota with higher
            //    remaining % and a later reset date: exhausted = true, min remaining % = 0.0,
            //    resets_at picks the EARLIER of the two reset dates.
            json!({
                "quotaSnapshots": {
                    "fast": {
                        "entitlementRequests": 50,
                        "isUnlimitedEntitlement": false,
                        "overage": 0.0,
                        "overageAllowedWithExhaustedQuota": false,
                        "remainingPercentage": 42.5,
                        "resetDate": "2027-04-20T00:00:00Z",
                        "usageAllowedWithExhaustedQuota": false,
                        "usedRequests": 29
                    },
                    "primary": {
                        "entitlementRequests": 300,
                        "isUnlimitedEntitlement": false,
                        "overage": 0.0,
                        "overageAllowedWithExhaustedQuota": false,
                        "remainingPercentage": 0.0,
                        "resetDate": "2027-04-01T00:00:00Z",
                        "usageAllowedWithExhaustedQuota": false,
                        "usedRequests": 300
                    }
                }
            }),
        ];

        let (client_read, server_write) = tokio::io::duplex(64 * 1024);
        let (server_read, client_write) = tokio::io::duplex(64 * 1024);

        let server = tokio::spawn(async move {
            let mut reader = BufReader::new(server_read);
            let mut writer = server_write;
            let mut idx = 0usize;
            while let Some(msg) = read_rpc_frame(&mut reader).await {
                let Some(id) = msg.get("id").cloned() else {
                    continue;
                };
                let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
                match method {
                    "connect" => {
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "ok": true,
                                    "protocolVersion": SDK_PROTOCOL_VERSION,
                                    "version": "1.0.128-mock"
                                }
                            }),
                        )
                        .await;
                    }
                    "account.getQuota" => {
                        let result = scenarios
                            .get(idx)
                            .cloned()
                            .unwrap_or_else(|| json!({ "quotaSnapshots": {} }));
                        idx += 1;
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": result
                            }),
                        )
                        .await;
                    }
                    _ => {
                        write_rpc_frame(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": { "success": true }
                            }),
                        )
                        .await;
                    }
                }
            }
        });

        let temp = PathBuf::from("/tmp");
        let client =
            Client::from_streams(ClientMode::Empty, client_read, client_write, temp).unwrap();
        client.verify_protocol_version().await.unwrap();

        // Scenario 1: unlimited entitlements only.
        let q1 = quota_status_on_client(&client).await.unwrap();
        assert!(!q1.exhausted);
        assert_eq!(q1.remaining_pct, None);
        assert_eq!(q1.resets_at, None);

        // Scenario 2: exhausted quota WITH overage allowed.
        let q2 = quota_status_on_client(&client).await.unwrap();
        assert!(
            !q2.exhausted,
            "overage allowed must not mark quota exhausted"
        );
        assert_eq!(q2.remaining_pct, Some(0.0));
        assert_eq!(
            q2.resets_at,
            error::extract_reset_timestamp("2027-03-15T12:00:00Z")
        );

        // Scenario 3: exhausted quota WITHOUT overage + multiple reset dates.
        let q3 = quota_status_on_client(&client).await.unwrap();
        assert!(
            q3.exhausted,
            "exhausted quota without overage must report exhausted"
        );
        assert_eq!(q3.remaining_pct, Some(0.0));
        let earlier = error::extract_reset_timestamp("2027-04-01T00:00:00Z").unwrap();
        let later = error::extract_reset_timestamp("2027-04-20T00:00:00Z").unwrap();
        assert!(earlier < later);
        assert_eq!(q3.resets_at, Some(earlier));

        drop(client);
        let _ = server.await;
    }
}

//! The `sokki` command on the Mac and on Windows: the app owns the models
//! and the data; this binary reads its files and talks to it over the local
//! socket. It replaces the old `scripts/sokki` (bash), with the same
//! `transcribe`, `ask` and `config`.
//!
//! Windows: the app's data is in `%APPDATA%\org.sokki.app`, the app is
//! `<install>\sokki.exe` and this binary `<install>\resources\bin\sokki.exe`
//! (the installer puts both in `%LOCALAPPDATA%\Sokki`).

use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
const INSTALLED_PLIST: &str = "/Applications/Sokki.app/Contents/Info.plist";

#[cfg(target_os = "macos")]
fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(windows)]
fn home() -> PathBuf {
    meeting_core::cli_llm::home_dir()
}

/// Windows: the installed app's version, from the entry its installer
/// writes for "Installed apps" (per user, else for everyone).
#[cfg(windows)]
fn installed_version() -> Option<String> {
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Sokki";
    ["HKCU", "HKLM"].iter().find_map(|root| {
        let out = Command::new("reg")
            .args(["query", &format!("{root}\\{KEY}"), "/v", "DisplayVersion"])
            .stderr(Stdio::null())
            .output()
            .ok()?;
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .find(|l| l.trim_start().starts_with("DisplayVersion"))
            .and_then(|l| l.split_whitespace().nth(2))
            .map(str::to_string)
    })
}

/// Windows: Tauri's log folder, `%LOCALAPPDATA%\<id>\logs`.
#[cfg(windows)]
fn logs_dir() -> PathBuf {
    env_path("LOCALAPPDATA")
        .unwrap_or_else(|| home().join("AppData").join("Local"))
        .join(sokki_api::MAC_APP_ID)
        .join("logs")
}

#[cfg(target_os = "macos")]
fn installed_version() -> Option<String> {
    plist("CFBundleShortVersionString")
}

#[cfg(target_os = "macos")]
fn logs_dir() -> PathBuf {
    home().join("Library/Logs").join(app_id())
}

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

#[cfg(target_os = "macos")]
fn plist(key: &str) -> Option<String> {
    let out = Command::new("defaults")
        .args(["read", INSTALLED_PLIST, key])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}

/// The installed app's bundle id, so this works before and after an update
/// that renamed it.
#[cfg(target_os = "macos")]
fn app_id() -> String {
    plist("CFBundleIdentifier").unwrap_or_else(|| sokki_api::MAC_APP_ID.to_string())
}

/// Windows: the folder Tauri keeps the app's data in, `%APPDATA%\<id>`.
#[cfg(windows)]
fn app_folder() -> PathBuf {
    env_path("APPDATA")
        .unwrap_or_else(|| {
            meeting_core::cli_llm::home_dir()
                .join("AppData")
                .join("Roaming")
        })
        .join(sokki_api::MAC_APP_ID)
}

#[cfg(target_os = "macos")]
fn app_folder() -> PathBuf {
    home().join("Library/Application Support").join(app_id())
}

/// `~/Library/Application Support/org.sokki.app`: `SOKKI_DATA_DIR` for
/// tests, else `SOKKI_APP_DATA` (set by the hooks runner, so a hook a test
/// app runs reads that app's data), else the installed app's.
pub fn data_dir() -> PathBuf {
    env_path("SOKKI_DATA_DIR")
        .or_else(|| env_path("SOKKI_APP_DATA"))
        .unwrap_or_else(app_folder)
}

pub fn settings_file() -> PathBuf {
    env_path("SOKKI_SETTINGS").unwrap_or_else(|| data_dir().join("settings_store.json"))
}

#[cfg(target_os = "macos")]
fn app_bin() -> PathBuf {
    env_path("SOKKI_APP_BIN").unwrap_or_else(|| {
        let exe = plist("CFBundleExecutable").unwrap_or_else(|| "sokki".into());
        PathBuf::from("/Applications/Sokki.app/Contents/MacOS").join(exe)
    })
}

/// Windows: the app next to this binary's `resources\bin`, else where the
/// installer puts it.
#[cfg(windows)]
fn app_bin() -> PathBuf {
    env_path("SOKKI_APP_BIN").unwrap_or_else(|| {
        let beside = std::env::current_exe().ok().and_then(|me| {
            let install = me.parent()?.parent()?.parent()?.to_path_buf();
            Some(install.join("sokki.exe")).filter(|p| p.is_file())
        });
        beside.unwrap_or_else(|| {
            env_path("LOCALAPPDATA")
                .unwrap_or_default()
                .join("Sokki")
                .join("sokki.exe")
        })
    })
}

/// The built-in model's server inside the app.
fn llama_server() -> Result<PathBuf> {
    let bin = app_bin();
    #[cfg(target_os = "macos")]
    let p = bin
        .parent()
        .and_then(Path::parent)
        .map(|contents| contents.join("Resources/resources/llm/llama-server"));
    #[cfg(windows)]
    let p = bin.parent().map(|install| {
        install
            .join("resources")
            .join("llm")
            .join("llama-server.exe")
    });
    p.context("no Sokki app found")
}

fn settings() -> Value {
    std::fs::read_to_string(settings_file())
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|v| v["settings"].clone())
        .unwrap_or(Value::Null)
}

/// What `sokki docs` says about this Mac: settings, consents, connections.
pub fn machine() -> crate::docs::Machine {
    let data_dir = data_dir();
    let choices = std::fs::read_to_string(data_dir.join("voice-data/config.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let home = home();
    crate::docs::Machine {
        settings: settings(),
        settings_file: settings_file(),
        slack_connected: data_dir.join("slack_auth.json").exists(),
        choices,
        mcp: crate::mcp::programs(),
        hooks: crate::hooks::summary(),
        app_version: installed_version(),
        logs_dir: logs_dir(),
        data_dir,
        home,
    }
}

fn meeting_setting(s: &Value, key: &str, default: &str) -> String {
    s["meetings"][key]
        .as_str()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(default)
        .to_string()
}

/// The app's tag rules, as Sokki's settings hold them.
fn tag_rules_from_settings(s: &Value) -> meeting_core::tags::TagRules {
    let mut domain_tags = std::collections::BTreeMap::new();
    if let Some(map) = s["meetings"]["domain_tags"].as_object() {
        for (d, v) in map {
            let tags: Vec<String> = v
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|t| t.as_str().map(str::to_string))
                .collect();
            if let Some(d) = meeting_core::tags::normalize_domain(d) {
                domain_tags.insert(d, meeting_core::tags::normalize_tags(&tags));
            }
        }
    }
    meeting_core::tags::TagRules {
        internal_domains: internal_domains_from_settings(s),
        domain_tags,
    }
}

fn internal_domains_from_settings(s: &Value) -> Vec<String> {
    let mut accounts = Vec::new();
    if let Some(a) = s["meetings"]["gmail_address"].as_str() {
        accounts.push(a.to_string());
    }
    if let Some(arr) = s["meetings"]["google_calendars"].as_array() {
        for v in arr {
            if let Some(a) = v.as_str() {
                accounts.push(a.to_string());
            }
        }
    }
    let configured: Vec<String> = s["meetings"]["internal_domains"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    meeting_core::tags::derive_internal_domains(&accounts, &configured)
}

pub fn memory_env() -> Result<crate::memory::Env> {
    let data = data_dir();
    let s = settings();
    Ok(crate::memory::Env {
        paths: sokki_index::Paths {
            index: env_path("SOKKI_INDEX").unwrap_or_else(|| data.join("index.sqlite")),
            meetings_dir: data.join("meetings"),
            history_db: Some(data.join("history.db")),
            user_name: meeting_setting(&s, "user_name", "Ich"),
            voice_profiles: Some(data.join("voice-profiles.json")),
            tag_rules: tag_rules_from_settings(&s),
        },
        audit_log: data.join("agent-access.log"),
    })
}

fn meetings_index() -> PathBuf {
    env_path("SOKKI_MEETINGS_INDEX").unwrap_or_else(|| data_dir().join("meetings/index.json"))
}

/// A meeting records or is being processed. Then a transcription or a
/// question to the model waits: on 2026-11-24 eight transcriptions started
/// from another session ran during a call, and the call audio went dead for
/// the rest of the meeting.
pub fn meeting_busy() -> bool {
    let Ok(text) = std::fs::read_to_string(meetings_index()) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    let list = v
        .as_array()
        .cloned()
        .or_else(|| v["meetings"].as_array().cloned())
        .unwrap_or_default();
    list.iter().any(|m| {
        matches!(
            m["status"]["kind"].as_str().or(m["status"].as_str()),
            Some("recording" | "processing")
        )
    })
}

pub fn wait_for_meeting() {
    if !meeting_busy() {
        return;
    }
    eprintln!("sokki: Sokki is recording or processing a meeting; waiting until it is done…");
    let every = std::env::var("SOKKI_WAIT_EVERY_S")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(10u64);
    let began = Instant::now();
    while meeting_busy() {
        std::thread::sleep(Duration::from_secs(every));
    }
    eprintln!(
        "sokki: the meeting is done after {} s; going on.",
        began.elapsed().as_secs()
    );
}

/// Any audio or video file to text with Sokki's speech model: ffmpeg to a
/// 16 kHz mono WAV, then the installed app's headless `--transcribe-file`.
pub fn transcribe(file: &str, json: bool) -> Result<()> {
    if !Path::new(file).is_file() {
        bail!("no such file: {file}");
    }
    let bin = app_bin();
    if !bin.is_file() {
        bail!("Sokki is not installed at {}", bin.display());
    }
    #[cfg(target_os = "macos")]
    let (ffmpeg, get) = (
        which("ffmpeg").unwrap_or_else(|| PathBuf::from("/opt/homebrew/bin/ffmpeg")),
        "brew install ffmpeg",
    );
    #[cfg(windows)]
    let (ffmpeg, get) = (
        which("ffmpeg.exe").unwrap_or_default(),
        "winget install Gyan.FFmpeg",
    );
    if !ffmpeg.is_file() {
        bail!("needs ffmpeg: {get}");
    }
    let tmp = std::env::temp_dir().join(format!("sokki-transcribe-{}", std::process::id()));
    std::fs::create_dir_all(&tmp)?;
    let wav = tmp.join("audio.wav");
    let result = (|| -> Result<()> {
        let st = Command::new(&ffmpeg)
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-i", file])
            .args(["-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le"])
            .arg(&wav)
            .status()
            .context("running ffmpeg")?;
        if !st.success() {
            bail!("could not read audio from {file}");
        }
        wait_for_meeting();
        let out = Command::new(&bin)
            .arg("--transcribe-file")
            .arg(&wav)
            .arg("--json")
            .stdin(Stdio::null())
            .output()
            .context("running Sokki")?;
        if !out.status.success() {
            let log = String::from_utf8_lossy(&out.stderr);
            let tail: Vec<&str> = log.lines().rev().take(3).collect();
            for l in tail.iter().rev() {
                eprintln!("{l}");
            }
            bail!("transcription failed");
        }
        let text = String::from_utf8_lossy(&out.stdout);
        if json {
            println!("{}", text.trim());
        } else {
            let v: Value =
                serde_json::from_str(text.trim()).context("unreadable answer from Sokki")?;
            println!("{}", v["text"].as_str().unwrap_or_default());
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

fn which(cmd: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| {
        std::env::split_paths(&p)
            .map(|d| d.join(cmd))
            .find(|f| f.is_file())
    })
}

/// Asks the language model Sokki uses for summaries: Ollama's /api/chat
/// (thinking off unless `think`, the model's own temperature), or
/// /chat/completions for a base URL ending in /v1. The prompt is the
/// arguments, with stdin appended after a blank line.
pub fn ask(words: &[&str], think: bool) -> Result<()> {
    let mut prompt = words.join(" ");
    if !std::io::stdin().is_terminal() {
        let mut input = String::new();
        std::io::stdin().read_to_string(&mut input)?;
        if !input.trim().is_empty() {
            prompt = if prompt.is_empty() {
                input
            } else {
                format!("{prompt}\n\n{input}")
            };
        }
    }
    if prompt.trim().is_empty() {
        bail!("usage: sokki ask PROMPT   (or pipe text in)");
    }
    let s = settings();
    let base = meeting_setting(&s, "llm_base_url", "http://localhost:11434");
    let base = base.trim_end_matches('/').to_string();
    let chosen = std::env::var("SOKKI_MODEL")
        .ok()
        .filter(|m| !m.trim().is_empty());
    let model = chosen
        .clone()
        .unwrap_or_else(|| meeting_setting(&s, "llm_model", "qwen3.5:9b"));
    wait_for_meeting();
    let messages = serde_json::json!([{ "role": "user", "content": prompt }]);
    // The built-in model (the default since 0.2) runs in llama-server from
    // the app bundle for this one answer and stops with this process. An
    // Ollama model named in SOKKI_MODEL still goes to Ollama.
    let provider = meeting_setting(&s, "llm_provider", sokki_engine::llm::DEFAULT_PROVIDER);
    let builtin = (provider == sokki_engine::llm::BUILTIN && chosen.is_none())
        .then(open_builtin)
        .transpose()?;
    let (url, body, key) = if let Some(llm) = &builtin {
        let cfg = llm.config();
        (
            format!("{}/chat/completions", cfg.base_url),
            serde_json::json!({ "model": cfg.model, "messages": messages, "stream": false }),
            cfg.api_key,
        )
    } else if base.ends_with("/v1") {
        (
            format!("{base}/chat/completions"),
            serde_json::json!({ "model": model, "messages": messages, "stream": false }),
            None,
        )
    } else {
        (
            format!("{base}/api/chat"),
            serde_json::json!({ "model": model, "messages": messages, "stream": false, "think": think }),
            None,
        )
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(600)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut req = agent.post(&url).header("Content-Type", "application/json");
    if let Some(key) = &key {
        req = req.header("Authorization", format!("Bearer {key}"));
    }
    let mut resp = req.send(body.to_string()).with_context(|| {
        if builtin.is_some() {
            "the built-in language model stopped".to_string()
        } else {
            format!("no language model at {base}. Is Ollama running?")
        }
    })?;
    let status = resp.status();
    let text = resp.body_mut().read_to_string()?;
    let data: Value =
        serde_json::from_str(&text).with_context(|| format!("unreadable answer from {url}"))?;
    if !status.is_success() {
        let why = data["error"]
            .as_str()
            .map(str::to_string)
            .or_else(|| data["error"]["message"].as_str().map(str::to_string))
            .unwrap_or_else(|| status.to_string());
        bail!("{why}");
    }
    let answer = data["choices"][0]["message"]["content"]
        .as_str()
        .or_else(|| data["message"]["content"].as_str())
        .unwrap_or_default();
    println!("{}", answer.trim());
    Ok(())
}

/// Starts the built-in model (Gemma 4 E4B in the app's llama-server, model
/// files where the app downloaded them). It stops when the returned value
/// drops, so no model is left holding memory after `ask`.
fn open_builtin() -> Result<sokki_engine::llm::Llm> {
    use sokki_engine::llm;
    llm::set_builtin_paths(llm::BuiltinPaths {
        server: Some(llama_server()?),
        models_dir: Some(data_dir().join("meeting-models")),
    });
    if !llm::model_present(&llm::BUILTIN_MODEL) {
        bail!(
            "the built-in language model isn't downloaded yet: Sokki › Models › Language model \
             (or set SOKKI_MODEL to an Ollama model)"
        );
    }
    let settings = llm::LlmSettings {
        provider: llm::BUILTIN.into(),
        ..Default::default()
    };
    llm::open(&settings, "")
}

fn secret(key: &str) -> bool {
    let k = key.to_lowercase();
    ["key", "token", "secret", "password"]
        .iter()
        .any(|w| k.contains(w))
}

fn shown(key: &str, v: &Value) -> String {
    let empty = v.is_null()
        || v.as_str() == Some("")
        || v.as_object().is_some_and(|o| o.is_empty())
        || v.as_array().is_some_and(|a| a.is_empty());
    if secret(key) && !empty {
        return "\"(hidden)\"".into();
    }
    v.to_string()
}

fn flat(prefix: &str, v: &Value, out: &mut Vec<(String, Value)>) {
    match v.as_object() {
        Some(o) if !o.is_empty() && !secret(prefix) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort();
            for k in keys {
                let key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flat(&key, &o[k], out);
            }
        }
        _ => out.push((prefix.to_string(), v.clone())),
    }
}

fn kind(v: &Value) -> &'static str {
    match v {
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "text",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
        Value::Null => "empty",
    }
}

/// `sokki config [KEY [VALUE]]`: every setting, one, or a change. Only
/// keys that exist, with the type they have; keys, tokens and passwords
/// never print. The running app applies a change within a second
/// (`src-tauri/src/config_watch.rs`).
pub fn config(args: &[&str]) -> Result<()> {
    if args.len() > 2 {
        bail!("usage: sokki config [KEY [VALUE]]");
    }
    let path = settings_file();
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("no settings yet at {} (start Sokki once)", path.display()))?;
    let mut store: Value = serde_json::from_str(&text).context("the settings file is not JSON")?;
    if !store["settings"].is_object() {
        bail!("the settings file has no settings");
    }
    let mut all = Vec::new();
    flat("", &store["settings"], &mut all);
    let Some(key) = args.first() else {
        for (k, v) in &all {
            println!("{k} = {}", shown(k, v));
        }
        return Ok(());
    };
    let parts: Vec<&str> = key.split('.').collect();
    let mut node = &mut store["settings"];
    for p in &parts[..parts.len() - 1] {
        node = node
            .get_mut(*p)
            .filter(|n| n.is_object())
            .with_context(|| missing(key, &all))?;
    }
    let last = parts[parts.len() - 1];
    let parent = node.as_object_mut().with_context(|| missing(key, &all))?;
    let old = parent
        .get(last)
        .cloned()
        .with_context(|| missing(key, &all))?;
    let Some(raw) = args.get(1) else {
        println!("{}", shown(key, &old));
        return Ok(());
    };
    let mut value: Value =
        serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_string()));
    if !old.is_null() && kind(&old) != kind(&value) {
        if kind(&old) == "text" && !value.is_object() && !value.is_array() {
            value = Value::String(raw.to_string());
        } else {
            bail!("{key} takes {}, not {raw:?}", kind(&old));
        }
    }
    if old.is_i64() || old.is_u64() {
        if let Some(f) = value.as_f64().filter(|_| value.is_f64()) {
            if f.fract() != 0.0 {
                bail!("{key} takes a whole number, not {raw:?}");
            }
            value = Value::from(f as i64);
        }
        if old.is_u64() && value.as_i64().is_some_and(|n| n < 0) {
            bail!("{key} takes a non-negative whole number, not {raw:?}");
        }
    }
    parent.insert(last.to_string(), value.clone());
    let tmp = path.with_file_name(format!(".settings-{}", std::process::id()));
    std::fs::write(&tmp, serde_json::to_string_pretty(&store)?)?;
    std::fs::rename(&tmp, &path)?;
    println!("{key} = {}  (was {})", shown(key, &value), shown(key, &old));
    Ok(())
}

/// Who changes the prompt from here: `SOKKI_BY`, else "Claude" inside a
/// Claude Code session (it sets `CLAUDECODE`), else "Terminal".
fn prompt_by() -> String {
    if let Some(by) = std::env::var("SOKKI_BY")
        .ok()
        .filter(|b| !b.trim().is_empty())
    {
        return by.trim().to_string();
    }
    if std::env::var_os("CLAUDECODE").is_some() {
        return "Claude".into();
    }
    "Terminal".into()
}

/// A prompt the person can replace from the command line, stored in the
/// meetings settings as `<key>`, `<key>_by` and `<key>_at_ms`.
pub struct OwnPrompt {
    /// The name in `sokki prompt` ("coach", "coach-week", "tasks").
    pub id: &'static str,
    /// What it is, for `sokki prompt list` and the app.
    pub title: &'static str,
    /// The settings key in `meetings` ("coach_profile_prompt").
    pub key: &'static str,
    /// What the prompt is for ("Coach prompt"), for messages.
    pub name: &'static str,
    /// Sokki's text for the app language ("de", "en", …), used while the
    /// key is empty.
    pub default: fn(&str) -> &'static str,
    /// What happens after a change, for the message.
    pub next: &'static str,
    /// The whole prompt as the model gets it, Sokki's fixed frame included
    /// (`get --full`), from the text and the meetings settings.
    pub full: fn(&str, &serde_json::Map<String, Value>) -> String,
}

/// The prompt of the coach's page "Who you are" (every four weeks).
pub const COACH_PROMPT: OwnPrompt = OwnPrompt {
    id: "coach",
    title: "Coach: Who you are",
    key: "coach_profile_prompt",
    name: "Coach prompt \"Who you are\"",
    default: |_| sokki_engine::profile::DEFAULT_PROMPT,
    next:
        "The next page uses it; \"Neu schreiben\" or `sokki coach profile --again` writes one now.",
    full: |text, _| {
        format!(
            "{}\n\n[Sokki adds your last 20 meetings and the vocabulary numbers here.]",
            text.trim_end()
        )
    },
};

/// The prompt of the coach's page "This week" (every Monday).
pub const COACH_WEEK_PROMPT: OwnPrompt = OwnPrompt {
    id: "coach-week",
    title: "Coach: This week",
    key: "coach_week_prompt",
    name: "Coach prompt \"This week\"",
    default: |_| sokki_engine::profile::DEFAULT_WEEK_PROMPT,
    next: "The next page uses it; \"Neu schreiben\" or `sokki coach profile --week --again` writes one now.",
    full: |text, _| {
        format!(
            "{}\n\n[Sokki adds the last seven days' meetings and their numbers against the usual here.]",
            text.trim_end()
        )
    },
};

/// The prompt of "Aufgaben abarbeiten lassen" (Workflows): a template with
/// `{{ich}} {{titel}} {{zeit}} {{teilnehmer}} {{aufgaben}} {{notiz}}`
/// (`sokki_engine::workflows::tasks`).
pub const TASKS_PROMPT: OwnPrompt = OwnPrompt {
    id: "tasks",
    title: "Workflow: get my tasks done",
    key: "tasks_prompt",
    name: "Tasks prompt",
    default: sokki_engine::workflows::tasks::default_prompt,
    next: "The next meeting's tasks use it.",
    full: |text, m| {
        use sokki_engine::workflows::tasks;
        let flags = |kind, key: &str| {
            m.get(key)
                .and_then(Value::as_str)
                .filter(|f| !f.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    meeting_core::cli_llm::default_agent_flags(kind, &tasks::READ_COMMANDS)
                })
        };
        // `--model` only when Sokki names one (Codex runs its own default).
        let model = |kind| {
            let m = sokki_engine::llm::default_cli_model(kind);
            if m.is_empty() {
                String::new()
            } else {
                format!(" --model {m}")
            }
        };
        format!(
            "{}\n\n[Sokki fills in the variables: {}. Then it adds the answer format, as the system prompt:]\n\n{}\n\n[In the meeting's folder, with the person's own subscription:]\nclaude -p{} {} < prompt\ncodex exec{} {} - < prompt\ncopilot (SDK: copilot --server --stdio{}) [Sokki policy: {}]",
            text.trim_end(),
            tasks::VARIABLES
                .iter()
                .map(|(de, en)| format!("{{{{{de}}}}}/{{{{{en}}}}}"))
                .collect::<Vec<_>>()
                .join(" "),
            tasks::answer_format(),
            model(meeting_core::cli_llm::CliKind::Claude),
            flags(meeting_core::cli_llm::CliKind::Claude, "tasks_flags_claude"),
            model(meeting_core::cli_llm::CliKind::Codex),
            flags(meeting_core::cli_llm::CliKind::Codex, "tasks_flags_codex"),
            model(meeting_core::cli_llm::CliKind::Copilot),
            flags(meeting_core::cli_llm::CliKind::Copilot, "tasks_flags_copilot"),
        )
    },
};

/// The prompt for meeting notes (Sokki's: `meeting_core::summary::DEFAULT_PROMPT`).
pub const SUMMARY_PROMPT: OwnPrompt = OwnPrompt {
    id: "summary",
    title: "Meeting notes",
    key: "summary_prompt",
    name: "Summary prompt",
    default: |_| meeting_core::summary::DEFAULT_PROMPT,
    next: "The next summary uses it.",
    full: |text, _| {
        let own = if text.trim() == meeting_core::summary::DEFAULT_PROMPT.trim() {
            ""
        } else {
            text
        };
        format!(
            "{}\n\n[Sokki fills in the speakers and your dictionary, adds one more rule for the built-in Gemma; the transcript follows as the next message.]",
            meeting_core::summary::full_prompt(own, meeting_core::lang::Language::German)
        )
    },
};

/// Every prompt the person can replace, in one place: `sokki prompt list`
/// and the app's hints read this table.
pub const PROMPTS: [&OwnPrompt; 4] = [
    &SUMMARY_PROMPT,
    &COACH_PROMPT,
    &COACH_WEEK_PROMPT,
    &TASKS_PROMPT,
];

/// The prompt called `name` in `sokki prompt`.
pub fn find_prompt(name: &str) -> Result<&'static OwnPrompt> {
    PROMPTS
        .iter()
        .copied()
        .find(|p| p.id == name)
        .with_context(|| {
            format!(
                "no prompt \"{name}\"; there are: {}",
                PROMPTS.iter().map(|p| p.id).collect::<Vec<_>>().join(", ")
            )
        })
}

/// The app's language ("de", "en", …) from its settings.
fn app_language(settings: &Value) -> String {
    settings["app_language"].as_str().unwrap_or("").to_string()
}

/// `sokki prompt list [--json]`: every prompt, whose text it is, who
/// changed it last and when.
pub fn prompt_list(json: bool) -> Result<()> {
    let store = settings();
    let m = store["meetings"].as_object().cloned().unwrap_or_default();
    let field = |p: &OwnPrompt, suffix: &str| m.get(&format!("{}{suffix}", p.key)).cloned();
    let rows: Vec<(&OwnPrompt, bool, String, i64)> = PROMPTS
        .iter()
        .map(|p| {
            let own = field(p, "")
                .and_then(|v| v.as_str().map(|s| !s.trim().is_empty()))
                .unwrap_or(false);
            let by = field(p, "_by")
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            let at = field(p, "_at_ms").and_then(|v| v.as_i64()).unwrap_or(0);
            (*p, own, by, at)
        })
        .collect();
    if json {
        let v: Vec<Value> = rows
            .iter()
            .map(|(p, own, by, at)| {
                serde_json::json!({"name": p.id, "title": p.title, "own": own, "by": by, "at_ms": at, "editable": true})
            })
            .collect();
        println!("{}", Value::Array(v));
        return Ok(());
    }
    for (p, own, by, at) in rows {
        let when = chrono::DateTime::from_timestamp_millis(at)
            .filter(|_| at > 0)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        let by = if by == "app" { "Sokki".to_string() } else { by };
        println!(
            "{:<10} {:<6} {:<10} {:<16} {}",
            p.id,
            if own { "own" } else { "sokki" },
            by,
            when,
            p.title
        );
    }
    Ok(())
}

/// `sokki prompt get|set|reset NAME` and `sokki coach prompt …`: shows the
/// prompt (the person's own, else Sokki's), replaces it with what comes in
/// on stdin, or goes back to Sokki's. Writes the key with who and when, in
/// the settings file the app watches; the line under the prompt in the app
/// shows who.
pub fn own_prompt(p: &OwnPrompt, set: bool, reset: bool, json: bool, full: bool) -> Result<()> {
    use std::io::{IsTerminal, Read};
    let path = settings_file();
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("no settings yet at {} (start Sokki once)", path.display()))?;
    let mut store: Value = serde_json::from_str(&text).context("the settings file is not JSON")?;
    let default = (p.default)(&app_language(&store["settings"]));
    let m = store["settings"]["meetings"]
        .as_object_mut()
        .context("the settings file has no meetings settings")?;
    if set || reset {
        let new = if reset {
            String::new()
        } else {
            if std::io::stdin().is_terminal() {
                bail!(
                    "give the prompt on stdin: sokki prompt set {} < prompt.md",
                    p.id
                );
            }
            let mut t = String::new();
            std::io::stdin().read_to_string(&mut t)?;
            if t.trim().is_empty() {
                bail!(
                    "the prompt on stdin is empty (sokki prompt reset {} goes back to Sokki's)",
                    p.id
                );
            }
            // Sokki's own text, unchanged, is no prompt of one's own.
            if t.trim() == default.trim() {
                String::new()
            } else {
                // Without the line break `echo` or an editor leaves at the end.
                t.trim_end().to_string()
            }
        };
        let by = prompt_by();
        m.insert(p.key.into(), Value::String(new.clone()));
        m.insert(format!("{}_by", p.key), Value::String(by.clone()));
        m.insert(
            format!("{}_at_ms", p.key),
            Value::from(chrono::Utc::now().timestamp_millis()),
        );
        let tmp = path.with_file_name(format!(".settings-{}", std::process::id()));
        std::fs::write(&tmp, serde_json::to_string_pretty(&store)?)?;
        std::fs::rename(&tmp, &path)?;
        if new.is_empty() {
            eprintln!("{}: back to Sokki's (by {by}). {}", p.name, p.next);
        } else {
            eprintln!(
                "{}: replaced, {} characters (by {by}). {}",
                p.name,
                new.chars().count(),
                p.next
            );
        }
        return Ok(());
    }
    let own = m
        .get(p.key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let by = m
        .get(&format!("{}_by", p.key))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let at = m
        .get(&format!("{}_at_ms", p.key))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let is_own = !own.trim().is_empty();
    let prompt = if is_own { own } else { default.to_string() };
    let prompt = if full { (p.full)(&prompt, m) } else { prompt };
    if json {
        println!(
            "{}",
            serde_json::json!({"name": p.id, "prompt": prompt, "own": is_own, "by": by, "at_ms": at, "default": default})
        );
        return Ok(());
    }
    println!("{}", prompt.trim_end());
    let when = chrono::DateTime::from_timestamp_millis(at).map(|d| {
        d.with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M")
            .to_string()
    });
    let changed = match (by.as_str(), when) {
        ("", _) | (_, None) => String::new(),
        ("app", Some(w)) => format!(", last changed in Sokki, {w}"),
        (b, Some(w)) => format!(", last changed by {b}, {w}"),
    };
    if std::io::stdout().is_terminal() || std::io::stderr().is_terminal() {
        eprintln!(
            "\n({}{changed}. Replace: sokki prompt set {} < FILE · back to Sokki's: sokki prompt reset {})",
            if is_own {
                "your own prompt"
            } else {
                "Sokki's prompt"
            },
            p.id,
            p.id
        );
    }
    Ok(())
}

/// What "Aufgaben abarbeiten lassen" runs with, from the app's settings:
/// the prompt template (the person's own, else Sokki's for the app
/// language) and the agent's flags (empty: Sokki's).
pub fn tasks_setup(kind: meeting_core::cli_llm::CliKind) -> (String, String) {
    let s = settings();
    let own = s["meetings"]["tasks_prompt"].as_str().unwrap_or("");
    let template = if own.trim().is_empty() {
        sokki_engine::workflows::tasks::default_prompt(&app_language(&s)).to_string()
    } else {
        own.to_string()
    };
    let key = match kind {
        meeting_core::cli_llm::CliKind::Codex => "tasks_flags_codex",
        meeting_core::cli_llm::CliKind::Copilot => "tasks_flags_copilot",
        _ => "tasks_flags_claude",
    };
    let flags = s["meetings"][key].as_str().unwrap_or("").to_string();
    (template, flags)
}

fn missing(key: &str, all: &[(String, Value)]) -> String {
    let last = key.rsplit('.').next().unwrap_or(key);
    // Keys that contain the typed name, or start like it (a typo near the end).
    let close = |k: &str| {
        let tail = k.rsplit('.').next().unwrap_or(k);
        let common = tail
            .chars()
            .zip(last.chars())
            .take_while(|(a, b)| a == b)
            .count();
        k.contains(last) || common >= 5.min(last.chars().count())
    };
    let near: Vec<&str> = all
        .iter()
        .map(|(k, _)| k.as_str())
        .filter(|k| close(k))
        .take(8)
        .collect();
    let hint = if near.is_empty() {
        String::new()
    } else {
        format!("; did you mean: {}", near.join(", "))
    };
    format!("no setting {key}{hint}. `sokki config` lists them all.")
}

/// Opens a meeting's note in the default Markdown app.
pub fn open_path(path: &str) -> Result<()> {
    #[cfg(windows)]
    let mut open = {
        // Explorer opens a file with the app Windows has for its type.
        let mut c = Command::new("explorer.exe");
        c.arg(Path::new(path));
        c
    };
    #[cfg(target_os = "macos")]
    let mut open = {
        let mut c = Command::new("open");
        c.arg(path);
        c
    };
    open.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("opening the note")?;
    Ok(())
}

//! The Workflows page (card workflows-page, design E2, Robin 2026-12-02):
//! everything Sokki does by itself, the person's own hooks among it, what
//! waits for their approval, and "Neuer Workflow" by chat.
//!
//! The built-in steps (notes by mail, the Slack huddle, the chat notice)
//! are meeting settings; the page switches them through the same
//! `set_meeting_settings` as Settings › Meetings, so both always agree.
//! Everything else is a hook (`sokki_engine::workflows`, HOOKS.md). Every
//! command here runs off the main thread.

use serde::{Deserialize, Serialize};
use sokki_engine::hooks::{self, tools};
use sokki_engine::workflows::{self, chat, tasks};
use specta::Type;
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Manager};

use meeting_core::cli_llm::CliKind;

/// One of the person's hooks, as a row.
#[derive(Debug, Clone, Serialize, Type)]
pub struct HookRow {
    pub name: String,
    /// The event ("meeting.note_ready", "schedule", …).
    pub on: String,
    pub cron: Option<String>,
    /// `calendar.upcoming`: how many seconds before the meeting it runs.
    pub before_s: Option<u32>,
    pub run: String,
    pub enabled: bool,
    /// The last run: "ok", "failed", "timeout", "error", "running".
    pub last_status: Option<String>,
    /// When it started, Unix ms.
    pub last_at: Option<f64>,
    /// Its entry as it stands in hooks.toml (`[[hook]]` and its lines),
    /// shown under its gear.
    pub toml: String,
    /// The last run's log file, for "Protokoll".
    pub last_log: Option<String>,
}

/// What "Aufgaben abarbeiten lassen" runs with when the person changed
/// nothing: shown under its gear, and what "Sokkis … wiederherstellen"
/// goes back to. The person's own are `meetings.tasks_prompt` and
/// `meetings.tasks_flags_*`.
#[derive(Debug, Clone, Serialize, Type)]
pub struct TasksDefaults {
    /// Sokki's prompt for the app language.
    pub prompt: String,
    pub flags_claude: String,
    pub flags_codex: String,
    pub flags_copilot: String,
    /// The model each agent runs with ("sonnet", "" = the CLI's own).
    pub model_claude: String,
    pub model_codex: String,
    pub model_copilot: String,
}

/// "Aufgaben abarbeiten lassen".
#[derive(Debug, Clone, Serialize, Type)]
pub struct TasksRow {
    pub on: bool,
    /// "claude", "codex", or "copilot".
    pub agent: String,
    pub last_status: Option<String>,
    pub last_at: Option<f64>,
}

/// An agent that can run workflows.
#[derive(Debug, Clone, Serialize, Type)]
pub struct AgentChoice {
    /// "claude", "codex", or "copilot".
    pub id: String,
    pub label: String,
    pub installed: bool,
}

/// One thing the agent prepared that waits for the person.
#[derive(Debug, Clone, Serialize, Type)]
pub struct WaitingItem {
    pub meeting_id: String,
    pub meeting_title: String,
    pub item_id: String,
    /// "mail", "file" or "note".
    pub kind: String,
    pub task: String,
    pub title: String,
    pub summary: String,
    pub to: Vec<String>,
    pub subject: String,
    pub body: String,
    /// A file item's full path.
    pub file_path: Option<String>,
    pub agent: String,
    /// When the agent finished, RFC 3339.
    pub at: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct WorkflowsView {
    pub tasks: TasksRow,
    /// The person's own hooks, in file order, without Sokki's own.
    pub hooks: Vec<HookRow>,
    /// hooks.toml can't be read: why. Nothing runs until it's fixed.
    pub hooks_error: Option<String>,
    pub hooks_file: String,
    pub waiting: Vec<WaitingItem>,
    pub agents: Vec<AgentChoice>,
    pub slack_available: bool,
    pub slack_connected: bool,
    /// The Gmail address notes go out from; null: Apple Mail.
    pub gmail: Option<String>,
    pub tasks_defaults: TasksDefaults,
    /// `sokki` inside the app, for the prompt the person copies into their
    /// AI tool (it may not be on their PATH).
    pub sokki_bin: Option<String>,
}

fn paths(app: &AppHandle) -> hooks::Paths {
    hooks::Paths {
        config_dir: hooks::default_config_dir(),
        state_dir: crate::hooks::state_dir(app).unwrap_or_else(|| PathBuf::from("/nonexistent")),
    }
}

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    crate::portable::app_data_dir(app).map_err(|e| e.to_string())
}

fn agent_id(kind: CliKind) -> &'static str {
    match kind {
        CliKind::Codex => "codex",
        CliKind::Copilot => "copilot",
        _ => "claude",
    }
}

fn kind_of(id: &str) -> Result<CliKind, String> {
    match id {
        "claude" => Ok(CliKind::Claude),
        "codex" => Ok(CliKind::Codex),
        "copilot" => Ok(CliKind::Copilot),
        other => Err(format!("unknown agent {other:?}")),
    }
}

/// The agent the person uses: the CLI picked as language model if it is
/// one, else the first installed.
fn preferred_agent(app: &AppHandle) -> CliKind {
    let provider = crate::settings::get_settings(app).meetings.llm_provider;
    match sokki_engine::llm::cli_kind(&provider) {
        Some(CliKind::Codex) => CliKind::Codex,
        Some(CliKind::Copilot) => CliKind::Copilot,
        Some(CliKind::Claude) => CliKind::Claude,
        _ => [CliKind::Claude, CliKind::Codex, CliKind::Copilot]
            .into_iter()
            .find(|&k| sokki_engine::llm::find_cli(k, "").is_some())
            .unwrap_or(CliKind::Claude),
    }
}

fn agents() -> Vec<AgentChoice> {
    [CliKind::Claude, CliKind::Codex, CliKind::Copilot]
        .into_iter()
        .map(|k| AgentChoice {
            id: agent_id(k).into(),
            label: k.label().into(),
            installed: sokki_engine::llm::find_cli(k, "").is_some(),
        })
        .collect()
}

fn waiting(data: &std::path::Path) -> Vec<WaitingItem> {
    let mut out = Vec::new();
    for p in tasks::all(data) {
        for i in p
            .items
            .iter()
            .filter(|i| i.status == tasks::Status::Waiting)
        {
            let file_path = (i.kind == tasks::Kind::File)
                .then(|| tasks::file_path(data, &p.meeting_id, i).ok())
                .flatten()
                .map(|f| f.to_string_lossy().into_owned());
            out.push(WaitingItem {
                meeting_id: p.meeting_id.clone(),
                meeting_title: p.title.clone(),
                item_id: i.id.clone(),
                kind: serde_json::to_value(i.kind)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_default(),
                task: i.task.clone(),
                title: i.title.clone(),
                summary: i.summary.clone(),
                to: i.to.clone(),
                subject: i.subject.clone(),
                body: i.body.clone(),
                file_path,
                agent: p.agent.clone(),
                at: p.at.clone(),
            });
        }
    }
    out
}

fn view(app: &AppHandle) -> Result<WorkflowsView, String> {
    let paths = paths(app);
    let data = data_dir(app)?;
    let (rows, hooks_error) = match tools::list(&paths) {
        Ok((_, infos)) => (infos, None),
        Err(e) => (Vec::new(), Some(format!("{e:#}"))),
    };
    let mut tasks_row = TasksRow {
        on: false,
        agent: agent_id(preferred_agent(app)).into(),
        last_status: None,
        last_at: None,
    };
    let mut hooks_out = Vec::new();
    let mut entries = workflows::entries(&paths.config_dir);
    for info in rows {
        let last_status = info.last.as_ref().map(|r| r.status.clone());
        let last_at = info.last.as_ref().map(|r| r.started_ms as f64);
        if info.hook.name == workflows::TASKS_HOOK {
            tasks_row = TasksRow {
                on: info.hook.enabled,
                agent: agent_id(workflows::tasks_agent(&info.hook.run)).into(),
                last_status,
                last_at,
            };
            continue;
        }
        hooks_out.push(HookRow {
            name: info.hook.name.clone(),
            on: info.hook.on.clone(),
            cron: info.hook.cron.as_ref().map(|c| c.text.clone()),
            before_s: info.hook.before.map(|d| d.as_secs() as u32),
            run: info.hook.run.clone(),
            enabled: info.hook.enabled,
            last_status,
            last_at,
            toml: entries.remove(&info.hook.name).unwrap_or_default(),
            last_log: info.last.as_ref().and_then(|r| r.log_path.clone()),
        });
    }
    #[cfg(meetings)]
    let gmail = crate::meeting::gmail_account::connected(app);
    #[cfg(not(meetings))]
    let gmail = None;
    let slack = crate::meeting::slack::status(app);
    let lang = crate::settings::get_settings(app).app_language;
    let tasks_defaults = TasksDefaults {
        prompt: tasks::default_prompt(&lang).to_string(),
        flags_claude: meeting_core::cli_llm::default_agent_flags(
            CliKind::Claude,
            &tasks::READ_COMMANDS,
        ),
        flags_codex: meeting_core::cli_llm::default_agent_flags(
            CliKind::Codex,
            &tasks::READ_COMMANDS,
        ),
        flags_copilot: meeting_core::cli_llm::default_agent_flags(
            CliKind::Copilot,
            &tasks::READ_COMMANDS,
        ),
        model_claude: sokki_engine::llm::default_cli_model(CliKind::Claude).to_string(),
        model_codex: sokki_engine::llm::default_cli_model(CliKind::Codex).to_string(),
        model_copilot: sokki_engine::llm::default_cli_model(CliKind::Copilot).to_string(),
    };
    Ok(WorkflowsView {
        tasks: tasks_row,
        hooks: hooks_out,
        hooks_error,
        hooks_file: paths.config_file().to_string_lossy().into_owned(),
        waiting: waiting(&data),
        agents: agents(),
        slack_available: slack.available,
        slack_connected: slack.connected,
        gmail,
        tasks_defaults,
        sokki_bin: sokki_bin(app).map(|b| b.to_string_lossy().into_owned()),
    })
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

/// Everything the page shows.
#[tauri::command]
#[specta::specta]
pub async fn workflows_view(app: AppHandle) -> Result<WorkflowsView, String> {
    blocking(move || view(&app)).await
}

/// Switches one of the person's hooks on or off in hooks.toml.
#[tauri::command]
#[specta::specta]
pub async fn workflows_set_hook(
    app: AppHandle,
    name: String,
    on: bool,
) -> Result<WorkflowsView, String> {
    blocking(move || {
        workflows::set_enabled(&hooks::default_config_dir(), &name, on)
            .map_err(|e| format!("{e:#}"))?;
        log::info!("Workflows: hook {name} {}", if on { "on" } else { "off" });
        view(&app)
    })
    .await
}

/// Opens the last run's log of hook `name` ("Protokoll" under its gear).
#[tauri::command]
#[specta::specta]
pub async fn workflows_open_log(app: AppHandle, name: String) -> Result<(), String> {
    blocking(move || {
        let (_, infos) = tools::list(&paths(&app)).map_err(|e| format!("{e:#}"))?;
        let log = infos
            .into_iter()
            .find(|i| i.hook.name == name)
            .and_then(|i| i.last)
            .and_then(|r| r.log_path)
            .ok_or("no log yet")?;
        use tauri_plugin_opener::OpenerExt;
        app.opener()
            .open_path(log, None::<&str>)
            .map_err(|e| e.to_string())
    })
    .await
}

/// "Aufgaben abarbeiten lassen" on or off, with `agent` ("claude", "codex").
#[tauri::command]
#[specta::specta]
pub async fn workflows_set_tasks(
    app: AppHandle,
    on: bool,
    agent: String,
) -> Result<WorkflowsView, String> {
    blocking(move || {
        let kind = kind_of(&agent)?;
        workflows::set_tasks(&hooks::default_config_dir(), on, kind)
            .map_err(|e| format!("{e:#}"))?;
        log::info!(
            "Workflows: tasks {} with {}",
            if on { "on" } else { "off" },
            kind.label()
        );
        view(&app)
    })
    .await
}

/// What happens to a prepared item: "send" (a mail: Sokki sends it),
/// "open" (a file: opened, stays waiting), "done", "drop".
#[tauri::command]
#[specta::specta]
pub async fn workflows_item(
    app: AppHandle,
    meeting_id: String,
    item_id: String,
    action: String,
) -> Result<WorkflowsView, String> {
    blocking(move || {
        let data = data_dir(&app)?;
        let p = tasks::load(&data, &meeting_id).map_err(|e| format!("{e:#}"))?;
        let item = p
            .items
            .iter()
            .find(|i| i.id == item_id)
            .cloned()
            .ok_or("item not found")?;
        match action.as_str() {
            "send" => {
                if item.kind != tasks::Kind::Mail {
                    return Err("not a mail".into());
                }
                #[cfg(meetings)]
                crate::meeting::mail::send_prepared(&app, &item.to, &item.subject, &item.body)?;
                #[cfg(not(meetings))]
                return Err("Sending mail works on the Mac only".into());
                #[allow(unreachable_code)]
                {
                    tasks::decide(&data, &meeting_id, &item_id, tasks::Status::Done)
                        .map_err(|e| format!("{e:#}"))?;
                }
            }
            "open" => {
                let f =
                    tasks::file_path(&data, &meeting_id, &item).map_err(|e| format!("{e:#}"))?;
                use tauri_plugin_opener::OpenerExt;
                app.opener()
                    .open_path(f.to_string_lossy(), None::<&str>)
                    .map_err(|e| e.to_string())?;
            }
            "done" => {
                tasks::decide(&data, &meeting_id, &item_id, tasks::Status::Done)
                    .map_err(|e| format!("{e:#}"))?;
            }
            "drop" => {
                tasks::decide(&data, &meeting_id, &item_id, tasks::Status::Dropped)
                    .map_err(|e| format!("{e:#}"))?;
            }
            other => return Err(format!("unknown action {other:?}")),
        }
        log::info!(
            "Workflows: item {action} ({})",
            serde_json::to_string(&item.kind).unwrap_or_default()
        );
        view(&app)
    })
    .await
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ChatMsg {
    /// "user" or "agent".
    pub role: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct WorkflowCard {
    pub name: String,
    pub title: String,
    pub when: String,
    pub then: String,
    pub data_to: Vec<String>,
    pub tested: bool,
    pub test_summary: String,
    pub on: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ChatReply {
    pub text: String,
    pub card: Option<WorkflowCard>,
    pub agent: String,
    pub seconds: f64,
}

/// `sokki` inside the app, for hooks (`$SOKKI_BIN`) and the agents' PATH.
pub fn sokki_bin(app: &AppHandle) -> Option<PathBuf> {
    let p = plain_path(app.path().resource_dir().ok()?)
        .join("resources")
        .join("bin")
        .join(if cfg!(windows) { "sokki.exe" } else { "sokki" });
    p.is_file().then_some(p)
}

/// Windows: Tauri's folders come as `\\?\C:\…`; cmd.exe, Git Bash and many
/// programs don't take that form in PATH or $SOKKI_BIN (the runner's PATH
/// got `\\?\C:\…\resources\bin`, 2026-12-10). The plain `C:\…` instead.
fn plain_path(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy().into_owned();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    p
}

/// One turn of "Neuer Workflow": the agent writes or changes one hook
/// (switched off) and tests it.
#[tauri::command]
#[specta::specta]
pub async fn workflows_chat(
    app: AppHandle,
    messages: Vec<ChatMsg>,
    agent: String,
) -> Result<ChatReply, String> {
    blocking(move || {
        let kind = kind_of(&agent)?;
        let binary = sokki_engine::llm::find_cli(kind, "")
            .ok_or_else(|| format!("{} is not installed", kind.label()))?;
        let bin = sokki_bin(&app);
        let sokki_dir = bin
            .as_ref()
            .and_then(|b| b.parent().map(|d| d.to_path_buf()));
        let lang = crate::settings::get_settings(&app).app_language;
        let language = if lang.to_lowercase().starts_with("de") {
            "German"
        } else {
            "the language the person writes in"
        };
        let msgs: Vec<chat::Msg> = messages
            .into_iter()
            .map(|m| chat::Msg {
                role: m.role,
                text: m.text,
            })
            .collect();
        let started = std::time::Instant::now();
        let r = chat::turn(
            &hooks::default_config_dir(),
            &msgs,
            &chat::Builder {
                kind,
                binary: &binary,
                model: sokki_engine::llm::default_cli_model(kind),
                sokki_dir: sokki_dir.as_deref(),
                language,
                timeout: Duration::from_secs(10 * 60),
            },
        )
        .map_err(|e| format!("{e:#}"))?;
        log::info!(
            "Workflows: chat turn with {} in {:.1} s, {}",
            kind.label(),
            started.elapsed().as_secs_f64(),
            if r.card.is_some() {
                "a workflow"
            } else {
                "no workflow yet"
            }
        );
        Ok(ChatReply {
            text: r.text,
            card: r.card.map(|c| WorkflowCard {
                name: c.name,
                title: c.title,
                when: c.when,
                then: c.then,
                data_to: c.data_to,
                tested: c.tested,
                test_summary: c.test_summary,
                on: c.on,
            }),
            agent: r.agent,
            seconds: r.seconds,
        })
    })
    .await
}

/// Sokki's skill (docs/skills/sokki), as shipped with this build.
const SKILL: &str = include_str!("../../../docs/skills/sokki/SKILL.md");

/// Puts Sokki's skill where the person's AI tools look for skills
/// (Claude Code: ~/.claude/skills, Codex: ~/.codex/skills, GitHub Copilot:
/// ~/.copilot/skills), so they know the `sokki` command and how to write hooks.
/// Returns where it went.
#[tauri::command]
#[specta::specta]
pub async fn workflows_install_skill() -> Result<Vec<String>, String> {
    blocking(|| {
        let home = crate::utils::home_dir().ok_or("no home folder")?;
        let mut out = Vec::new();
        for base in [".claude", ".codex", ".copilot"] {
            if !home.join(base).is_dir() {
                continue;
            }
            let dir = home.join(base).join("skills").join("sokki");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let f = dir.join("SKILL.md");
            std::fs::write(&f, SKILL).map_err(|e| e.to_string())?;
            out.push(f.to_string_lossy().into_owned());
        }
        if out.is_empty() {
            return Err(format!(
                "Neither Claude Code, Codex, nor GitHub Copilot is set up on this {}",
                if cfg!(windows) { "PC" } else { "Mac" }
            ));
        }
        log::info!("Workflows: skill installed in {} place(s)", out.len());
        Ok(out)
    })
    .await
}

#[cfg(test)]
mod plain_path_tests {
    use super::plain_path;
    use std::path::PathBuf;

    #[test]
    fn drops_the_long_path_prefix() {
        let p = |s: &str| plain_path(PathBuf::from(s));
        assert_eq!(
            p(r"\\?\C:\Users\a\Sokki"),
            PathBuf::from(r"C:\Users\a\Sokki")
        );
        assert_eq!(
            p(r"\\?\UNC\server\share\Sokki"),
            PathBuf::from(r"\\server\share\Sokki")
        );
        assert_eq!(
            p("/Applications/Sokki.app"),
            PathBuf::from("/Applications/Sokki.app")
        );
    }
}

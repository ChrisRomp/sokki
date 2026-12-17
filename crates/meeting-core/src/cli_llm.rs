//! A coding CLI the person already has (Claude Code's `claude`, OpenAI's
//! `codex`, GitHub Copilot's `copilot`, `opencode`) as the language model: one
//! headless call per request, run as a child process under the person's own
//! login. Sokki never reads their credentials; the CLI signs in as it always
//! does.
//!
//! Every call runs the CLI with everything but the model turned off: no
//! tools, no MCP servers, no hooks, no settings or project files, no saved
//! session, in an empty folder. The prompt goes in on stdin (not the
//! command line, where `ps` would show it), the answer comes back as JSON.
//! Flags and their reasons: `docs/research/cli-llm-provider-2026-11.md`.
//!
//! This is the one place besides the HTTP client in `summary.rs` where a
//! transcript leaves the computer, and only when the person picked a CLI.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use serde_json::Value;

pub use sokki_copilot::CopilotModel;

/// Which CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CliKind {
    /// Anthropic's Claude Code (`claude -p`).
    Claude,
    /// OpenAI's Codex CLI (`codex exec`).
    Codex,
    /// GitHub Copilot CLI (`copilot --server --stdio` via `sokki-copilot`).
    Copilot,
    /// OpenCode (`opencode run`), signed in to whatever providers the
    /// person set up there (Google, OpenAI, OpenCode Zen, …).
    OpenCode,
}

impl CliKind {
    /// The command's name on disk.
    pub fn binary(self) -> &'static str {
        match self {
            CliKind::Claude => "claude",
            CliKind::Codex => "codex",
            CliKind::Copilot => "copilot",
            CliKind::OpenCode => "opencode",
        }
    }

    /// The file names it can have on disk: `claude` on macOS and Linux;
    /// on Windows the native `claude.exe` first, then an npm shim
    /// (`claude.cmd`).
    pub fn file_names(self) -> Vec<String> {
        if cfg!(windows) {
            ["exe", "cmd", "bat"]
                .iter()
                .map(|ext| format!("{}.{ext}", self.binary()))
                .collect()
        } else {
            vec![self.binary().to_string()]
        }
    }

    /// The name people know it by, for logs.
    pub fn label(self) -> &'static str {
        match self {
            CliKind::Claude => "Claude Code",
            CliKind::Codex => "Codex",
            CliKind::Copilot => "GitHub Copilot",
            CliKind::OpenCode => "OpenCode",
        }
    }
}

/// Why a CLI call failed, so the host can say what to do about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliFailure {
    /// The CLI isn't installed (or the saved path is gone).
    Missing,
    /// The CLI runs but nobody is signed in.
    LoggedOut,
    /// The subscription's usage limit is reached for now.
    Limit,
    /// No answer in time; the CLI was stopped.
    Timeout,
    /// Anything else: an error from the CLI or the model, unreadable output.
    Failed,
}

impl CliFailure {
    /// A stable code for logs and notices.
    pub fn code(self) -> &'static str {
        match self {
            CliFailure::Missing => "missing",
            CliFailure::LoggedOut => "logged_out",
            CliFailure::Limit => "limit",
            CliFailure::Timeout => "timeout",
            CliFailure::Failed => "failed",
        }
    }
}

/// A failed CLI call. Comes wrapped in `anyhow::Error`; find it with
/// `err.downcast_ref::<CliError>()`.
#[derive(Debug, Clone)]
pub struct CliError {
    pub kind: CliKind,
    pub failure: CliFailure,
    /// The CLI's own words, shortened.
    pub detail: String,
    /// For [`CliFailure::Limit`]: when the CLI may be asked again (Unix
    /// seconds), the reset the CLI named or a guess ([`LIMIT_WAIT`]).
    pub resets_at: Option<i64>,
    /// For [`CliFailure::Limit`]: the CLI wasn't asked at all, because a
    /// limit seen earlier still holds ([`limited_until`]). The host already
    /// heard about that limit.
    pub held: bool,
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self.failure {
            CliFailure::Missing => "is not installed",
            CliFailure::LoggedOut => "is not signed in",
            CliFailure::Limit => "reached its usage limit",
            CliFailure::Timeout => "gave no answer in time",
            CliFailure::Failed => "failed",
        };
        write!(f, "{} {what}", self.kind.label())?;
        if !self.detail.is_empty() {
            write!(f, ": {}", self.detail)?;
        }
        if let Some(t) = self
            .resets_at
            .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        {
            let local = t.with_timezone(&chrono::Local);
            write!(f, " (until {})", local.format("%Y-%m-%d %H:%M"))?;
        }
        Ok(())
    }
}

impl std::error::Error for CliError {}

/// One request to a CLI.
pub struct CliRequest<'a> {
    pub kind: CliKind,
    /// The CLI binary.
    pub binary: &'a Path,
    /// Model name or alias ("opus", "gpt-5.6-terra"); empty: the CLI's own default.
    pub model: &'a str,
    pub system: &'a str,
    pub prompt: &'a str,
    /// JSON schema the answer must follow, or `None` for plain text.
    pub schema: Option<&'a Value>,
    pub timeout: Duration,
    /// Run in macOS's background band (`taskpolicy -b`): work done while a
    /// meeting records.
    pub background: bool,
    /// Agent mode (workflows): the CLI works in a folder with tools. `None`:
    /// no tools at all, in an empty scratch folder (summaries, answers).
    pub agent: Option<Agent<'a>>,
}

/// What a CLI may do in agent mode: read and write files in `dir` (its
/// working folder) and run the commands in `commands`, nothing else. No
/// web, no MCP servers, none of the person's settings, hooks or skills.
/// Claude Code, Codex, and GitHub Copilot; OpenCode refuses agent mode.
#[derive(Debug, Clone, Copy)]
pub struct Agent<'a> {
    pub dir: &'a Path,
    /// Command prefixes the agent may run, e.g. `"sokki search"`.
    pub commands: &'a [&'a str],
    /// A folder put first on the child's PATH (where `sokki` is).
    pub path_first: Option<&'a Path>,
    /// The person's own flags for what the agent may do, in place of
    /// Sokki's ([`default_agent_flags`]): Claude Code's `--tools`,
    /// `--permission-mode` and `--allowedTools`, Codex's `--sandbox` and
    /// `-c` lines, or GitHub Copilot's `--allow-tools` / `--workspace-only` /
    /// `--allow-commands` policy flags. `None`: Sokki's, from `dir` and
    /// `commands`. Everything else on the command line (output format, schema,
    /// no MCP servers, no hooks) stays Sokki's, so the answer can still be read.
    pub flags: Option<&'a [String]>,
}

/// Sokki's flags for agent mode, as the Workflows page shows them and the
/// person may change them (`meetings.tasks_flags_claude`/`_codex`/`_copilot`).
/// Paths are relative: the agent runs in the meeting's folder, and Claude Code
/// reads `./**` from there (checked 6 Dec 2026 with Claude Code: a read and
/// a write outside the folder are refused).
pub fn default_agent_flags(kind: CliKind, commands: &[&str]) -> String {
    match kind {
        CliKind::Codex => "--sandbox workspace-write -c 'web_search=\"disabled\"'".into(),
        CliKind::Copilot => sokki_copilot::default_agent_flags(commands),
        _ => {
            let mut allowed = vec!["Read(./**)".to_string(), "Edit(./**)".to_string()];
            for c in commands {
                allowed.push(format!("Bash({c}:*)"));
            }
            format!(
                "--tools Read,Edit,Write,Bash --permission-mode dontAsk --allowedTools \"{}\"",
                allowed.join(",")
            )
        }
    }
}

/// Splits a line of flags the way a shell would: words apart at spaces,
/// '…' and "…" keep spaces, a backslash keeps the next character. Errors on
/// an open quote, so a typo doesn't quietly run something else.
pub fn split_flags(line: &str) -> std::result::Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut word = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(c) => cur.push(c),
                        None => return Err("a ' is not closed".into()),
                    }
                }
            }
            '"' => {
                word = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(c) => cur.push(c),
                            None => return Err("a \" is not closed".into()),
                        },
                        Some(c) => cur.push(c),
                        None => return Err("a \" is not closed".into()),
                    }
                }
            }
            '\\' => {
                word = true;
                if let Some(c) = chars.next() {
                    cur.push(c);
                }
            }
            c if c.is_whitespace() => {
                if word {
                    out.push(std::mem::take(&mut cur));
                    word = false;
                }
            }
            c => {
                word = true;
                cur.push(c);
            }
        }
    }
    if word {
        out.push(cur);
    }
    Ok(out)
}

/// Claude Code's flags for agent mode: its file tools and Bash, each
/// limited by an allow rule; `dontAsk` refuses everything else without
/// asking (nobody is there to answer).
pub fn claude_agent_args(agent: &Agent) -> Vec<String> {
    if let Some(own) = agent.flags {
        return own.to_vec();
    }
    let dir = agent.dir.to_string_lossy();
    let dir = dir.trim_end_matches('/');
    let mut allowed = vec![format!("Read(/{dir}/**)"), format!("Edit(/{dir}/**)")];
    for c in agent.commands {
        allowed.push(format!("Bash({c}:*)"));
    }
    vec![
        "--tools".into(),
        "Read,Edit,Write,Bash".into(),
        "--permission-mode".into(),
        "dontAsk".into(),
        "--allowedTools".into(),
        allowed.join(","),
    ]
}

/// What a CLI answered.
#[derive(Debug, Clone)]
pub struct CliAnswer {
    /// The answer: JSON text when a schema was given, else plain text.
    pub text: String,
    /// The model that answered, as the CLI reports it (may be empty).
    pub model: String,
    pub elapsed: Duration,
}

/// Environment variables a Claude Code session sets for its children.
/// Removed, so a `claude` started by Sokki is a fresh run of its own even
/// when Sokki itself was started from inside Claude Code (development).
const CLAUDE_SESSION_VARS: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_AGENT_SDK_VERSION",
    "CLAUDE_PID",
    "CLAUDE_EFFORT",
];

/// The person's home folder: `HOME`, on Windows `USERPROFILE`.
pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// Windows: where the vendors' installers and the usual package managers
/// put CLIs (and `node`) for this user.
#[cfg(windows)]
pub fn extra_dirs(home: &Path) -> Vec<PathBuf> {
    let env_dir = |v: &str| std::env::var_os(v).map(PathBuf::from);
    let mut dirs = vec![
        // Claude Code's native installer.
        home.join(".local").join("bin"),
        home.join(".bun").join("bin"),
        home.join("scoop").join("shims"),
        home.join(".cargo").join("bin"),
    ];
    if let Some(appdata) = env_dir("APPDATA") {
        // `npm i -g`: claude.cmd, codex.cmd.
        dirs.push(appdata.join("npm"));
    }
    if let Some(local) = env_dir("LOCALAPPDATA") {
        dirs.push(local.join("Microsoft").join("WinGet").join("Links"));
        dirs.push(local.join("Volta").join("bin"));
        dirs.push(local.join("pnpm"));
        dirs.push(local.join("Programs").join("nodejs"));
    }
    if let Some(pf) = env_dir("ProgramFiles") {
        dirs.push(pf.join("nodejs"));
    }
    dirs
}

/// Folders a Mac app started from Finder doesn't have on its PATH, but
/// where CLIs (and `node`, which `codex` needs) are usually installed.
#[cfg(not(windows))]
pub fn extra_dirs(home: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![
        home.join(".local/bin"),
        home.join(".claude/local"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        home.join(".npm-global/bin"),
        home.join(".bun/bin"),
        home.join(".volta/bin"),
        home.join(".local/share/mise/shims"),
        home.join(".asdf/shims"),
        home.join("Library/pnpm"),
        home.join(".cargo/bin"),
    ];
    // nvm: every installed Node version, newest name last.
    if let Ok(rd) = std::fs::read_dir(home.join(".nvm/versions/node")) {
        let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path().join("bin")).collect();
        v.sort();
        dirs.extend(v.into_iter().rev());
    }
    dirs
}

/// PATH for the child: the CLI's own folder first (so a `node` installed
/// next to it is found), then the usual install folders, then Sokki's PATH.
pub fn child_path(binary: &Path) -> String {
    let home = home_dir();
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = binary.parent() {
        dirs.push(d.to_path_buf());
    }
    // A symlinked CLI (Homebrew, npm) keeps its `node` next to the target.
    if let Ok(real) = std::fs::canonicalize(binary) {
        if let Some(d) = real.parent() {
            dirs.push(d.to_path_buf());
        }
    }
    dirs.extend(extra_dirs(&home));
    let mut parts: Vec<String> = dirs
        .into_iter()
        .filter(|d| d.is_dir())
        .map(|d| d.to_string_lossy().into_owned())
        .collect();
    if let Some(p) = std::env::var_os("PATH") {
        parts.extend(std::env::split_paths(&p).map(|d| d.to_string_lossy().into_owned()));
    }
    #[cfg(not(windows))]
    for d in ["/usr/bin", "/bin", "/usr/sbin", "/sbin"] {
        parts.push(d.to_string());
    }
    let mut seen = std::collections::HashSet::new();
    parts.retain(|p| !p.is_empty() && seen.insert(p.clone()));
    join_path(&parts)
}

/// Folders joined as PATH wants them: `:` on macOS and Linux, `;` on
/// Windows.
pub fn join_path(parts: &[String]) -> String {
    parts.join(if cfg!(windows) { ";" } else { ":" })
}

/// A fresh empty folder for one call, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self> {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("sokki-cli-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The command line for one request. `scratch` is the empty working folder;
/// `account` the Claude Code login it runs under ([`accounts`]).
fn command(req: &CliRequest, scratch: &Path, account: Option<&Path>) -> Result<Command> {
    let mut cmd = if req.background && cfg!(target_os = "macos") {
        let mut c = Command::new("/usr/sbin/taskpolicy");
        c.arg("-b").arg(req.binary);
        c
    } else {
        Command::new(req.binary)
    };
    match req.kind {
        CliKind::Claude => {
            // Not `--bare`: it reads only ANTHROPIC_API_KEY, never the
            // person's subscription login.
            // stream-json (needs --verbose in -p): the same result object
            // as the last line, and before it a `rate_limit_event` that
            // says when a used-up limit resets (`claude_limit`).
            cmd.args(["-p", "--output-format", "stream-json", "--verbose"]);
            match &req.agent {
                Some(a) => {
                    cmd.args(claude_agent_args(a));
                }
                None => {
                    cmd.args(["--tools", ""]);
                }
            }
            cmd.args([
                "--strict-mcp-config",
                "--setting-sources",
                "",
                "--settings",
                r#"{"disableAllHooks":true}"#,
                "--no-session-persistence",
                "--disable-slash-commands",
            ]);
            // Windows: from a file. A command line there holds 32K
            // characters, and only 8K through an npm `claude.cmd`.
            if cfg!(windows) {
                let f = scratch.join("system-prompt.txt");
                std::fs::write(&f, req.system)?;
                cmd.arg("--system-prompt-file").arg(f);
            } else {
                cmd.args(["--system-prompt", req.system]);
            }
            if !req.model.trim().is_empty() {
                cmd.args(["--model", req.model.trim()]);
            }
            if let Some(s) = req.schema {
                cmd.args(["--json-schema", &s.to_string()]);
            }
        }
        CliKind::Codex => {
            cmd.args([
                "exec",
                "--ephemeral",
                "--ignore-user-config",
                "--ignore-rules",
                "--skip-git-repo-check",
            ]);
            match req.agent.as_ref().and_then(|a| a.flags) {
                Some(own) => {
                    cmd.args(own);
                }
                None => {
                    cmd.args([
                        "--sandbox",
                        if req.agent.is_some() {
                            "workspace-write"
                        } else {
                            "read-only"
                        },
                        "-c",
                        "web_search=\"disabled\"",
                    ]);
                }
            }
            cmd.args([
                "--color",
                "never",
                "--json",
                "-c",
                "approval_policy=\"never\"",
                "--cd",
            ]);
            cmd.arg(req.agent.as_ref().map_or(scratch, |a| a.dir));
            if !req.model.trim().is_empty() {
                cmd.args(["--model", req.model.trim()]);
            }
            if let Some(s) = req.schema {
                let f = scratch.join("schema.json");
                std::fs::write(&f, s.to_string())?;
                cmd.arg("--output-schema").arg(f);
            }
            cmd.arg("-");
        }
        CliKind::Copilot => {
            return Err(err(
                req.kind,
                CliFailure::Failed,
                "GitHub Copilot runs through sokki-copilot, not a raw CLI command",
            ));
        }
        CliKind::OpenCode if req.agent.is_some() => {
            return Err(err(
                req.kind,
                CliFailure::Failed,
                "OpenCode can't run workflows; use Claude Code or Codex",
            ));
        }
        CliKind::OpenCode => {
            // OpenCode reads its config from $XDG_CONFIG_HOME/opencode. Sokki
            // points that at a config of its own: every tool denied, no MCP
            // servers, plugins or instructions of the person's, and an agent
            // whose prompt replaces OpenCode's. Sign-ins live in the data
            // folder, which stays the person's. `--standalone`: a private
            // server, not the person's background one with their config.
            let xdg = scratch.join("xdg");
            std::fs::create_dir_all(xdg.join("opencode"))?;
            let mut model = req.model.trim().to_string();
            if model.is_empty() {
                model = opencode_default_model().unwrap_or_default();
            }
            let config = serde_json::json!({
                "update": "disable",
                "permissions": [{ "action": "*", "resource": "*", "effect": "deny" }],
                "agents": { "sokki": { "mode": "primary", "system": opencode_system(req) } },
            });
            std::fs::write(xdg.join("opencode/opencode.json"), config.to_string())?;
            cmd.env("XDG_CONFIG_HOME", &xdg)
                .env("OPENCODE_DISABLE_PROJECT_CONFIG", "1")
                .env("OPENCODE_DISABLE_CLAUDE_CODE", "1")
                .args([
                    "run",
                    "--standalone",
                    "--agent",
                    "sokki",
                    "--format",
                    "json",
                    "--archived",
                ]);
            if !model.is_empty() {
                cmd.args(["--model", &model]);
            }
        }
    }
    for v in CLAUDE_SESSION_VARS {
        cmd.env_remove(v);
    }
    if req.kind == CliKind::Claude {
        set_account(&mut cmd, account);
    }
    let mut path = child_path(req.binary);
    if let Some(first) = req.agent.as_ref().and_then(|a| a.path_first) {
        path = join_path(&[first.display().to_string(), path]);
    }
    cmd.env("PATH", path)
        .current_dir(req.agent.as_ref().map_or(scratch, |a| a.dir))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own process group, so a timeout stops its children too.
        cmd.process_group(0);
    }
    no_window(&mut cmd);
    Ok(cmd)
}

/// Windows: the CLI runs without a console window of its own (Sokki is a
/// window app; each call would flash one).
pub fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// OpenCode's agent prompt: Sokki's, and the schema in words (`opencode
/// run` has no schema option).
fn opencode_system(req: &CliRequest) -> String {
    match req.schema {
        Some(schema) => format!(
            "{}\n\nAnswer with one JSON object only, no other text and no code fence, that follows this JSON schema:\n{schema}",
            req.system
        ),
        None => req.system.to_string(),
    }
}

/// The model the person picked in their own OpenCode config, used when
/// Sokki names none (its own config replaces theirs).
fn opencode_default_model() -> Option<String> {
    let home = Some(home_dir()).filter(|h| !h.as_os_str().is_empty())?;
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    ["opencode.json", "opencode.jsonc", "config.json"]
        .iter()
        .find_map(|f| std::fs::read_to_string(base.join("opencode").join(f)).ok())
        .and_then(|t| {
            // A line that starts with `"model":` is enough; JSONC comments
            // make a full parse unreliable.
            t.lines().find_map(|l| {
                let l = l.trim();
                let rest = l
                    .strip_prefix("\"model\"")?
                    .trim_start()
                    .strip_prefix(':')?;
                let v = rest.trim().trim_end_matches(',').trim();
                serde_json::from_str::<String>(v).ok()
            })
        })
        .filter(|m| !m.trim().is_empty())
}

/// What goes in on stdin. Codex has no separate system prompt in `exec`,
/// so the instructions come first; OpenCode gets its in the agent.
fn stdin_text(req: &CliRequest) -> String {
    match req.kind {
        CliKind::Claude | CliKind::Copilot | CliKind::OpenCode => req.prompt.to_string(),
        CliKind::Codex if req.agent.is_some() => format!("{}\n\n{}", req.system, req.prompt),
        CliKind::Codex => format!(
            "{}\n\nDo not run commands, read files or browse; answer from the text below only.\n\n{}",
            req.system, req.prompt
        ),
    }
}

/// The CLI's words, trimmed to 300 characters.
fn shorten(detail: &str) -> String {
    let detail = detail.trim();
    if detail.chars().count() > 300 {
        detail.chars().take(300).collect::<String>() + "…"
    } else {
        detail.to_string()
    }
}

fn err(kind: CliKind, failure: CliFailure, detail: impl Into<String>) -> anyhow::Error {
    let detail = shorten(&detail.into());
    anyhow!(CliError {
        kind,
        failure,
        detail,
        resets_at: None,
        held: false,
    })
}

/// Sorts an error text from a CLI into a [`CliFailure`].
pub fn classify(text: &str) -> CliFailure {
    let t = text.to_lowercase();
    if t.contains("not logged in")
        || t.contains("please run /login")
        || t.contains("401 unauthorized")
        || t.contains("missing bearer")
        || t.contains("invalid api key")
        || t.contains("oauth token has expired")
        || t.contains("authentication_error")
        || t.contains("please log in")
        || t.contains("codex login")
    {
        return CliFailure::LoggedOut;
    }
    // "You've hit your session limit · resets 6pm", "… weekly limit",
    // "… Opus limit" (Claude Code); "You’ve hit your usage limit" (Codex,
    // with a typographic apostrophe).
    let hit_a_limit = t.contains("hit your") && t.contains("limit");
    if hit_a_limit
        || t.contains("usage limit")
        || t.contains("rate limit")
        || t.contains("rate_limit")
        || t.contains("limit reached")
        || t.contains("out of credits")
        || t.contains("quota")
        || t.contains("429")
    {
        return CliFailure::Limit;
    }
    CliFailure::Failed
}

// ------------------------------------------------------------ usage limits

/// How long a CLI rests after a usage limit that named no reset time.
/// Then the next job tries again; a limit that still holds starts another
/// rest. 30 min: a 5-hour window rarely has less left when it's hit.
pub const LIMIT_WAIT: Duration = Duration::from_secs(30 * 60);

/// The longest rest believed: a weekly limit plus an hour. A reset further
/// out is a misread.
const LIMIT_MAX: i64 = 8 * 24 * 3600;

/// Limits seen, by CLI binary and login: until when each rests (Unix
/// seconds). In memory: after a restart the first job asks again and
/// finds out.
type Limits = Vec<(PathBuf, Option<PathBuf>, i64)>;
static LIMITS: std::sync::Mutex<Limits> = std::sync::Mutex::new(Vec::new());

fn now_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

fn limits() -> std::sync::MutexGuard<'static, Limits> {
    let now = now_secs();
    let mut l = LIMITS.lock().unwrap_or_else(|e| e.into_inner());
    l.retain(|(_, _, until)| *until > now);
    l
}

/// Until when (Unix seconds) the CLI at `binary` rests after usage limits,
/// or `None` when it may be asked: when every login of it ([`accounts`])
/// is at its limit, the earliest time one of them resets. Every caller of
/// [`run`] goes through this, so a full subscription is asked once, not
/// by every job.
pub fn limited_until(kind: CliKind, binary: &Path) -> Option<i64> {
    let l = limits();
    let mut earliest: Option<i64> = None;
    for account in accounts(kind) {
        let until = l
            .iter()
            .find(|(b, a, _)| b == binary && *a == account)
            .map(|(_, _, until)| *until)?;
        earliest = Some(earliest.map_or(until, |e| e.min(until)));
    }
    earliest
}

/// Until when one login of the CLI rests after its usage limit, or `None`
/// when it may be asked. `account`: its config folder, `None` the default.
pub fn account_limited_until(binary: &Path, account: Option<&Path>) -> Option<i64> {
    limits()
        .iter()
        .find(|(b, a, _)| b == binary && a.as_deref() == account)
        .map(|(_, _, until)| *until)
}

/// Notes a usage limit of one login; returns until when it rests.
pub fn note_limit(binary: &Path, account: Option<&Path>, resets_at: Option<i64>) -> i64 {
    let now = now_secs();
    let until = match resets_at {
        Some(t) if t > now && t - now <= LIMIT_MAX => t,
        // A reset that has passed (clock skew, a stale message): a short rest.
        Some(t) if t <= now => now + 60,
        _ => now + LIMIT_WAIT.as_secs() as i64,
    };
    let mut l = limits();
    l.retain(|(b, a, _)| !(b == binary && a.as_deref() == account));
    l.push((binary.to_path_buf(), account.map(Path::to_path_buf), until));
    until
}

/// Forgets the limits of every login of the CLI: the person asked to try
/// now. Returns whether one was noted.
pub fn clear_limit(binary: &Path) -> bool {
    let mut l = limits();
    let before = l.len();
    l.retain(|(b, _, _)| b != binary);
    l.len() != before
}

/// Forgets one login's limit: it answered.
fn clear_account_limit(binary: &Path, account: Option<&Path>) {
    limits().retain(|(b, a, _)| !(b == binary && a.as_deref() == account));
}

// ------------------------------------------------------- Claude Code logins

/// Claude Code's logins besides the default one: their config folders
/// (`CLAUDE_CONFIG_DIR`), in the order they are asked. Set by the host
/// ([`set_claude_dirs`]), which finds them (`sokki_engine::llm`).
static CLAUDE_DIRS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Sets Claude Code's other logins: config folders a second subscription
/// lives in (T3 Code's provider instances, `meetings.cli_claude_config_dirs`).
pub fn set_claude_dirs(dirs: Vec<PathBuf>) {
    let mut d = CLAUDE_DIRS.lock().unwrap_or_else(|e| e.into_inner());
    if *d != dirs {
        log::info!(
            "Claude Code: {} login(s) besides the default one",
            dirs.len()
        );
        *d = dirs;
    }
}

/// The logins a request to `kind` may run under, in the order they are
/// asked: `None` is the default one (`~/.claude`, no `CLAUDE_CONFIG_DIR`),
/// then Claude Code's other config folders ([`set_claude_dirs`]). One
/// login for every other CLI.
///
/// Claude Code keeps each folder's sign-in apart: on macOS in the Keychain
/// item "Claude Code-credentials-<first 8 hex of sha256(folder)>" (no
/// suffix without `CLAUDE_CONFIG_DIR`). So the default login must run
/// without the variable, never with `~/.claude` in it
/// (`docs/research/claude-two-subscriptions-2026-12.md`).
pub fn accounts(kind: CliKind) -> Vec<Option<PathBuf>> {
    let mut v = vec![None];
    if kind == CliKind::Claude {
        v.extend(
            CLAUDE_DIRS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .cloned()
                .map(Some),
        );
    }
    v
}

/// The login the next request to the CLI runs under: the first one not at
/// its limit. `None` when every one is.
pub fn writing_account(kind: CliKind, binary: &Path) -> Option<Option<PathBuf>> {
    accounts(kind)
        .into_iter()
        .find(|a| account_limited_until(binary, a.as_deref()).is_none())
}

/// Runs Claude Code under one login: its config folder in
/// `CLAUDE_CONFIG_DIR`, or the default one without the variable.
fn set_account(cmd: &mut Command, account: Option<&Path>) {
    match account {
        Some(dir) => {
            cmd.env("CLAUDE_CONFIG_DIR", dir);
        }
        None => {
            cmd.env_remove("CLAUDE_CONFIG_DIR");
        }
    }
}

fn account_name(account: Option<&Path>) -> String {
    account.map_or_else(|| "default login".into(), |d| d.display().to_string())
}

/// Claude Code's `rate_limit_event` lines (`--output-format stream-json`):
/// whether one says the request was turned away, and its `resetsAt`
/// (Unix seconds). Looked at before the result's text, which only says it
/// in words ("You've hit your session limit · resets 6pm").
fn claude_limit(out: &str) -> Option<Option<i64>> {
    let mut rejected: Option<Option<i64>> = None;
    for line in out.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        if v["type"] != "rate_limit_event" {
            continue;
        }
        let info = &v["rate_limit_info"];
        if info["status"] == "rejected" {
            rejected = Some(info["resetsAt"].as_i64());
        }
    }
    rejected
}

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// The reset time a CLI's limit message names, as Unix seconds, read in
/// the computer's time zone. Forms seen in the CLIs (sources:
/// `docs/research/cli-subscription-limits-2026-12.md`):
/// "usage limit reached|1764500000", "resets 6pm", "resets 3pm
/// (Europe/Berlin)", "resets Dec 3, 9am", "try again in 2 hours 5
/// minutes", "try again at 3:05 PM", "try again at Dec 3rd, 2026 9:00 AM".
pub fn reset_from_text(text: &str, now: chrono::DateTime<chrono::Local>) -> Option<i64> {
    use chrono::{Datelike, TimeZone};
    let t = text.to_lowercase();
    // Older Claude Code: "Claude AI usage limit reached|<unix seconds>".
    if let Some(i) = t.find("limit reached|") {
        let digits: String = t[i + "limit reached|".len()..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(n) = digits.parse::<i64>() {
            return Some(if n > 100_000_000_000 { n / 1000 } else { n });
        }
    }
    // "try again in 2 hours 5 minutes", "resets in 3 days 4 hours".
    for key in ["try again in ", "resets in "] {
        if let Some(i) = t.find(key) {
            let words: Vec<&str> = t[i + key.len()..]
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|w| !w.is_empty() && *w != "and")
                .take(8)
                .collect();
            let mut secs = 0i64;
            let mut k = 0;
            while k + 1 < words.len() {
                let Ok(n) = words[k].parse::<i64>() else {
                    break;
                };
                let unit = words[k + 1].trim_end_matches(['.', ')']);
                secs += n * match unit {
                    u if u.starts_with("day") => 86_400,
                    u if u.starts_with("hour") || u == "h" => 3_600,
                    u if u.starts_with("min") || u == "m" => 60,
                    u if u.starts_with("sec") || u == "s" => 1,
                    _ => break,
                };
                k += 2;
            }
            if secs > 0 {
                return Some(now.timestamp() + secs);
            }
        }
    }
    // "try again at 3:05 PM", "resets 6pm", "resets Dec 3, 9am".
    let key = ["try again at ", "resets at ", "resets "]
        .into_iter()
        .find_map(|k| t.find(k).map(|i| i + k.len()))?;
    let rest: Vec<&str> = t[key..]
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|w| !w.is_empty())
        .take(6)
        .collect();
    let mut date: Option<(u32, u32, Option<i32>)> = None;
    let mut idx = 0;
    if let Some(m) = rest
        .first()
        .and_then(|w| MONTHS.iter().position(|m| w.starts_with(m)))
    {
        let day: u32 = rest
            .get(1)?
            .trim_end_matches(|c: char| c.is_ascii_alphabetic())
            .parse()
            .ok()?;
        idx = 2;
        let year = rest.get(2).and_then(|w| w.parse::<i32>().ok());
        if year.is_some() {
            idx = 3;
        }
        date = Some((m as u32 + 1, day, year));
    }
    // The clock time: "3:05", "6pm", "9:00 am", "18:00".
    let word = rest.get(idx)?;
    let next = rest.get(idx + 1).copied().unwrap_or("");
    let (clock, suffix) = match word.find(|c: char| c.is_ascii_alphabetic()) {
        Some(i) => (&word[..i], &word[i..]),
        None => (*word, next),
    };
    let mut parts = clock.split(':');
    let mut hour: u32 = parts.next()?.parse().ok()?;
    let minute: u32 = match parts.next() {
        Some(m) => m.get(..2)?.parse().ok()?,
        None => 0,
    };
    match suffix.trim_matches(|c: char| !c.is_ascii_alphabetic()) {
        "pm" | "p.m" if hour < 12 => hour += 12,
        "am" | "a.m" if hour == 12 => hour = 0,
        "pm" | "am" | "p.m" | "a.m" => {}
        // A bare number with no colon isn't a time ("resets 3 days ...").
        _ if !clock.contains(':') => return None,
        _ => {}
    }
    if hour > 23 || minute > 59 {
        return None;
    }
    let day = match date {
        Some((m, d, y)) => {
            let mut y = y.unwrap_or(now.year());
            let mut day = chrono::NaiveDate::from_ymd_opt(y, m, d)?;
            // "Jan 2" read in late December is next year.
            if y == now.year() && day < now.date_naive() - chrono::Duration::days(1) {
                y += 1;
                day = chrono::NaiveDate::from_ymd_opt(y, m, d)?;
            }
            day
        }
        None => now.date_naive(),
    };
    let at = chrono::Local
        .from_local_datetime(&day.and_hms_opt(hour, minute, 0)?)
        .earliest()?;
    // A time without a date that has passed today is tomorrow's.
    let at = if date.is_none() && at <= now {
        at + chrono::Duration::days(1)
    } else {
        at
    };
    Some(at.timestamp())
}

/// Runs one request and returns the answer. With several Claude Code
/// logins ([`accounts`]) it asks them in turn: one at its usage limit or
/// signed out hands the request to the next. While every login's limit
/// holds ([`limited_until`]), it doesn't ask the CLI and returns that
/// limit at once (`held`).
pub fn run(req: &CliRequest) -> Result<CliAnswer> {
    if !req.binary.is_file() {
        return Err(err(
            req.kind,
            CliFailure::Missing,
            req.binary.display().to_string(),
        ));
    }
    let accounts = accounts(req.kind);
    let several = accounts.len() > 1;
    // A limit this call ran into (not one held from before).
    let mut hit: Option<CliError> = None;
    // A login that was signed out, when another one is left to ask.
    let mut signed_out: Option<anyhow::Error> = None;
    for account in &accounts {
        let account = account.as_deref();
        if account_limited_until(req.binary, account).is_some() {
            continue;
        }
        let e = match run_as(req, account) {
            Ok(a) => {
                if hit.is_some() || signed_out.is_some() {
                    log::info!(
                        "{}: answered under {} after another login could not",
                        req.kind.label(),
                        account_name(account)
                    );
                }
                return Ok(a);
            }
            Err(e) => e,
        };
        let Some(ce) = e.downcast_ref::<CliError>().cloned() else {
            return Err(e);
        };
        match ce.failure {
            CliFailure::Limit if several => {
                log::warn!(
                    "{}: {} is at its usage limit; the next login takes over",
                    req.kind.label(),
                    account_name(account)
                );
                hit = Some(ce);
            }
            CliFailure::LoggedOut if several => {
                log::warn!(
                    "{}: {} is signed out; the next login takes over",
                    req.kind.label(),
                    account_name(account)
                );
                signed_out.get_or_insert(e);
            }
            _ => return Err(e),
        }
    }
    let Some(until) = limited_until(req.kind, req.binary) else {
        // No login at its limit is left: the first one signed out says why.
        return Err(signed_out
            .unwrap_or_else(|| err(req.kind, CliFailure::Failed, "no login could be asked")));
    };
    Err(anyhow!(match hit {
        // Hit in this call: the host hears about it, with the earliest reset.
        Some(mut e) => {
            e.resets_at = Some(until);
            e
        }
        None => CliError {
            kind: req.kind,
            failure: CliFailure::Limit,
            detail: "not asked while its usage limit holds".into(),
            resets_at: Some(until),
            held: true,
        },
    }))
}

/// [`run`] under one login, without looking at limits.
fn run_as(req: &CliRequest, account: Option<&Path>) -> Result<CliAnswer> {
    if req.kind == CliKind::Copilot {
        return run_copilot(req, account);
    }
    let started = Instant::now();
    let scratch = Scratch::new()?;
    let mut child = command(req, &scratch.0, account)?
        .spawn()
        .map_err(|e| err(req.kind, CliFailure::Missing, e.to_string()))?;
    let input = stdin_text(req);
    let mut stdin = child.stdin.take();
    let writer = std::thread::spawn(move || {
        if let Some(s) = stdin.as_mut() {
            let _ = s.write_all(input.as_bytes());
        }
        // Dropping closes stdin: the CLI reads to its end.
    });
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    let out_reader = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(o) = stdout.as_mut() {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(o) = stderr.as_mut() {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break Some(st);
        }
        if started.elapsed() >= req.timeout {
            stop(&mut child);
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let _ = writer.join();
    let out = out_reader.join().unwrap_or_default();
    let errtext = err_reader.join().unwrap_or_default();
    let elapsed = started.elapsed();
    let Some(status) = status else {
        return Err(err(
            req.kind,
            CliFailure::Timeout,
            format!("stopped after {} s", req.timeout.as_secs()),
        ));
    };
    answer(
        req.kind,
        req.binary,
        account,
        req.model,
        &out,
        &errtext,
        &status.to_string(),
        req.schema.is_some(),
        elapsed,
    )
}

/// Runs one GitHub Copilot request via `sokki-copilot` (official Copilot SDK
/// over stdio JSON-RPC) and maps its outcome into `CliAnswer` / `CliError`.
fn run_copilot(req: &CliRequest, account: Option<&Path>) -> Result<CliAnswer> {
    let mut env_path = child_path(req.binary);
    if let Some(first) = req.agent.and_then(|a| a.path_first) {
        env_path = join_path(&[first.to_string_lossy().into_owned(), env_path]);
    }
    let sdk_req = sokki_copilot::Request {
        binary: req.binary,
        model: req.model,
        system: req.system,
        prompt: req.prompt,
        schema: req.schema,
        timeout: req.timeout,
        background: req.background,
        env_path: Some(&env_path),
    };
    let result = match req.agent {
        Some(agent) => {
            let opts = sokki_copilot::AgentOptions {
                dir: agent.dir,
                commands: agent.commands,
                path_first: agent.path_first,
                flags: agent.flags,
            };
            sokki_copilot::run_agent(&sdk_req, &opts)
        }
        None => sokki_copilot::run(&sdk_req),
    };
    match result {
        Ok(ans) => {
            clear_account_limit(req.binary, account);
            Ok(CliAnswer {
                text: ans.text,
                model: if ans.model.is_empty() {
                    req.model.trim().to_string()
                } else {
                    ans.model
                },
                elapsed: ans.elapsed,
            })
        }
        Err(ce) => Err(anyhow!(map_copilot_error(req.binary, account, ce))),
    }
}

fn map_copilot_error(
    binary: &Path,
    account: Option<&Path>,
    ce: sokki_copilot::CopilotError,
) -> CliError {
    let failure = match ce.failure {
        sokki_copilot::FailureKind::Missing => CliFailure::Missing,
        sokki_copilot::FailureKind::LoggedOut => CliFailure::LoggedOut,
        sokki_copilot::FailureKind::Limit => CliFailure::Limit,
        sokki_copilot::FailureKind::Timeout => CliFailure::Timeout,
        sokki_copilot::FailureKind::Failed => CliFailure::Failed,
    };
    let mut e = CliError {
        kind: CliKind::Copilot,
        failure,
        detail: shorten(&ce.detail),
        resets_at: None,
        held: false,
    };
    if failure == CliFailure::Limit {
        let named = ce
            .resets_at
            .or_else(|| reset_from_text(&ce.detail, chrono::Local::now()));
        e.resets_at = Some(note_limit(binary, account, named));
        log::warn!(
            "{} usage limit ({}): resting until {} ({})",
            CliKind::Copilot.label(),
            account_name(account),
            e.resets_at.unwrap_or_default(),
            if named.is_some() {
                "the reset it named"
            } else {
                "no reset named; a guess"
            }
        );
    }
    e
}

/// Lists models available to the signed-in GitHub Copilot CLI account via
/// `sokki-copilot`.
pub fn copilot_models(binary: &Path) -> Result<Vec<CopilotModel>> {
    if !binary.is_file() {
        return Err(err(
            CliKind::Copilot,
            CliFailure::Missing,
            binary.display().to_string(),
        ));
    }
    let env_path = child_path(binary);
    sokki_copilot::list_models_with_path(binary, Some(&env_path))
        .map_err(|ce| anyhow!(map_copilot_error(binary, None, ce)))
}

/// The answer in a CLI's output, or its failure (a usage limit noted).
#[allow(clippy::too_many_arguments)]
fn answer(
    kind: CliKind,
    binary: &Path,
    account: Option<&Path>,
    model: &str,
    out: &str,
    errtext: &str,
    status: &str,
    structured: bool,
    elapsed: Duration,
) -> Result<CliAnswer> {
    let parsed = match kind {
        CliKind::Claude => parse_claude(out, structured),
        CliKind::Codex => parse_codex(out),
        CliKind::Copilot => Err("GitHub Copilot uses sokki-copilot".into()),
        CliKind::OpenCode => parse_opencode(out, structured),
    };
    match parsed {
        Ok((text, answered_by)) => {
            clear_account_limit(binary, account);
            Ok(CliAnswer {
                text,
                model: if answered_by.is_empty() {
                    model.trim().to_string()
                } else {
                    answered_by
                },
                elapsed,
            })
        }
        Err(why) => {
            let detail = if why.is_empty() {
                format!("exit {status}: {}", errtext.trim())
            } else {
                why
            };
            let all = format!("{detail}\n{errtext}");
            let event = match kind {
                CliKind::Claude => claude_limit(out),
                CliKind::Codex | CliKind::Copilot | CliKind::OpenCode => None,
            };
            let failure = if event.is_some() {
                CliFailure::Limit
            } else {
                classify(&all)
            };
            let mut e = CliError {
                kind,
                failure,
                detail: shorten(&detail),
                resets_at: None,
                held: false,
            };
            if failure == CliFailure::Limit {
                let named = event
                    .flatten()
                    .or_else(|| reset_from_text(&all, chrono::Local::now()));
                e.resets_at = Some(note_limit(binary, account, named));
                log::warn!(
                    "{} usage limit ({}): resting until {} ({})",
                    kind.label(),
                    account_name(account),
                    e.resets_at.unwrap_or_default(),
                    if named.is_some() {
                        "the reset it named"
                    } else {
                        "no reset named; a guess"
                    }
                );
            }
            Err(anyhow!(e))
        }
    }
}

/// A Claude Code process started ahead of its one request, waiting for it
/// on stdin (`--input-format stream-json`): the CLI's start and sign-in
/// (about 0.5 s) happen before the text exists, so a short request is
/// answered in the time the model takes. Measured 3.12.2026 for a dictation
/// cleanup step of ~64 words: 1.2–1.3 s started ahead, 1.65 s started with
/// the request, 2.2–2.7 s with `claude -p` and the text as argument
/// (`docs/research/dictation-2s-2026-12.md`). One request per process, so
/// no step sees another's text. Dropping it stops the process.
pub struct Waiting {
    kind: CliKind,
    binary: PathBuf,
    model: String,
    /// The login it runs under ([`accounts`]).
    account: Option<PathBuf>,
    /// For asking another login when this one is at its limit.
    system: String,
    child: Option<std::process::Child>,
    started: Instant,
    _scratch: Scratch,
}

impl Waiting {
    /// Starts the CLI for one request under `system`; `req.prompt` is
    /// ignored (it comes with [`ask`](Self::ask)). Claude Code only, no
    /// schema, no agent.
    pub fn start(req: &CliRequest) -> Result<Self> {
        if req.kind != CliKind::Claude || req.agent.is_some() || req.schema.is_some() {
            return Err(err(
                req.kind,
                CliFailure::Failed,
                "a waiting process is for plain Claude Code requests only",
            ));
        }
        if !req.binary.is_file() {
            return Err(err(
                req.kind,
                CliFailure::Missing,
                req.binary.display().to_string(),
            ));
        }
        let Some(account) = writing_account(req.kind, req.binary) else {
            return Err(anyhow!(CliError {
                kind: req.kind,
                failure: CliFailure::Limit,
                detail: "not asked while its usage limit holds".into(),
                resets_at: limited_until(req.kind, req.binary),
                held: true,
            }));
        };
        let scratch = Scratch::new()?;
        let mut cmd = command(req, &scratch.0, account.as_deref())?;
        cmd.args(["--input-format", "stream-json"]);
        let child = cmd
            .spawn()
            .map_err(|e| err(req.kind, CliFailure::Missing, e.to_string()))?;
        Ok(Self {
            kind: req.kind,
            binary: req.binary.to_path_buf(),
            model: req.model.trim().to_string(),
            account,
            system: req.system.to_string(),
            child: Some(child),
            started: Instant::now(),
            _scratch: scratch,
        })
    }

    /// How long the process has been waiting.
    pub fn age(&self) -> Duration {
        self.started.elapsed()
    }

    /// Sends `prompt` and waits up to `timeout` for the answer. A usage limit
    /// is noted as with [`run`], and the request goes to the next login
    /// that isn't at its limit, if there is one.
    pub fn ask(mut self, prompt: &str, timeout: Duration) -> Result<CliAnswer> {
        // Skipped when another request found this login's limit since it
        // started.
        let mut hit_here = false;
        if account_limited_until(&self.binary, self.account.as_deref()).is_none() {
            match self.ask_here(prompt, timeout) {
                Ok(a) => return Ok(a),
                Err(e)
                    if e.downcast_ref::<CliError>()
                        .is_none_or(|c| c.failure != CliFailure::Limit) =>
                {
                    return Err(e)
                }
                Err(_) => hit_here = true,
            }
        }
        let req = CliRequest {
            kind: self.kind,
            binary: &self.binary,
            model: &self.model,
            system: &self.system,
            prompt,
            schema: None,
            timeout,
            background: false,
            agent: None,
        };
        run(&req).map_err(|e| {
            // This login's limit was hit now: not one the host heard of.
            match e.downcast_ref::<CliError>() {
                Some(c) if c.held && hit_here => {
                    let mut c = c.clone();
                    c.held = false;
                    anyhow!(c)
                }
                _ => e,
            }
        })
    }

    fn ask_here(&mut self, prompt: &str, timeout: Duration) -> Result<CliAnswer> {
        let asked = Instant::now();
        let mut child = self.child.take().context_missing(self.kind)?;
        let line = serde_json::json!({
            "type": "user",
            "message": {"role": "user", "content": prompt},
        })
        .to_string();
        let mut stdin = child.stdin.take();
        let writer = std::thread::spawn(move || {
            if let Some(s) = stdin.as_mut() {
                let _ = s.write_all(line.as_bytes());
                let _ = s.write_all(b"\n");
            }
            // Dropping closes stdin: one request, then the CLI ends.
        });
        let mut stdout = child.stdout.take();
        let mut stderr = child.stderr.take();
        let out_reader = std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(o) = stdout.as_mut() {
                let _ = o.read_to_string(&mut s);
            }
            s
        });
        let err_reader = std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(o) = stderr.as_mut() {
                let _ = o.read_to_string(&mut s);
            }
            s
        });
        let status = loop {
            if let Some(st) = child.try_wait()? {
                break Some(st);
            }
            if asked.elapsed() >= timeout {
                stop(&mut child);
                break None;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let _ = writer.join();
        let out = out_reader.join().unwrap_or_default();
        let errtext = err_reader.join().unwrap_or_default();
        let Some(status) = status else {
            return Err(err(
                self.kind,
                CliFailure::Timeout,
                format!("stopped after {:.1} s", timeout.as_secs_f64()),
            ));
        };
        answer(
            self.kind,
            &self.binary,
            self.account.as_deref(),
            &self.model,
            &out,
            &errtext,
            &status.to_string(),
            false,
            asked.elapsed(),
        )
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            // Unused: stop it on a thread of its own, nobody waits for it.
            let _ = std::thread::Builder::new()
                .name("cli-stop".into())
                .spawn(move || stop(&mut child));
        }
    }
}

/// A warm GitHub Copilot CLI server kept ready across dictation cleanup and
/// writing-mode turns, with each turn running in a fresh isolated SDK session
/// (no cross-turn context bleed, concurrent turns supported, idle auto-reaped).
pub struct WarmCopilot {
    binary: PathBuf,
    model: String,
    client: sokki_copilot::WarmClient,
}

impl WarmCopilot {
    /// Creates a warm Copilot handle for `binary` and `model` (empty = Copilot
    /// auto/default). Does not spawn the subprocess until [`prime`](Self::prime)
    /// or [`ask`](Self::ask) is called.
    pub fn new(binary: PathBuf, model: String) -> Self {
        let model = model.trim().to_string();
        let env_path = child_path(&binary);
        let client = sokki_copilot::WarmClient::new(
            binary.clone(),
            model.clone(),
            Some(env_path),
            sokki_copilot::DEFAULT_IDLE_TTL,
        );
        Self {
            binary,
            model,
            client,
        }
    }

    /// Creates a permanently closed warm Copilot handle that never spawns a
    /// subprocess. Used when the owning pool has already entered synchronous
    /// exit teardown.
    pub fn new_closed(binary: PathBuf, model: String) -> Self {
        let model = model.trim().to_string();
        let client = sokki_copilot::WarmClient::new_closed(binary.clone(), model.clone());
        Self {
            binary,
            model,
            client,
        }
    }

    /// Starts the Copilot server in the background if it is not already warm
    /// and the account is not currently held at a usage limit.
    pub fn prime(&self) {
        if !self.binary.is_file() {
            return;
        }
        if writing_account(CliKind::Copilot, &self.binary).is_none() {
            return;
        }
        self.client.prime();
    }

    /// Sends one plain-text turn (`system` + `prompt`) on a fresh isolated
    /// session inside the warm server, mapping errors and tracking usage limits
    /// identically to [`run`].
    pub fn ask(&self, system: &str, prompt: &str, timeout: Duration) -> Result<CliAnswer> {
        if !self.binary.is_file() {
            return Err(err(
                CliKind::Copilot,
                CliFailure::Missing,
                self.binary.display().to_string(),
            ));
        }
        let Some(account) = writing_account(CliKind::Copilot, &self.binary) else {
            return Err(anyhow!(CliError {
                kind: CliKind::Copilot,
                failure: CliFailure::Limit,
                detail: "not asked while its usage limit holds".into(),
                resets_at: limited_until(CliKind::Copilot, &self.binary),
                held: true,
            }));
        };
        match self.client.ask(system, prompt, timeout) {
            Ok(ans) => Ok(CliAnswer {
                text: ans.text,
                model: if ans.model.is_empty() {
                    self.model.clone()
                } else {
                    ans.model
                },
                elapsed: ans.elapsed,
            }),
            Err(ce) => Err(anyhow!(map_copilot_error(
                &self.binary,
                account.as_deref(),
                ce,
            ))),
        }
    }

    /// Stops the warm subprocess if it is running.
    pub fn close(&self) {
        self.client.close();
    }

    /// Exit-specific synchronous teardown: cancels in-flight startup, boundedly
    /// drains active requests up to `drain`, and waits until every live child
    /// process tree and scratch directory has been cleaned up.
    pub fn force_close(&self, drain: Duration) {
        self.client.force_close(drain);
    }

    /// Returns `true` if this handle has not finished shutting down every
    /// subprocess it spawned.
    pub fn has_live_process(&self) -> bool {
        self.client.has_live_process()
    }

    /// Binary path this warm client targets.
    pub fn binary(&self) -> &Path {
        &self.binary
    }

    /// Model configured on this warm client.
    pub fn model(&self) -> &str {
        &self.model
    }
}

trait ContextMissing<T> {
    fn context_missing(self, kind: CliKind) -> Result<T>;
}

impl<T> ContextMissing<T> for Option<T> {
    fn context_missing(self, kind: CliKind) -> Result<T> {
        self.ok_or_else(|| err(kind, CliFailure::Failed, "the process is gone"))
    }
}

/// Stops the CLI and everything it started.
fn stop(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        let pgid = child.id().to_string();
        let _ = Command::new("/bin/kill")
            .args(["-TERM", &format!("-{pgid}")])
            .stderr(Stdio::null())
            .status();
        std::thread::sleep(Duration::from_millis(300));
        let _ = Command::new("/bin/kill")
            .args(["-KILL", &format!("-{pgid}")])
            .stderr(Stdio::null())
            .status();
    }
    // Windows: the whole tree (a `.cmd` shim starts `node`, which starts
    // the CLI's helpers).
    #[cfg(windows)]
    {
        let mut kill = Command::new("taskkill");
        kill.args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        no_window(&mut kill);
        let _ = kill.status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Claude Code's `--output-format stream-json` (or `json`): the result
/// object is the last `"type":"result"` line. Returns the answer and the
/// model, or the error text.
fn parse_claude(out: &str, structured: bool) -> std::result::Result<(String, String), String> {
    let objects = || {
        out.lines().rev().filter_map(|l| {
            serde_json::from_str::<Value>(l.trim())
                .ok()
                .filter(|v| v.is_object())
        })
    };
    let v: Value = objects()
        .find(|v| v["type"] == "result")
        .or_else(|| objects().next())
        .or_else(|| serde_json::from_str(out.trim()).ok())
        .ok_or_else(|| first_line(out))?;
    let result = v["result"].as_str().unwrap_or_default();
    if v["is_error"].as_bool().unwrap_or(false)
        || v["subtype"].as_str().is_some_and(|s| s != "success")
    {
        let why = if result.is_empty() {
            v["terminal_reason"].as_str().unwrap_or("error").to_string()
        } else {
            result.to_string()
        };
        return Err(why);
    }
    let model = v["modelUsage"]
        .as_object()
        .and_then(|m| m.keys().next().cloned())
        .unwrap_or_default();
    if structured {
        if let Some(s) = v.get("structured_output").filter(|s| !s.is_null()) {
            return Ok((s.to_string(), model));
        }
    }
    if result.trim().is_empty() {
        return Err("empty answer".into());
    }
    Ok((result.to_string(), model))
}

/// Codex's `exec --json`: one event per line; the answer is the last
/// `agent_message`, an error is `turn.failed` or `error`.
fn parse_codex(out: &str) -> std::result::Result<(String, String), String> {
    let mut answer: Option<String> = None;
    let mut failure: Option<String> = None;
    let mut last_error: Option<String> = None;
    for line in out.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        match v["type"].as_str().unwrap_or_default() {
            "item.completed" if v["item"]["type"] == "agent_message" => {
                answer = v["item"]["text"].as_str().map(str::to_string);
            }
            "turn.failed" => {
                failure = v["error"]["message"].as_str().map(str::to_string);
            }
            "error" => {
                last_error = v["message"].as_str().map(str::to_string);
            }
            _ => {}
        }
    }
    if let Some(f) = failure {
        return Err(f);
    }
    match answer {
        Some(a) if !a.trim().is_empty() => Ok((a, String::new())),
        _ => Err(last_error.unwrap_or_else(|| first_line(out))),
    }
}

/// OpenCode's `run --format json`: one event per line; the answer is the
/// `text` parts after the last `step_start`, an error is an `error` event.
fn parse_opencode(out: &str, structured: bool) -> std::result::Result<(String, String), String> {
    let mut answer = String::new();
    for line in out.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        match v["type"].as_str().unwrap_or_default() {
            "step_start" => answer.clear(),
            "text" => answer.push_str(v["part"]["text"].as_str().unwrap_or_default()),
            "error" => {
                let e = &v["error"];
                let msg = e["message"]
                    .as_str()
                    .or_else(|| e["data"]["message"].as_str())
                    .unwrap_or("error");
                return Err(match e["type"].as_str().or_else(|| e["name"].as_str()) {
                    Some(t) => format!("{t}: {msg}"),
                    None => msg.to_string(),
                });
            }
            _ => {}
        }
    }
    let mut a = answer.trim();
    if structured {
        // A model without a schema option may still fence its JSON.
        if let Some(inner) = a.strip_prefix("```") {
            let inner = inner.trim_start_matches("json");
            a = inner.trim().trim_end_matches("```").trim();
        }
    }
    if a.is_empty() {
        return Err(first_line(out));
    }
    Ok((a.to_string(), String::new()))
}

fn first_line(s: &str) -> String {
    s.lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("no output")
        .to_string()
}

/// One login's state, as the CLI reports it without spending tokens.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuthStatus {
    pub logged_in: bool,
    /// The account's address (Claude Code only).
    pub email: Option<String>,
    /// "max", "pro", … (Claude Code only).
    pub plan: Option<String>,
}

/// Whether the CLI is signed in, asked without spending tokens:
/// `claude auth status` (JSON, `loggedIn`) or `codex login status` (exit
/// code). `None` when the CLI couldn't be asked. The default login.
pub fn logged_in(kind: CliKind, binary: &Path) -> Option<bool> {
    auth_status(kind, binary, None).map(|a| a.logged_in)
}

/// [`logged_in`] for one login ([`accounts`]), with its address and plan.
/// Reads only what the CLI prints, never its credentials.
pub fn auth_status(kind: CliKind, binary: &Path, account: Option<&Path>) -> Option<AuthStatus> {
    if kind == CliKind::Copilot {
        let env_path = child_path(binary);
        return sokki_copilot::auth_status_with_path(binary, Some(&env_path))
            .ok()
            .map(|a| AuthStatus {
                logged_in: a.logged_in,
                email: a.login,
                plan: a.auth_type,
            });
    }
    let mut cmd = Command::new(binary);
    match kind {
        CliKind::Claude => cmd.args(["auth", "status", "--json"]),
        CliKind::Codex => cmd.args(["login", "status"]),
        // Handled above via `sokki-copilot`.
        CliKind::Copilot => return None,
        // Many providers, each signed in its own way: no one answer.
        CliKind::OpenCode => return None,
    };
    for v in CLAUDE_SESSION_VARS {
        cmd.env_remove(v);
    }
    if kind == CliKind::Claude {
        set_account(&mut cmd, account);
    }
    let scratch = Scratch::new().ok()?;
    cmd.env("PATH", child_path(binary))
        .current_dir(&scratch.0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    let mut child = cmd.spawn().ok()?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if started.elapsed() < Duration::from_secs(15) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let mut out = String::new();
    if let Some(mut o) = child.stdout.take() {
        let _ = o.read_to_string(&mut out);
    }
    match kind {
        CliKind::Claude => {
            let v = serde_json::from_str::<Value>(out.trim()).ok();
            let text = |k: &str| {
                v.as_ref()
                    .and_then(|v| v[k].as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            };
            Some(AuthStatus {
                logged_in: v
                    .as_ref()
                    .and_then(|v| v["loggedIn"].as_bool())
                    .unwrap_or(status.success()),
                email: text("email"),
                plan: text("subscriptionType"),
            })
        }
        CliKind::Codex => Some(AuthStatus {
            logged_in: status.success(),
            ..Default::default()
        }),
        CliKind::Copilot | CliKind::OpenCode => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_mode_allows_its_folder_and_named_commands_only() {
        let dir = Path::new("/tmp/sokki-ws");
        let a = Agent {
            dir,
            commands: &["sokki search", "sokki get"],
            path_first: None,
            flags: None,
        };
        let args = claude_agent_args(&a);
        let allowed = &args[args.iter().position(|x| x == "--allowedTools").unwrap() + 1];
        assert_eq!(
            allowed,
            "Read(//tmp/sokki-ws/**),Edit(//tmp/sokki-ws/**),Bash(sokki search:*),Bash(sokki get:*)"
        );
        let mode = &args[args.iter().position(|x| x == "--permission-mode").unwrap() + 1];
        assert_eq!(
            mode, "dontAsk",
            "anything not allowed is refused, never asked"
        );
        let req = CliRequest {
            kind: CliKind::OpenCode,
            binary: Path::new("/bin/true"),
            model: "",
            system: "",
            prompt: "",
            schema: None,
            timeout: Duration::from_secs(1),
            background: false,
            agent: Some(a),
        };
        assert!(
            command(&req, dir, None).is_err(),
            "OpenCode has no agent mode"
        );
    }

    #[test]
    fn flags_split_like_a_shell() {
        assert_eq!(
            split_flags(
                r#"--a b  --allowedTools "Read(./**),Bash(sokki get:*)" -c web_search=\"x\" 'c d'"#
            )
            .unwrap(),
            [
                "--a",
                "b",
                "--allowedTools",
                "Read(./**),Bash(sokki get:*)",
                "-c",
                "web_search=\"x\"",
                "c d"
            ]
        );
        assert!(split_flags("--x \"open").is_err());
        assert_eq!(split_flags("  ").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn sokkis_flags_keep_the_agent_in_its_folder() {
        let claude = split_flags(&default_agent_flags(CliKind::Claude, &["sokki get"])).unwrap();
        assert_eq!(
            claude,
            [
                "--tools",
                "Read,Edit,Write,Bash",
                "--permission-mode",
                "dontAsk",
                "--allowedTools",
                "Read(./**),Edit(./**),Bash(sokki get:*)"
            ]
        );
        let codex = split_flags(&default_agent_flags(CliKind::Codex, &[])).unwrap();
        assert_eq!(
            codex,
            [
                "--sandbox",
                "workspace-write",
                "-c",
                "web_search=\"disabled\""
            ]
        );
    }

    fn argv(req: &CliRequest) -> Vec<String> {
        let c = command(req, Path::new("/tmp"), None).unwrap();
        c.get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn the_persons_own_flags_replace_sokkis_and_nothing_else() {
        let own = vec![
            "--permission-mode".to_string(),
            "bypassPermissions".to_string(),
        ];
        let dir = Path::new("/tmp/sokki-ws");
        let mut req = CliRequest {
            kind: CliKind::Claude,
            binary: Path::new("/bin/true"),
            model: "sonnet",
            system: "S",
            prompt: "P",
            schema: None,
            timeout: Duration::from_secs(1),
            background: false,
            agent: Some(Agent {
                dir,
                commands: &["sokki get"],
                path_first: None,
                flags: Some(&own),
            }),
        };
        let a = argv(&req);
        assert!(a.contains(&"bypassPermissions".to_string()));
        assert!(!a.contains(&"--allowedTools".to_string()));
        assert!(!a.contains(&"dontAsk".to_string()));
        for kept in [
            "--strict-mcp-config",
            "--no-session-persistence",
            "--output-format",
        ] {
            assert!(a.contains(&kept.to_string()), "{kept} stays Sokki's");
        }
        let codex_own = vec!["--sandbox".to_string(), "danger-full-access".to_string()];
        req.kind = CliKind::Codex;
        req.agent = Some(Agent {
            dir,
            commands: &[],
            path_first: None,
            flags: Some(&codex_own),
        });
        let a = argv(&req);
        assert!(a.contains(&"danger-full-access".to_string()));
        assert!(!a.contains(&"workspace-write".to_string()));
        assert!(!a.contains(&"web_search=\"disabled\"".to_string()));
        assert!(a.contains(&"approval_policy=\"never\"".to_string()));
        req.agent = Some(Agent {
            dir,
            commands: &[],
            path_first: None,
            flags: None,
        });
        let a = argv(&req);
        assert!(a.contains(&"workspace-write".to_string()));
        assert!(a.contains(&"web_search=\"disabled\"".to_string()));
    }

    #[test]
    fn errors_are_sorted_by_what_the_person_can_do() {
        assert_eq!(
            classify("Not logged in · Please run /login"),
            CliFailure::LoggedOut
        );
        assert_eq!(
            classify("unexpected status 401 Unauthorized: Missing bearer or basic authentication"),
            CliFailure::LoggedOut
        );
        assert_eq!(
            classify("Claude AI usage limit reached|1764500000"),
            CliFailure::Limit
        );
        assert_eq!(
            classify("You've hit your usage limit. Upgrade to Pro"),
            CliFailure::Limit
        );
        assert_eq!(
            classify("The 'x' model is not supported when using Codex with a ChatGPT account."),
            CliFailure::Failed
        );
        // The forms the CLIs print today (docs/research/cli-subscription-limits-2026-12.md).
        for limit in [
            "You've hit your session limit · resets 2:40pm (Europe/Istanbul)",
            "You've hit your weekly limit · resets 6pm (Europe/Paris)",
            "You've hit your Opus limit · resets Dec 3, 9am",
            "You\u{2019}ve hit your usage limit. Upgrade to Pro (https://chatgpt.com/explore/pro), visit https://chatgpt.com/settings/usage to purchase more credits or try again at 3:05 PM.",
            "Quota exceeded. Check your plan and billing details.",
            "exceeded retry limit, last status: 429 Too Many Requests, request id: x",
            "API Error: Rate limit reached",
        ] {
            assert_eq!(classify(limit), CliFailure::Limit, "{limit}");
        }
    }

    /// 2 Dec 2026, 14:00 on this computer's clock.
    fn two_pm() -> chrono::DateTime<chrono::Local> {
        use chrono::TimeZone;
        chrono::Local
            .with_ymd_and_hms(2026, 12, 2, 14, 0, 0)
            .earliest()
            .unwrap()
    }

    fn local(y: i32, m: u32, d: u32, h: u32, min: u32) -> i64 {
        use chrono::TimeZone;
        chrono::Local
            .with_ymd_and_hms(y, m, d, h, min, 0)
            .earliest()
            .unwrap()
            .timestamp()
    }

    #[test]
    fn the_reset_time_is_read_from_every_form_the_clis_print() {
        let now = two_pm();
        let cases: [(&str, Option<i64>); 11] = [
            (
                "You've hit your session limit · resets 6pm (Europe/Berlin)",
                Some(local(2026, 12, 2, 18, 0)),
            ),
            (
                "You've hit your session limit · resets 2:40pm",
                Some(local(2026, 12, 2, 14, 40)),
            ),
            // Already past today: tomorrow.
            (
                "You've hit your limit · resets 11am (America/Chicago)",
                Some(local(2026, 12, 3, 11, 0)),
            ),
            (
                "You've hit your weekly limit · resets Dec 5, 9am (Europe/Berlin)",
                Some(local(2026, 12, 5, 9, 0)),
            ),
            (
                "You've hit your weekly limit · resets Jan 2, 2027, 12am",
                Some(local(2027, 1, 2, 0, 0)),
            ),
            (
                "You\u{2019}ve hit your usage limit. … or try again at 3:05 PM.",
                Some(local(2026, 12, 2, 15, 5)),
            ),
            (
                "You\u{2019}ve hit your usage limit. Try again at Dec 3rd, 2026 9:00 AM.",
                Some(local(2026, 12, 3, 9, 0)),
            ),
            (
                "You've hit your usage limit. Try again at 12:30 PM.",
                Some(local(2026, 12, 3, 12, 30)),
            ),
            (
                "Claude AI usage limit reached|1764500000",
                Some(1_764_500_000),
            ),
            (
                "Rate limited. Try again in 2 hours 5 minutes.",
                Some(now.timestamp() + 2 * 3600 + 300),
            ),
            (
                "You\u{2019}ve hit your usage limit. Upgrade to Plus to continue using Codex, or try again later.",
                None,
            ),
        ];
        for (text, want) in cases {
            assert_eq!(reset_from_text(text, now), want, "{text}");
        }
    }

    #[test]
    fn claudes_rate_limit_event_says_when_it_resets() {
        let rejected = concat!(
            r#"{"type":"system","subtype":"init"}"#,
            "\n",
            r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1796842800,"rateLimitType":"five_hour"}}"#,
            "\n",
            r#"{"type":"result","subtype":"success","is_error":true,"result":"You've hit your session limit · resets 6pm"}"#
        );
        assert_eq!(claude_limit(rejected), Some(Some(1_796_842_800)));
        // What a working call sends: allowed, not a limit.
        let allowed = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1796842800,"rateLimitType":"seven_day"}}"#;
        assert_eq!(claude_limit(allowed), None);
        // The result is still found behind the event.
        assert_eq!(
            parse_claude(rejected, false).unwrap_err(),
            "You've hit your session limit · resets 6pm"
        );
    }

    #[test]
    fn a_limit_is_held_until_it_resets_and_cleared_by_an_answer() {
        // Codex: one login, so its limit is the CLI's.
        let bin = Path::new("/test/register/codex");
        let k = CliKind::Codex;
        assert_eq!(limited_until(k, bin), None);
        let now = now_secs();
        // The reset the CLI named.
        assert_eq!(note_limit(bin, None, Some(now + 3600)), now + 3600);
        assert_eq!(limited_until(k, bin), Some(now + 3600));
        // Another binary isn't held.
        assert_eq!(limited_until(k, Path::new("/test/register/other")), None);
        assert!(clear_limit(bin));
        assert_eq!(limited_until(k, bin), None);
        // No reset named: a rest of LIMIT_WAIT.
        let wait = LIMIT_WAIT.as_secs() as i64;
        assert!((note_limit(bin, None, None) - now - wait).abs() <= 2);
        // A reset in the past or absurdly far out is not believed.
        assert!(note_limit(bin, None, Some(now - 10)) <= now_secs() + 60);
        assert!((note_limit(bin, None, Some(now + 30 * 86_400)) - now - wait).abs() <= 2);
        // A rest that has run out holds nothing.
        for (b, _, u) in LIMITS.lock().unwrap().iter_mut() {
            if b == bin {
                *u = now - 1;
            }
        }
        assert_eq!(limited_until(k, bin), None);
    }

    #[test]
    fn each_login_rests_on_its_own_and_the_cli_only_when_all_do() {
        let bin = Path::new("/test/register/claude-two");
        let second = PathBuf::from("/test/register/.claude-second");
        set_claude_dirs(vec![second.clone()]);
        let k = CliKind::Claude;
        let now = now_secs();
        assert_eq!(writing_account(k, bin), Some(None));
        note_limit(bin, None, Some(now + 3600));
        // The default login rests; the second one writes.
        assert_eq!(limited_until(k, bin), None);
        assert_eq!(writing_account(k, bin), Some(Some(second.clone())));
        note_limit(bin, Some(&second), Some(now + 600));
        // Both rest: the CLI rests until the first of them resets.
        assert_eq!(writing_account(k, bin), None);
        assert_eq!(limited_until(k, bin), Some(now + 600));
        clear_account_limit(bin, Some(&second));
        assert_eq!(writing_account(k, bin), Some(Some(second)));
        assert!(clear_limit(bin));
        assert_eq!(writing_account(k, bin), Some(None));
        set_claude_dirs(Vec::new());
    }

    #[test]
    fn opencode_events_give_the_last_steps_text_or_the_error() {
        let ok = r#"{"type":"step_start","part":{}}
{"type":"text","part":{"type":"text","text":"```json\n{\"a\":1}\n```"}}
{"type":"step_finish","part":{"reason":"stop"}}"#;
        assert_eq!(parse_opencode(ok, true).unwrap().0, r#"{"a":1}"#);
        let bad = r#"{"type":"error","error":{"type":"provider.no-route","message":"Model unavailable: google/x"}}"#;
        assert_eq!(
            parse_opencode(bad, false).unwrap_err(),
            "provider.no-route: Model unavailable: google/x"
        );
        assert!(parse_opencode("", false).is_err());
    }

    #[test]
    fn a_missing_opencode_fails_cleanly() {
        let e = run(&CliRequest {
            kind: CliKind::OpenCode,
            binary: Path::new("/nonexistent/opencode"),
            model: "google/gemini-4-neon",
            system: "s",
            prompt: "p",
            schema: None,
            timeout: Duration::from_secs(5),
            background: false,
            agent: None,
        })
        .unwrap_err();
        let c = e.downcast_ref::<CliError>().unwrap();
        assert_eq!(c.failure, CliFailure::Missing);
        assert_eq!(c.kind, CliKind::OpenCode);
    }

    #[test]
    fn claude_json_gives_the_structured_answer_and_the_model() {
        let out = r#"{"type":"result","subtype":"success","is_error":false,"result":"{\"a\":1}","structured_output":{"a":1},"modelUsage":{"claude-sonnet-5-5":{}}}"#;
        let (text, model) = parse_claude(out, true).unwrap();
        assert_eq!(text, r#"{"a":1}"#);
        assert_eq!(model, "claude-sonnet-5-5");
        let (text, _) = parse_claude(out, false).unwrap();
        assert_eq!(text, r#"{"a":1}"#);
        let bad = r#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in · Please run /login","terminal_reason":"api_error"}"#;
        assert_eq!(
            parse_claude(bad, true).unwrap_err(),
            "Not logged in · Please run /login"
        );
    }

    #[test]
    fn codex_jsonl_gives_the_last_message_or_the_failure() {
        let ok = "{\"type\":\"thread.started\"}\n{\"type\":\"item.completed\",\"item\":{\"type\":\"reasoning\",\"text\":\"hm\"}}\n{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"OK\"}}\n{\"type\":\"turn.completed\"}";
        assert_eq!(parse_codex(ok).unwrap().0, "OK");
        let bad = "{\"type\":\"error\",\"message\":\"Reconnecting... 1/5\"}\n{\"type\":\"turn.failed\",\"error\":{\"message\":\"unexpected status 401 Unauthorized\"}}";
        assert_eq!(
            parse_codex(bad).unwrap_err(),
            "unexpected status 401 Unauthorized"
        );
    }

    #[test]
    #[cfg(not(windows))]
    fn the_childs_path_finds_node_next_to_the_cli() {
        let p = child_path(Path::new("/opt/homebrew/bin/codex"));
        assert!(p.split(':').any(|d| d == "/usr/bin"));
        assert!(!p.contains("::"));
    }

    #[test]
    fn copilot_kind_missing_binary_and_limit_cooldown_work_cleanly() {
        assert_eq!(CliKind::Copilot.binary(), "copilot");
        assert_eq!(CliKind::Copilot.label(), "GitHub Copilot");
        assert_eq!(accounts(CliKind::Copilot), vec![None]);

        let missing = run(&CliRequest {
            kind: CliKind::Copilot,
            binary: Path::new("/nonexistent/copilot"),
            model: "",
            system: "s",
            prompt: "p",
            schema: None,
            timeout: Duration::from_secs(5),
            background: false,
            agent: None,
        })
        .unwrap_err();
        let c = missing.downcast_ref::<CliError>().unwrap();
        assert_eq!(c.failure, CliFailure::Missing);
        assert_eq!(c.kind, CliKind::Copilot);

        // Default Copilot agent flags round-trip through split_flags and carry safety defaults.
        let copilot_flags = default_agent_flags(CliKind::Copilot, &["sokki search", "sokki get"]);
        assert!(copilot_flags.contains("--workspace-only"));
        assert!(copilot_flags.contains("--deny-urls"));
        assert!(copilot_flags.contains("sokki search,sokki get"));
        assert!(split_flags(&copilot_flags).is_ok());

        // Agent mode rejects invalid custom flags cleanly before spawning.
        let bad_flags = vec!["--unknown-flag".to_string()];
        let agent_err = run_copilot(
            &CliRequest {
                kind: CliKind::Copilot,
                binary: Path::new("/bin/true"),
                model: "",
                system: "s",
                prompt: "p",
                schema: None,
                timeout: Duration::from_secs(5),
                background: false,
                agent: Some(Agent {
                    dir: Path::new("/tmp"),
                    commands: &[],
                    path_first: None,
                    flags: Some(&bad_flags),
                }),
            },
            None,
        )
        .unwrap_err();
        assert_eq!(
            agent_err.downcast_ref::<CliError>().unwrap().failure,
            CliFailure::Failed
        );

        // WarmCopilot reports Missing on nonexistent binary and honors LIMITS holds.
        let missing_warm = WarmCopilot::new(PathBuf::from("/nonexistent/copilot-warm"), "".into());
        let warm_err = missing_warm
            .ask("s", "p", Duration::from_secs(5))
            .unwrap_err();
        assert_eq!(
            warm_err.downcast_ref::<CliError>().unwrap().failure,
            CliFailure::Missing
        );

        // Limit mapping registers cooldown in LIMITS, honored by WarmCopilot too.
        let exe = std::env::current_exe().unwrap();
        let bin = exe.as_path();
        let now = now_secs();
        let ce = map_copilot_error(
            bin,
            None,
            sokki_copilot::CopilotError {
                failure: sokki_copilot::FailureKind::Limit,
                detail: "429 Too Many Requests".into(),
                resets_at: Some(now + 1800),
            },
        );
        assert_eq!(ce.failure, CliFailure::Limit);
        assert_eq!(ce.resets_at, Some(now + 1800));
        assert_eq!(limited_until(CliKind::Copilot, bin), Some(now + 1800));
        let limited_warm = WarmCopilot::new(bin.to_path_buf(), "".into());
        let held_err = limited_warm
            .ask("s", "p", Duration::from_secs(5))
            .unwrap_err();
        let held_cli = held_err.downcast_ref::<CliError>().unwrap();
        assert_eq!(held_cli.failure, CliFailure::Limit);
        assert!(held_cli.held);
        assert!(clear_limit(bin));
        assert_eq!(limited_until(CliKind::Copilot, bin), None);
    }

    #[cfg(unix)]
    #[test]
    fn warm_copilot_ok_does_not_clear_concurrent_cooldown() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "sokki-warm-copilot-cooldown-race-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let entered = dir.join("entered");
        let release = dir.join("release");
        let bin = dir.join("mock-copilot-race");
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
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"message": "pong", "timestamp": 0, "protocolVersion": 4}}}})
    elif method == "connect":
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "protocolVersion": 4, "version": "1.0.128-mock"}}}})
    elif method == "session.create":
        sid = params.get("sessionId") or "s-1"
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"sessionId": sid}}}})
    elif method == "session.sendAndWait":
        open({entered:?}, "w").close()
        while not os.path.exists({release:?}):
            time.sleep(0.02)
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"aborted": False, "messageId": "m-1", "response": {{"id": "e1", "timestamp": "2026-12-16T00:00:00Z", "type": "assistant.message", "data": {{"messageId": "m-1", "content": "ok-reply", "model": "gpt-5.4"}}}}}}}})
    elif mid is not None:
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "success": True}}}})
"#,
            entered = entered.to_string_lossy().as_ref(),
            release = release.to_string_lossy().as_ref(),
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        clear_limit(&bin);
        let warm = std::sync::Arc::new(WarmCopilot::new(bin.clone(), String::new()));
        let warm_bg = std::sync::Arc::clone(&warm);
        let t = std::thread::spawn(move || warm_bg.ask("sys", "turn", Duration::from_secs(10)));

        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !entered.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(entered.exists(), "in-flight ask did not reach server");

        // Another concurrent turn records a rate limit while `t` is still in flight.
        let future = now_secs() + 300;
        let account = writing_account(CliKind::Copilot, &bin).unwrap();
        let until = note_limit(&bin, account.as_deref(), Some(future));
        assert_eq!(limited_until(CliKind::Copilot, &bin), Some(until));

        // Release `t` so it completes with Ok: the cooldown must still hold!
        std::fs::write(&release, "go").unwrap();
        let ans = t.join().unwrap().expect("in-flight ask ok");
        assert_eq!(ans.text, "ok-reply");
        assert_eq!(
            limited_until(CliKind::Copilot, &bin),
            Some(until),
            "completing an in-flight WarmCopilot::ask must not clear a concurrent cooldown"
        );

        warm.close();
        clear_limit(&bin);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "requires an installed, signed-in copilot CLI"]
    fn live_copilot_structured_summary_probe() {
        let bin = Path::new("/opt/homebrew/bin/copilot");
        assert!(bin.is_file(), "copilot binary missing at {}", bin.display());
        let auth = auth_status(CliKind::Copilot, bin, None).expect("auth_status");
        assert!(auth.logged_in, "copilot CLI must be signed in");

        let models = copilot_models(bin).expect("copilot_models");
        assert!(!models.is_empty(), "expected non-empty model list");

        let schema = serde_json::json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["title", "action_count"],
            "properties": {
                "title": { "type": "string" },
                "action_count": { "type": "integer" }
            }
        });
        let ans = run(&CliRequest {
            kind: CliKind::Copilot,
            binary: bin,
            model: "",
            system: "Return ONLY JSON matching the provided schema.",
            prompt: "Synthetic notes: Sam and Pat agreed to ship widget v2 on Friday. Action: Pat updates the checklist.",
            schema: Some(&schema),
            timeout: Duration::from_secs(60),
            background: false,
            agent: None,
        })
        .expect("live copilot structured run");
        let parsed: Value = serde_json::from_str(&ans.text).expect("valid JSON");
        assert!(parsed["title"].is_string());
        assert!(parsed["action_count"].is_i64());
    }
}

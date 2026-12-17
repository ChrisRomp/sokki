//! "Neuer Workflow": the person describes what Sokki should do, their own
//! Claude Code, Codex, or GitHub Copilot writes it as a hook in hooks.toml
//! (switched off), validates it with `sokki hooks list`, and answers with a
//! card. The person tests and switches it on (design E2, Robin 2026-12-02;
//! like Make's Maia, the builder never switches anything on itself).
//!
//! Stateless: each turn sends the whole conversation again, so nothing is
//! kept in the CLI's sessions.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

use meeting_core::cli_llm::{self, Agent, CliKind, CliRequest};

use super::{set_enabled, TASKS_HOOK};
use crate::hooks::config;

/// The guide the agent follows: HOOKS.md, as shipped with this build.
const HOOKS_GUIDE: &str = include_str!("../../../../HOOKS.md");

/// Commands the builder may run in the hooks folder.
///
/// Only non-executing `sokki hooks` subcommands (`list`, `log`, `--help`) are
/// permitted here: `sokki hooks run` and `sokki hooks test` execute arbitrary
/// shell commands from `hooks.toml` in child subprocesses outside the agent's
/// containment policy.
pub const COMMANDS: [&str; 8] = [
    "sokki hooks list",
    "sokki hooks log",
    "sokki hooks --help",
    "sokki search",
    "sokki meetings",
    "sokki tasks",
    "chmod +x",
    "ls",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Msg {
    /// "user" or "agent".
    pub role: String,
    pub text: String,
}

/// The workflow the agent wrote, as the card shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Card {
    /// The hook's name in hooks.toml.
    pub name: String,
    pub title: String,
    pub when: String,
    pub then: String,
    /// Where data goes: "Anthropic", "HubSpot"; empty: stays on the Mac.
    pub data_to: Vec<String>,
    pub tested: bool,
    pub test_summary: String,
    /// The hook's event, from hooks.toml (filled in by Sokki).
    #[serde(default)]
    pub on: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub text: String,
    pub card: Option<Card>,
    pub agent: String,
    pub seconds: f64,
}

fn schema() -> Value {
    let s = json!({"type": "string"});
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["reply", "workflow"],
        "properties": {
            "reply": s,
            "workflow": {
                "type": "object",
                "additionalProperties": false,
                "required": ["name", "title", "when", "then", "data_to", "tested", "test_summary"],
                "properties": {
                    "name": s, "title": s, "when": s, "then": s, "test_summary": s,
                    "data_to": {"type": "array", "items": s},
                    "tested": {"type": "boolean"}
                }
            }
        }
    })
}

fn system(language: &str, agent: &str) -> String {
    let mac = format!(
        "You set up workflows for Sokki, a meeting recorder and dictation app on this Mac. \
A workflow is a hook: a [[hook]] in hooks.toml in the current folder, with its script or prompt file next to it. The guide follows below.\n\n\
Rules:\n\
- Add exactly one new hook per request, or change the one you added earlier in this conversation. Never change or remove other hooks, and never the hook named {TASKS_HOOK}.\n\
- Write the new hook with `enabled = false`. The person switches it on in Sokki.\n\
- Files only in the current folder. Scripts honour SOKKI_HOOK_TEST=1: do everything except the real step (no mail, no post, no upload), and print what they would do.\n\
- A step that needs a language model: `claude -p`, `codex exec`, or `copilot` (the person's {agent}, data goes to its maker) or `sokki ask` (local, nothing leaves the Mac). Say which in data_to.\n\
- Logins and keys: never ask for them in the chat and never write them into files. If a service needs one, read it from an environment variable or the macOS keychain (`security find-generic-password`) and say in the reply which one the person has to set.\n\
- Validate `hooks.toml` with `sokki hooks list` and fix any syntax errors. Never execute hooks from the builder: set `tested = false` and tell the person in `test_summary` to run `sokki hooks test NAME` before switching it on. Run nothing else that sends data.\n\
- If the request is unclear, ask one short question instead (workflow.name empty).\n\
- reply: two or three short sentences in {language}, what you built and how you tested it. workflow: the card, in {language}; when/then are one short sentence each; data_to lists who gets data besides the Mac (empty: nobody). When you asked a question, every workflow field is empty.\n\
- Answer with the JSON object only.\n\n\
--- HOOKS.md ---\n{HOOKS_GUIDE}"
    );
    if cfg!(windows) {
        windows_words(&mac)
    } else {
        mac
    }
}

/// The same rules for a Windows PC: hooks run in Git Bash (`exec::shell`),
/// and there is no `security` command for keys. Only the rules change; the
/// guide after them stays as written.
fn windows_words(mac: &str) -> String {
    let (rules, guide) = mac.split_at(mac.find("--- HOOKS.md ---").unwrap_or(mac.len()));
    let rules = rules
        .replace(
            "on this Mac.",
            "on this Windows PC. Hooks run in Git Bash (sh), so scripts are POSIX shell scripts.",
        )
        .replace(
            " or the macOS keychain (`security find-generic-password`)",
            "",
        )
        .replace("the Mac", "the PC");
    rules + guide
}

fn conversation(msgs: &[Msg]) -> String {
    let mut p = String::new();
    for m in msgs {
        let who = if m.role == "user" { "Person" } else { "You" };
        p.push_str(&format!("{who}: {}\n\n", m.text.trim()));
    }
    p.push_str("Your turn.");
    p
}

#[derive(Deserialize)]
struct Answer {
    reply: String,
    workflow: Card,
}

pub struct Builder<'a> {
    pub kind: CliKind,
    pub binary: &'a Path,
    pub model: &'a str,
    pub sokki_dir: Option<&'a Path>,
    /// "German", "English", …
    pub language: &'a str,
    pub timeout: Duration,
}

/// One turn: the agent reads the conversation, edits hooks.toml in
/// `hooks_dir`, tests, answers. The card is checked against the file: a
/// hook that isn't there gives no card, one left switched on is switched
/// off.
pub fn turn(hooks_dir: &Path, msgs: &[Msg], b: &Builder) -> Result<Reply> {
    std::fs::create_dir_all(hooks_dir)?;
    let schema = schema();
    let system = system(b.language, b.kind.label());
    let prompt = conversation(msgs);
    let answer = cli_llm::run(&CliRequest {
        kind: b.kind,
        binary: b.binary,
        model: b.model,
        system: &system,
        prompt: &prompt,
        schema: Some(&schema),
        timeout: b.timeout,
        background: false,
        agent: Some(Agent {
            dir: hooks_dir,
            commands: &COMMANDS,
            path_first: b.sokki_dir,
            flags: None,
        }),
    })?;
    let a: Answer = serde_json::from_str(answer.text.trim())
        .context("the agent's answer is not the JSON Sokki asked for")?;
    let card = check(hooks_dir, a.workflow)?;
    Ok(Reply {
        text: a.reply.trim().to_string(),
        card,
        agent: b.kind.label().to_string(),
        seconds: (answer.elapsed.as_secs_f64() * 10.0).round() / 10.0,
    })
}

/// The card only if its hook is in hooks.toml; switched off if the agent
/// left it on.
pub fn check(hooks_dir: &Path, mut card: Card) -> Result<Option<Card>> {
    if card.name.trim().is_empty() || card.name == TASKS_HOOK {
        return Ok(None);
    }
    let cfg = config::load(hooks_dir)?;
    let Some(hook) = cfg.get(card.name.trim()) else {
        return Ok(None);
    };
    card.on = hook.on.clone();
    if hook.enabled {
        set_enabled(hooks_dir, &hook.name.clone(), false)?;
    }
    Ok(Some(card))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows' rules name the PC and Git Bash, never the Mac or its
    /// keychain; the guide after them is untouched.
    #[test]
    fn windows_rules_name_the_pc() {
        let mac = super::system("German", "Claude Code");
        let win = super::windows_words(&mac);
        let rules = &win[..win.find("--- HOOKS.md ---").unwrap()];
        assert!(rules.contains("Windows PC") && rules.contains("Git Bash"));
        assert!(!rules.contains("Mac") && !rules.contains("security find"));
        assert!(win.ends_with(&mac[mac.find("--- HOOKS.md ---").unwrap()..]));
    }

    fn card(name: &str) -> Card {
        Card {
            name: name.into(),
            title: "CRM".into(),
            when: "Nach Kundengesprächen".into(),
            then: "HubSpot".into(),
            data_to: vec!["HubSpot".into()],
            tested: true,
            test_summary: "ok".into(),
            on: String::new(),
        }
    }

    #[test]
    fn a_card_needs_its_hook_and_comes_back_switched_off() {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let d = std::env::temp_dir().join(format!("sokki-chat-{n}"));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("hooks.toml"),
            "[[hook]]\nname = \"crm\"\non = \"meeting.note_ready\"\nrun = \"./crm.sh\"\n",
        )
        .unwrap();
        assert!(check(&d, card("gibts-nicht")).unwrap().is_none());
        assert!(check(&d, card(TASKS_HOOK)).unwrap().is_none());
        let c = check(&d, card("crm")).unwrap().unwrap();
        assert_eq!(c.on, "meeting.note_ready");
        assert!(!config::load(&d).unwrap().get("crm").unwrap().enabled);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_guide_and_the_rules_go_along() {
        let s = system("German", "Claude Code");
        assert!(s.contains("enabled = false"));
        assert!(
            s.contains("meeting.note_ready"),
            "HOOKS.md is in the prompt"
        );
    }

    #[test]
    fn builder_commands_only_allow_non_executing_hook_subcommands() {
        assert!(COMMANDS.contains(&"sokki hooks list"));
        assert!(COMMANDS.contains(&"sokki hooks log"));
        assert!(COMMANDS.contains(&"sokki hooks --help"));
        assert!(
            !COMMANDS.contains(&"sokki hooks"),
            "bare `sokki hooks` would permit `run`/`test` subprocess execution outside containment"
        );
        assert!(!COMMANDS.iter().any(|c| c.starts_with("sokki hooks run")));
        assert!(!COMMANDS.iter().any(|c| c.starts_with("sokki hooks test")));
    }
}

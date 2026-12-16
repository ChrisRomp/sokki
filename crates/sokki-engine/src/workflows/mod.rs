//! Workflows: what Sokki does by itself after an event, as the Workflows
//! page shows it (card workflows-page, design E2, Robin 2026-12-02).
//!
//! Every workflow that isn't built into the app is a hook in
//! `~/.config/sokki/hooks.toml` (HOOKS.md), so there is one runner, one
//! queue and one log for all of them:
//!
//! - **The person's own hooks**, written by hand or by their agent. The page
//!   switches them on and off by setting `enabled` in hooks.toml ([`set_enabled`]),
//!   keeping every comment and the layout of the file.
//! - **"Aufgaben abarbeiten lassen"** ([`tasks`]), the default: a hook Sokki
//!   writes and manages itself ([`TASKS_HOOK`], [`set_tasks`]). After each
//!   note it hands the person's own tasks to their Claude Code or Codex,
//!   which prepares what it can (a mail, a file) but sends nothing; the
//!   person approves on the page and Sokki sends.
//! - **New workflows by chat** ([`chat`]): the person describes one, their
//!   CLI agent writes the hook (switched off), tries it with
//!   `sokki hooks test`, and the person switches it on.
//!
//! The built-in steps (notes by mail, the Slack huddle, the chat notice)
//! are app settings; the host shows them next to these.

pub mod chat;
pub mod tasks;

use anyhow::{bail, Context, Result};
use std::path::Path;
use toml_edit::{value, ArrayOfTables, DocumentMut, Item, Table};

use crate::hooks::CONFIG_FILE;
use meeting_core::cli_llm::CliKind;

/// The hook Sokki writes for "Aufgaben abarbeiten lassen".
pub const TASKS_HOOK: &str = "sokki-tasks";

/// The `run` line of [`TASKS_HOOK`]. `$SOKKI_BIN` is the `sokki` inside the
/// app, set in every hook's environment.
pub fn tasks_run(kind: CliKind) -> String {
    format!(
        "\"$SOKKI_BIN\" workflow tasks --agent {}",
        match kind {
            CliKind::Codex => "codex",
            CliKind::Copilot => "copilot",
            _ => "claude",
        }
    )
}

/// Which agent a [`TASKS_HOOK`] `run` line names.
pub fn tasks_agent(run: &str) -> CliKind {
    if run.contains("--agent codex") {
        CliKind::Codex
    } else if run.contains("--agent copilot") {
        CliKind::Copilot
    } else {
        CliKind::Claude
    }
}

fn read(dir: &Path) -> Result<DocumentMut> {
    let path = dir.join(CONFIG_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| path.display().to_string()),
    };
    text.parse::<DocumentMut>()
        .with_context(|| format!("{} is not valid TOML", path.display()))
}

/// Writes the file, but only if Sokki can still read it as hooks: a change
/// that would break the file is refused, and the old file stays.
fn write(dir: &Path, doc: &DocumentMut) -> Result<()> {
    let text = doc.to_string();
    crate::hooks::config::parse(&text, dir)?;
    std::fs::create_dir_all(dir)?;
    let path = dir.join(CONFIG_FILE);
    let tmp = dir.join(format!(".{CONFIG_FILE}.sokki-tmp"));
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

fn hooks_mut(doc: &mut DocumentMut) -> Result<&mut ArrayOfTables> {
    if !doc.contains_key("hook") {
        doc.insert("hook", Item::ArrayOfTables(ArrayOfTables::new()));
    }
    doc["hook"]
        .as_array_of_tables_mut()
        .context("hooks.toml: `hook` must be a list of [[hook]] tables")
}

fn find<'a>(hooks: &'a mut ArrayOfTables, name: &str) -> Option<&'a mut Table> {
    hooks
        .iter_mut()
        .find(|t| t.get("name").and_then(|v| v.as_str()) == Some(name))
}

/// Each hook's entry as it stands in hooks.toml, by name: `[[hook]]` and
/// its lines, comments before it left out. The Workflows page shows it
/// under the hook's gear (design G, Robin 3.12.2026).
pub fn entries(dir: &Path) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    let Ok(doc) = read(dir) else {
        return out;
    };
    let Some(hooks) = doc.get("hook").and_then(|h| h.as_array_of_tables()) else {
        return out;
    };
    for t in hooks.iter() {
        let Some(name) = t.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let width = t.iter().map(|(k, _)| k.len()).max().unwrap_or(0);
        let mut text = String::from("[[hook]]");
        for (k, v) in t.iter() {
            let v = v.to_string();
            text.push_str(&format!("\n{k:<width$} = {}", v.trim()));
        }
        out.insert(name.to_string(), text);
    }
    out
}

/// Switches the hook `name` on or off (`enabled` in hooks.toml).
pub fn set_enabled(dir: &Path, name: &str, on: bool) -> Result<()> {
    let mut doc = read(dir)?;
    let hooks = hooks_mut(&mut doc)?;
    let Some(t) = find(hooks, name) else {
        bail!("no hook called {name:?} in hooks.toml");
    };
    if on {
        // On is the default; leave no `enabled = true` behind.
        t.remove("enabled");
    } else {
        t.insert("enabled", value(false));
    }
    write(dir, &doc)
}

/// Turns "Aufgaben abarbeiten lassen" on (adding its hook if needed) with
/// `kind` as the agent, or off. Off keeps the hook, switched off, so the
/// person sees it come back as it was.
pub fn set_tasks(dir: &Path, on: bool, kind: CliKind) -> Result<()> {
    let mut doc = read(dir)?;
    let hooks = hooks_mut(&mut doc)?;
    match find(hooks, TASKS_HOOK) {
        Some(t) => {
            t.insert("run", value(tasks_run(kind)));
            if on {
                t.remove("enabled");
            } else {
                t.insert("enabled", value(false));
            }
        }
        None => {
            let mut t = Table::new();
            t.decor_mut().set_prefix(
                "\n# \"Aufgaben abarbeiten lassen\" (Sokki › Workflows). Sokki writes this\n\
                 # hook; switch it on and off there. Your own tasks go to your agent,\n\
                 # which prepares but sends nothing; you approve in Sokki.\n",
            );
            t.insert("name", value(TASKS_HOOK));
            t.insert("on", value("meeting.note_ready"));
            t.insert("run", value(tasks_run(kind)));
            t.insert("timeout", value("20m"));
            if !on {
                t.insert("enabled", value(false));
            }
            hooks.push(t);
        }
    }
    write(dir, &doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINE: &str = "# my hooks, in git\n\n[[hook]]\nname = \"notes-to-git\" # commits\non   = \"meeting.note_ready\"\nrun  = \"./notes-to-git.sh\"\n";

    fn dir_with(text: &str) -> tempdir::Dir {
        let d = tempdir::Dir::new();
        std::fs::write(d.path().join(CONFIG_FILE), text).unwrap();
        d
    }

    mod tempdir {
        pub struct Dir(std::path::PathBuf);
        impl Dir {
            pub fn new() -> Self {
                let n = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos();
                let p = std::env::temp_dir().join(format!(
                    "sokki-wf-{}-{n}-{:?}",
                    std::process::id(),
                    std::thread::current().id()
                ));
                std::fs::create_dir_all(&p).unwrap();
                Dir(p)
            }
            pub fn path(&self) -> &std::path::Path {
                &self.0
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    fn text(d: &tempdir::Dir) -> String {
        std::fs::read_to_string(d.path().join(CONFIG_FILE)).unwrap()
    }

    #[test]
    fn switching_a_hook_keeps_comments_and_layout() {
        let d = dir_with(MINE);
        set_enabled(d.path(), "notes-to-git", false).unwrap();
        let t = text(&d);
        assert!(t.starts_with("# my hooks, in git\n"));
        assert!(t.contains("name = \"notes-to-git\" # commits"));
        assert!(t.contains("run  = \"./notes-to-git.sh\""));
        let cfg = crate::hooks::config::load(d.path()).unwrap();
        assert!(!cfg.get("notes-to-git").unwrap().enabled);
        set_enabled(d.path(), "notes-to-git", true).unwrap();
        assert_eq!(text(&d), MINE, "on again: the file is as it was");
    }

    #[test]
    fn an_unknown_hook_is_refused_and_the_file_stays() {
        let d = dir_with(MINE);
        assert!(set_enabled(d.path(), "nope", false).is_err());
        assert_eq!(text(&d), MINE);
    }

    #[test]
    fn the_tasks_hook_is_added_once_and_switched() {
        let d = dir_with(MINE);
        set_tasks(d.path(), true, CliKind::Claude).unwrap();
        set_tasks(d.path(), true, CliKind::Codex).unwrap();
        let cfg = crate::hooks::config::load(d.path()).unwrap();
        assert_eq!(cfg.hooks.len(), 2);
        let h = cfg.get(TASKS_HOOK).unwrap();
        assert!(h.enabled);
        assert_eq!(h.on, "meeting.note_ready");
        assert_eq!(tasks_agent(&h.run), CliKind::Codex);
        set_tasks(d.path(), true, CliKind::Copilot).unwrap();
        let cfg = crate::hooks::config::load(d.path()).unwrap();
        assert_eq!(cfg.hooks.len(), 2);
        let h = cfg.get(TASKS_HOOK).unwrap();
        assert!(h.enabled);
        assert_eq!(tasks_agent(&h.run), CliKind::Copilot);
        assert!(h.run.contains("--agent copilot"));
        set_tasks(d.path(), false, CliKind::Copilot).unwrap();
        let cfg = crate::hooks::config::load(d.path()).unwrap();
        let h = cfg.get(TASKS_HOOK).unwrap();
        assert!(!h.enabled);
        assert_eq!(tasks_agent(&h.run), CliKind::Copilot);
        assert!(text(&d).contains("# my hooks, in git"));
    }

    #[test]
    fn each_hook_shows_as_it_stands_in_the_file() {
        let d = dir_with(
            "# my hooks\n[[hook]]\nname = \"notes-to-git\"   # nightly\non = \"meeting.note_ready\"\nrun = \"./notes-to-git.sh\"\nscope = [\"summary\", \"tasks\"]\n",
        );
        let e = entries(d.path());
        assert_eq!(
            e["notes-to-git"],
            "[[hook]]\nname  = \"notes-to-git\"   # nightly\non    = \"meeting.note_ready\"\nrun   = \"./notes-to-git.sh\"\nscope = [\"summary\", \"tasks\"]"
        );
        assert!(entries(&d.path().join("none")).is_empty());
    }

    #[test]
    fn no_file_yet_gets_one_with_only_the_tasks_hook() {
        let d = tempdir::Dir::new();
        set_tasks(d.path(), true, CliKind::Claude).unwrap();
        let cfg = crate::hooks::config::load(d.path()).unwrap();
        assert_eq!(cfg.hooks.len(), 1);
        assert!(cfg.hooks[0].run.contains("$SOKKI_BIN"));
    }

    #[test]
    fn a_broken_file_is_never_written() {
        let d = dir_with("[[hook]]\nname = \"x\"\non = \"nope\"\nrun = \"true\"\n");
        assert!(set_tasks(d.path(), true, CliKind::Claude).is_err());
        assert!(text(&d).contains("on = \"nope\""));
    }
}

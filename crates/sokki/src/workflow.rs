//! `sokki workflow tasks`: the "Aufgaben abarbeiten lassen" workflow, run by
//! the hook Sokki writes for it (`sokki_engine::workflows`, HOOKS.md). Reads
//! the `meeting.note_ready` event on stdin, hands the person's own tasks to
//! their Claude Code or Codex, and stores what it prepared for approval on
//! the Workflows page. Sends nothing.

use anyhow::{bail, Context, Result};
use meeting_core::cli_llm::CliKind;
use sokki_engine::hooks::HookEvent;
use sokki_engine::workflows::tasks;
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

const HELP: &str = "\
sokki workflow: workflows Sokki runs itself (the Workflows page).

Usage:
  sokki workflow tasks [--agent claude|codex|copilot]
                                                Read a meeting.note_ready event on stdin and let the
                                                agent prepare the person's own tasks (run by the
                                                sokki-tasks hook; SOKKI_HOOK_TEST=1 changes nothing)
  sokki workflow waiting [--json]               What waits for approval
  sokki workflow new [--agent claude|codex|copilot] TEXT
                                                Describe a workflow; the agent writes it into
                                                hooks.toml (switched off) and validates it;
                                                run sokki hooks test NAME before enabling it
";

fn value<'a>(args: &'a [&str], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| *a == flag)
        .and_then(|i| args.get(i + 1).copied())
}

fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("SOKKI_APP_DATA").filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    #[cfg(app_host)]
    return crate::mac::data_dir();
    #[cfg(not(app_host))]
    crate::paths::data_dir()
}

pub fn main(args: &[&str]) -> Result<()> {
    match args.first().copied() {
        Some("tasks") => run_tasks(args),
        Some("waiting") => waiting(args.contains(&"--json")),
        Some("new") => new(args),
        Some("help") | None => {
            print!("{HELP}");
            Ok(())
        }
        Some(other) => bail!("unknown workflow command {other:?}.\n\n{HELP}"),
    }
}

fn run_tasks(args: &[&str]) -> Result<()> {
    let kind = agent_kind(args)?;
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let event: HookEvent =
        serde_json::from_str(input.trim()).context("stdin is not a Sokki hook event")?;
    if event.event != "meeting.note_ready" {
        println!("Nothing to do for {}", event.event);
        return Ok(());
    }
    let user = std::env::var("SOKKI_USER_NAME").unwrap_or_default();
    let own = tasks::own_tasks(&event, &tasks::names_for(&user));
    if own.is_empty() {
        println!("No open tasks for you in {}", event.id);
        return Ok(());
    }
    let test = std::env::var("SOKKI_HOOK_TEST").is_ok_and(|v| v == "1");
    if test {
        println!(
            "Test: {} would prepare {} task(s) of {}:",
            kind.label(),
            own.len(),
            event.id
        );
        for t in &own {
            println!("- {}", t.text);
        }
        return Ok(());
    }
    let binary = sokki_engine::llm::find_cli(kind, "")
        .with_context(|| format!("{} is not installed", kind.label()))?;
    let sokki_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let data = data_dir();
    // The person's prompt and flags (Workflows › gear, `sokki prompt set
    // tasks`); Linux has no such settings yet and runs Sokki's.
    #[cfg(app_host)]
    let (template, flags) = crate::mac::tasks_setup(kind);
    #[cfg(not(app_host))]
    let (template, flags) = (
        tasks::default_prompt(&std::env::var("LANG").unwrap_or_default()).to_string(),
        String::new(),
    );
    let started = std::time::Instant::now();
    let prepared = tasks::run(
        &event,
        &user,
        &data,
        &tasks::Runner {
            kind,
            binary: &binary,
            model: sokki_engine::llm::default_cli_model(kind),
            sokki_dir: sokki_dir.as_deref(),
            timeout: Duration::from_secs(15 * 60),
            template: &template,
            flags: &flags,
        },
    )?;
    match prepared {
        Some(p) => println!(
            "{} prepared {} item(s) for {} in {:.0} s; they wait in Sokki › Workflows.",
            p.agent,
            p.items.len(),
            p.meeting_id,
            started.elapsed().as_secs_f64()
        ),
        None => println!("No open tasks for you in {}", event.id),
    }
    Ok(())
}

fn waiting(json: bool) -> Result<()> {
    let all = tasks::all(&data_dir());
    if json {
        println!("{}", serde_json::to_string_pretty(&all)?);
        return Ok(());
    }
    let mut n = 0;
    for p in &all {
        for i in p
            .items
            .iter()
            .filter(|i| i.status == tasks::Status::Waiting)
        {
            n += 1;
            println!("{} · {} · {}", p.title, i.title, i.summary);
        }
    }
    if n == 0 {
        println!("Nothing waits for you.");
    }
    Ok(())
}

fn agent_kind(args: &[&str]) -> Result<CliKind> {
    match value(args, "--agent").unwrap_or("claude") {
        "claude" => Ok(CliKind::Claude),
        "codex" => Ok(CliKind::Codex),
        "copilot" => Ok(CliKind::Copilot),
        other => bail!("--agent {other:?}: claude, codex, or copilot"),
    }
}

fn new(args: &[&str]) -> Result<()> {
    use sokki_engine::workflows::chat;
    let kind = agent_kind(args)?;
    let mut words = Vec::new();
    let mut skip = false;
    for a in &args[1..] {
        if skip {
            skip = false;
            continue;
        }
        if *a == "--agent" {
            skip = true;
            continue;
        }
        words.push(*a);
    }
    let text = words.join(" ");
    if text.trim().is_empty() {
        bail!("say what the workflow should do: sokki workflow new \"…\"");
    }
    let binary = sokki_engine::llm::find_cli(kind, "")
        .with_context(|| format!("{} is not installed", kind.label()))?;
    let sokki_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let dir = sokki_engine::hooks::default_config_dir();
    let reply = chat::turn(
        &dir,
        &[chat::Msg {
            role: "user".into(),
            text,
        }],
        &chat::Builder {
            kind,
            binary: &binary,
            model: sokki_engine::llm::default_cli_model(kind),
            sokki_dir: sokki_dir.as_deref(),
            language: "the language of the request",
            timeout: Duration::from_secs(10 * 60),
        },
    )?;
    println!("{}", reply.text);
    if let Some(c) = reply.card {
        println!(
            "\n{} ({}, off)\n  When: {}\n  Then: {}\n  Data to: {}\n  Test: {}",
            c.title,
            c.name,
            c.when,
            c.then,
            if c.data_to.is_empty() {
                "nobody, stays on the Mac".to_string()
            } else {
                c.data_to.join(", ")
            },
            c.test_summary
        );
        println!("Switch it on in Sokki › Workflows.");
    }
    Ok(())
}

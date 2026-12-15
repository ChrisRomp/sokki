//! `sokki`: dictation and meeting notes, from the command line. On Linux
//! one binary is the background service, its command line and the
//! processing worker. On the Mac and on Windows (`cfg(app_host)`, build.rs)
//! it is the command line of the app: it talks to the running app over the
//! local socket (`sokki-api`), asks the app for transcriptions, and reads
//! the index (`sokki-index`) directly.

mod args;
mod client;
mod docs;
mod hooks;
mod mcp;
mod memory;
mod paths;
mod source;
// Plain files (meeting.json), also read by `sokki hooks` on the Mac.
mod store;
mod workflow;

// The app's side (macOS and Windows): its files, settings and binaries.
#[cfg(app_host)]
mod mac;

#[cfg(target_os = "linux")]
mod audio;
#[cfg(target_os = "linux")]
mod config;
#[cfg(target_os = "linux")]
mod daemon;
#[cfg(target_os = "linux")]
mod keep_awake;
#[cfg(target_os = "linux")]
mod local;
#[cfg(target_os = "linux")]
mod models;
#[cfg(target_os = "linux")]
mod output;
#[cfg(target_os = "linux")]
mod update;
#[cfg(target_os = "linux")]
mod worker;

use anyhow::{bail, Context, Result};
use api::{MeetingState, Request};
use sokki_api as api;

// No `\` after the opening quote: it would eat the first line's indent.
#[cfg(target_os = "linux")]
const PLATFORM_HELP: &str = "  sokki transcribe FILE [--json]             Any audio or video file to text
  sokki ask [--think] [PROMPT]               Ask the local language model (stdin is appended)
  sokki models install                       Download the speech models
  sokki models list                          The model files (path under ~/.local/share/sokki/models, bytes)
  sokki reload                               Re-read ~/.config/sokki/sokki.toml
  sokki update [--force]                     Install the newest release (asks for your password)
  sokki doctor                               Check the setup
  sokki daemon                               Run the service (systemd does this)
";

#[cfg(app_host)]
const PLATFORM_HELP: &str = "  sokki transcribe FILE [--json]             Any audio or video file to text (waits while a meeting runs)
  sokki ask [--think] [PROMPT]               Ask the local language model (stdin is appended)
  sokki config [KEY [VALUE]]                 List, show or change a setting (CONFIG.md)
";

const HELP: &str = "\
sokki: dictation and meeting notes, on your computer.

Usage:
  sokki meeting record|stop|toggle|dismiss   Record a meeting, or answer the question
  sokki meeting delete ID                    Delete a meeting (record and audio; the note stays)
  sokki meeting add-person ID NAME [EMAIL]   Someone who was there but said nothing (macOS)
  sokki meeting remove-person ID NAME        Take them out again
  sokki dictation start|stop|toggle|cancel   Dictate into the focused window
  sokki status [--json]                      What Sokki is doing
  sokki notes [--json] [-n N]                Recent meetings
  sokki open [ID|latest]                     Open a meeting's note
  sokki speakers ID [--json]                 Speakers of a meeting
  sokki name ID SPEAKER NAME [--forget]      Name a speaker (remembers the voice)
  sokki events                               Stream state and hook events as JSON lines
  sokki hooks list|allow|run|test|log        Your own commands on events (HOOKS.md)
  sokki workflow tasks|waiting|new           Workflows Sokki runs itself (HOOKS.md, Workflows page)
  sokki coach profile [--week] [--again] [--html]
                                             The coach's page \"Who you are\" (--week: \"This week\");
                                             a new one when due or --again
  sokki coach prompt [--week] [--json]       That page's prompt (yours, or Sokki's)
  sokki coach prompt [--week] --set < FILE   Replace it (Sokki notes who: SOKKI_BY, Claude, or Terminal)
  sokki coach prompt [--week] --reset        Back to Sokki's prompt
  sokki prompt list [--json]                 Every prompt you can change: yours or Sokki's, who, when
  sokki prompt get NAME [--json] [--full]    One prompt (--full: as the model gets it, Sokki's frame included)
  sokki prompt set NAME < FILE               Replace it (Sokki notes who: SOKKI_BY, Claude, or Terminal)
  sokki prompt reset NAME                    Back to Sokki's (names: summary, coach, coach-week, tasks)
";

/// The commands that read or write the index.
const MEMORY: [&str; 13] = [
    "search",
    "get",
    "meetings",
    "tasks",
    "decisions",
    "people",
    "tag",
    "untag",
    "index",
    "db",
    "sql",
    "note",
    "item",
];

fn print_help() {
    print!(
        "{HELP}{PLATFORM_HELP}\n{}\n{}\n{}",
        docs::HELP,
        memory::HELP,
        mcp::HELP
    );
}

#[cfg(app_host)]
fn memory_env() -> Result<memory::Env> {
    mac::memory_env()
}

#[cfg(target_os = "linux")]
fn memory_env() -> Result<memory::Env> {
    let cfg = config::Config::load(&paths::config_file())?;
    Ok(memory::Env {
        paths: sokki_index::Paths {
            index: paths::data_dir().join("index.sqlite"),
            meetings_dir: paths::meetings_dir(),
            history_db: None,
            user_name: cfg.meetings.user_name.clone(),
            voice_profiles: Some(paths::voice_profiles()),
            tag_rules: Default::default(),
        },
        audit_log: paths::data_dir().join("agent-access.log"),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The service and the worker log their steps; commands for people and
    // agents (transcribe, ask, status …) only warnings.
    let level = match args.first().map(String::as_str) {
        Some("daemon" | "process") => "info",
        _ => "warn",
    };
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(level))
        .format_timestamp(None)
        .init();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    #[cfg(target_os = "linux")]
    if let ["process", id] = words.as_slice() {
        std::process::exit(worker::main(id));
    }
    if let Err(e) = run(&words) {
        eprintln!("sokki: {e:#}");
        std::process::exit(1);
    }
}

fn flag(words: &[&str], f: &str) -> bool {
    words.contains(&f)
}

fn run(words: &[&str]) -> Result<()> {
    if words.first() == Some(&"mcp") && !flag(words, "--help") && !flag(words, "-h") {
        return mcp::run(&memory_env, &words[1..]);
    }
    if let Some(cmd) = words.first() {
        if MEMORY.contains(cmd) && !flag(words, "--help") && !flag(words, "-h") {
            return memory::run(&memory_env()?, words);
        }
    }
    let json = flag(words, "--json");
    let plain: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| !w.starts_with("--"))
        .collect();
    let simple = |req: Request| -> Result<()> {
        client::request(&req)?;
        Ok(())
    };
    match plain.as_slice() {
        #[cfg(target_os = "linux")]
        ["daemon"] => daemon::main(),
        ["hooks", ..] => {
            hooks::main(&words[words.iter().position(|w| *w == "hooks").unwrap_or(0) + 1..])
        }
        ["workflow", ..] => {
            workflow::main(&words[words.iter().position(|w| *w == "workflow").unwrap_or(0) + 1..])
        }
        ["events"] => client::events(),
        ["meeting", "record" | "start"] => simple(Request::MeetingRecord),
        ["meeting", "stop"] => simple(Request::MeetingStop),
        ["meeting", "toggle"] => simple(Request::MeetingToggle),
        ["meeting", "dismiss"] => simple(Request::MeetingDismiss),
        ["meeting", "ask", app] => simple(Request::MeetingAsk {
            app: app.to_string(),
        }),
        ["meeting", "delete", id] => simple(Request::MeetingDelete {
            meeting: id.to_string(),
        }),
        ["meeting", "add-person", id, rest @ ..] if !rest.is_empty() => {
            // Words with an @ are the person's addresses, the rest the name.
            let (emails, name): (Vec<&str>, Vec<&str>) = rest.iter().partition(|w| w.contains('@'));
            if name.is_empty() {
                bail!("sokki meeting add-person ID NAME [EMAIL ...]: the name is missing");
            }
            simple(Request::MeetingAddPerson {
                meeting: id.to_string(),
                name: name.join(" "),
                emails: emails.iter().map(|e| e.to_string()).collect(),
            })
        }
        ["meeting", "remove-person", id, name @ ..] if !name.is_empty() => {
            simple(Request::MeetingRemovePerson {
                meeting: id.to_string(),
                name: name.join(" "),
            })
        }
        ["dictation", "start"] => simple(Request::DictationStart),
        ["dictation", "stop"] => simple(Request::DictationStop),
        ["dictation", "toggle"] => simple(Request::DictationToggle),
        ["dictation", "cancel"] => simple(Request::DictationCancel),
        ["reload"] => simple(Request::Reload),
        ["coach", "profile"] => coach_profile(
            flag(words, "--week"),
            flag(words, "--again"),
            flag(words, "--html"),
            json,
        ),
        ["status"] => status(json),
        ["notes"] | ["notes", "-n", _] => {
            let limit = match plain.as_slice() {
                [_, _, n] => n.parse().context("-n needs a number")?,
                _ => 10,
            };
            notes(limit, json)
        }
        ["open"] => open("latest"),
        ["open", id] => open(id),
        ["speakers", id] => speakers(id, json),
        ["name", id, speaker, name @ ..] if !name.is_empty() => simple(Request::NameSpeaker {
            meeting: id.to_string(),
            speaker: speaker.to_string(),
            name: name.join(" "),
            remember: !flag(words, "--forget"),
        }),
        #[cfg(target_os = "linux")]
        ["models", "install"] => models_install(),
        #[cfg(target_os = "linux")]
        ["models", "list"] => {
            for f in models::all() {
                println!("{} {}", f.path, f.size);
            }
            Ok(())
        }
        #[cfg(target_os = "linux")]
        ["transcribe", file] => local::transcribe(file, json),
        #[cfg(target_os = "linux")]
        ["ask", rest @ ..] => local::ask(rest, flag(words, "--think")),
        #[cfg(target_os = "linux")]
        ["doctor"] => doctor(),
        #[cfg(target_os = "linux")]
        ["update"] if flag(words, "--with-omarchy") => update::with_omarchy(),
        #[cfg(target_os = "linux")]
        ["update"] => update::run(flag(words, "--force")),
        #[cfg(app_host)]
        ["transcribe", file] => mac::transcribe(file, json),
        #[cfg(app_host)]
        ["ask", ..] => {
            // The prompt keeps words that start with "--" except --think.
            let prompt: Vec<&str> = words[1..]
                .iter()
                .copied()
                .filter(|w| *w != "--think")
                .collect();
            mac::ask(&prompt, flag(words, "--think"))
        }
        #[cfg(app_host)]
        ["config", ..] => mac::config(&words[1..]),
        #[cfg(app_host)]
        ["coach", "prompt"] => mac::own_prompt(
            if flag(words, "--week") {
                &mac::COACH_WEEK_PROMPT
            } else {
                &mac::COACH_PROMPT
            },
            flag(words, "--set"),
            flag(words, "--reset"),
            json,
            flag(words, "--full"),
        ),
        #[cfg(app_host)]
        ["summary", "prompt"] => mac::own_prompt(
            &mac::SUMMARY_PROMPT,
            flag(words, "--set"),
            flag(words, "--reset"),
            json,
            flag(words, "--full"),
        ),
        #[cfg(app_host)]
        ["prompt", "list"] | ["prompt"] => mac::prompt_list(json),
        #[cfg(app_host)]
        ["prompt", verb @ ("get" | "set" | "reset"), name] => mac::own_prompt(
            mac::find_prompt(name)?,
            *verb == "set",
            *verb == "reset",
            json,
            flag(words, "--full"),
        ),

        ["docs", ..] => docs::run(&words[1..]),
        ["help"] | [] => {
            print_help();
            Ok(())
        }
        ["version"] => {
            println!("sokki {}", env!("SOKKI_VERSION"));
            Ok(())
        }
        _ => {
            if flag(words, "--help") || flag(words, "-h") {
                print_help();
                return Ok(());
            }
            bail!("unknown command. Try: sokki help")
        }
    }
}

/// `sokki coach profile [--week]`: the newest page, or a new one written
/// now.
fn coach_profile(week: bool, again: bool, html: bool, json: bool) -> Result<()> {
    let reply = client::request(&Request::CoachProfile {
        again,
        page: Some(if week { "week" } else { "who" }.into()),
    })?;
    let p = reply.profile.unwrap_or_default();
    if json {
        println!("{}", serde_json::to_string(&p)?);
    } else if html {
        println!("{}", p.html);
    } else {
        println!(
            "Coach page \"{}\" {} ({}, {} meetings, {}): {} quotes checked, {} not in the transcript",
            if week { "This week" } else { "Who you are" },
            if p.fresh { "written now" } else { "from" },
            p.created_at,
            p.meetings,
            p.model,
            p.cites_kept,
            p.cites_unverified
        );
        println!("  every version: {}", p.dir);
    }
    Ok(())
}

fn status(json: bool) -> Result<()> {
    let reply = client::request(&Request::Status)?;
    if json {
        println!("{}", serde_json::to_string(&reply)?);
        return Ok(());
    }
    let state = reply.state.unwrap_or_default();
    match &state.meeting {
        MeetingState::Idle => println!("Meeting: idle"),
        MeetingState::Asking { app, .. } => println!("Meeting: asking whether to record {app}"),
        MeetingState::Recording { app, since_ms, .. } => {
            let secs =
                (chrono::Utc::now().timestamp_millis() as u64).saturating_sub(*since_ms) / 1000;
            println!(
                "Meeting: recording {}for {}:{:02}",
                app.as_ref().map(|a| format!("{a} ")).unwrap_or_default(),
                secs / 60,
                secs % 60
            );
        }
    }
    if let Some(p) = &state.processing {
        let pct = p
            .progress
            .map(|p| format!(" {}%", (p * 100.0).round()))
            .unwrap_or_default();
        println!("Writing note: {}{pct}", p.stage);
    }
    if state.queued > 0 {
        println!("Waiting: {}", state.queued);
    }
    println!("Dictation: {:?}", state.dictation);
    match (&state.models.ready, &state.models.downloading) {
        (_, Some(d)) => println!(
            "Models: downloading {} ({} of {} MB)",
            d.file,
            d.done >> 20,
            d.total >> 20
        ),
        (true, None) => println!("Models: ready"),
        (false, None) => println!("Models: missing (sokki models install)"),
    }
    Ok(())
}

fn notes(limit: usize, json: bool) -> Result<()> {
    let reply = client::request(&Request::Notes { limit })?;
    if json {
        println!("{}", serde_json::to_string(&reply)?);
        return Ok(());
    }
    let notes = reply.notes.unwrap_or_default();
    for n in notes {
        println!(
            "{}  {:>9}  {}",
            n.id,
            n.status,
            n.title.or(n.app).unwrap_or_default()
        );
    }
    Ok(())
}

fn open(id: &str) -> Result<()> {
    let notes = client::request(&Request::Notes { limit: 200 })?
        .notes
        .unwrap_or_default();
    let note = if id == "latest" {
        notes.iter().find(|n| n.path.is_some())
    } else {
        notes.iter().find(|n| n.id == id)
    };
    let path = note
        .and_then(|n| n.path.clone())
        .context("no note for that meeting (yet)")?;
    #[cfg(app_host)]
    return mac::open_path(&path);
    #[cfg(target_os = "linux")]
    open_linux(&path)
}

#[cfg(target_os = "linux")]
fn open_linux(path: &str) -> Result<()> {
    // `gio open` goes by the file name (.md: the Markdown app, on Omarchy
    // Omawrite); xdg-open sniffs the content, calls a note with front
    // matter plain text and opens it in a terminal editor (seen in the VM).
    // Detached: the editor neither holds this terminal nor writes into it.
    use std::os::unix::process::CommandExt;
    let gio = std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("gio").is_file()));
    let mut cmd = if gio {
        let mut c = std::process::Command::new("gio");
        c.arg("open");
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    cmd.arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .process_group(0)
        .spawn()
        .context("opening the note")?;
    Ok(())
}

fn speakers(id: &str, json: bool) -> Result<()> {
    let reply = client::request(&Request::Speakers {
        meeting: id.to_string(),
    })?;
    if json {
        println!("{}", serde_json::to_string(&reply)?);
        return Ok(());
    }
    let speakers = reply.speakers.unwrap_or_default();
    for s in speakers {
        println!("{}{}", s.name, if s.unnamed { "  (unnamed)" } else { "" });
    }
    Ok(())
}

#[cfg(target_os = "linux")]
/// Starts the download in the daemon and shows its progress until done.
fn models_install() -> Result<()> {
    use std::io::{BufRead, BufReader, Write};
    client::request(&Request::InstallModels)?;
    let mut s = std::os::unix::net::UnixStream::connect(paths::socket())?;
    s.write_all(b"{\"cmd\":\"subscribe\"}\n")?;
    for line in BufReader::new(s).lines() {
        let state = match serde_json::from_str(&line?) {
            Ok(api::Event::State(state)) => state,
            Ok(api::Event::Error { message }) if message.contains("download") => {
                eprintln!();
                bail!("{message}")
            }
            _ => continue,
        };
        if let Some(d) = &state.models.downloading {
            eprint!(
                "\r\x1b[2KDownloading {}: {} of {} MB",
                d.file,
                d.done >> 20,
                d.total >> 20
            );
        }
        if state.models.ready && !state.models.busy {
            eprintln!("\r\x1b[2KModels ready.");
            return Ok(());
        }
    }
    bail!("the daemon stopped")
}

#[cfg(target_os = "linux")]
/// Why Ollama may be on the CPU, from the graphics chips the kernel sees.
fn gpu_hint() -> String {
    let vendors: Vec<String> = std::fs::read_dir("/sys/class/drm")
        .map(|d| {
            d.flatten()
                .filter_map(|e| std::fs::read_to_string(e.path().join("device/vendor")).ok())
                .map(|v| v.trim().to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let has = |id: &str| vendors.iter().any(|v| v == id);
    let ollama_pkg = |name: &str| {
        std::process::Command::new("pacman")
            .args(["-Q", name])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    if has("0x1002") {
        // Ollama leaves integrated AMD GPUs alone unless told (it does use
        // Strix Halo's by default).
        if !ollama_pkg("ollama-vulkan") && !ollama_pkg("ollama-rocm") {
            return "AMD graphics: install ollama-vulkan (or reinstall Ollama from the Omarchy menu)".into();
        }
        return "AMD graphics: Ollama skips integrated AMD GPUs unless OLLAMA_IGPU_ENABLE=1 is set; \
                as a system service: sudo systemctl edit ollama, add [Service] Environment=OLLAMA_IGPU_ENABLE=1, then restart it"
            .into();
    }
    if has("0x10de") && !ollama_pkg("ollama-cuda") && !ollama_pkg("ollama-vulkan") {
        return "NVIDIA graphics: install ollama-cuda".into();
    }
    if has("0x8086") && !ollama_pkg("ollama-vulkan") {
        return "Intel graphics: install ollama-vulkan".into();
    }
    "no GPU Ollama can use was found; Sokki is made for machines with one".into()
}

#[cfg(target_os = "linux")]
/// Checks what Sokki needs, in plain words.
fn doctor() -> Result<()> {
    let have = |cmd: &str| {
        std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
    };
    let mut ok = true;
    let mut line = |good: bool, what: &str, fix: &str| {
        ok &= good;
        if good {
            println!("  ok    {what}");
        } else {
            println!("  todo  {what}: {fix}");
        }
    };
    println!("Sokki {}", env!("SOKKI_VERSION"));
    line(
        have("pw-record") && have("pw-dump"),
        "PipeWire tools",
        "install pipewire",
    );
    line(have("wtype"), "typing (wtype)", "sudo pacman -S wtype");
    line(
        have("wl-copy"),
        "clipboard (wl-copy)",
        "sudo pacman -S wl-clipboard",
    );
    line(
        client::request(&Request::Status).is_ok(),
        "service running",
        "systemctl --user enable --now sokki",
    );
    line(
        models::all_present(),
        "speech models",
        "sokki models install",
    );
    let cfg = config::Config::load(&paths::config_file())?;
    let llm = sokki_engine::llm::check(&cfg.llm, &cfg.meetings.user_name, false);
    line(
        llm.state == "ready",
        &format!("language model ({})", llm.detail),
        match llm.state.as_str() {
            "no_ollama" => "install Ollama (Omarchy menu: Install > AI > CLI > Ollama) for summaries",
            "not_running" => "Ollama is installed but not running; Sokki starts it for the next note (or: ollama serve)",
            "model_missing" => "ollama pull qwen3.5:9b",
            "no_key" => "add your API key under [llm.keys] in sokki.toml",
            _ => "see sokki.toml [llm]",
        },
    );
    // A local model on the CPU makes every summary take minutes.
    if llm.state == "ready" {
        match sokki_engine::llm::ollama_on_gpu(&cfg.llm) {
            Some(true) => line(true, "language model runs on the GPU", ""),
            Some(false) => line(
                false,
                "language model runs on the CPU (summaries take minutes)",
                &gpu_hint(),
            ),
            None => {}
        }
    }
    let audio = meeting_detect::audio_input_clients();
    line(audio.is_ok(), "call detection", "needs pw-dump");
    match update::available() {
        Ok(None) => line(true, "up to date", ""),
        Ok(Some(v)) => line(false, &format!("Sokki {v} is out"), "sokki update"),
        Err(e) => println!("  ?     update check failed: {e:#}"),
    }
    println!("Config: {}", paths::config_file().display());
    println!("Notes:  {}", cfg.engine().notes_dir.display());
    if llm.state != "ready" {
        println!("Summaries need the language model; everything else works without it.");
    }
    let _ = ok;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every command in `sokki help` starts two spaces in, so the list lines up.
    #[test]
    fn help_commands_line_up() {
        let help = format!("{HELP}{PLATFORM_HELP}");
        for line in help.lines() {
            if line.trim_start().starts_with("sokki ") {
                assert!(
                    line.starts_with("  sokki "),
                    "help line not indented by two spaces: {line:?}"
                );
            }
        }
    }
}

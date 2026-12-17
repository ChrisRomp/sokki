//! `sokki docs [TOPIC]`: Sokki's own documentation, for people and for the
//! language models that answer questions about Sokki (Robin, 10 Dec 2026: "Ein
//! LLM sollte alle diese Infos aus der Sokki CLI gewinnen können").
//!
//! One source of truth, no third copy:
//! - The general text is compiled in from the files people already keep
//!   current: the privacy page (`website/privacy/index.html`, turned into
//!   Markdown here), CONFIG.md, CLI.md and HOOKS.md. A change there is a
//!   change here with the next build; nothing to sync, nothing to drift.
//! - The only new text is the part about *this* computer: which of those data
//!   flows are on for this person right now, how long things stay, where they
//!   are. It is read from their settings. Its defaults come from CONFIG.md's
//!   tables, and the tests check that every setting it reads is in CONFIG.md
//!   and every privacy-page section it points to is on the page, so a renamed
//!   key or heading fails the build instead of going stale.

use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const PRIVACY_HTML: &str = include_str!("../../../website/privacy/index.html");
const CONFIG_MD: &str = include_str!("../../../CONFIG.md");
const CLI_MD: &str = include_str!("../../../CLI.md");
const HOOKS_MD: &str = include_str!("../../../HOOKS.md");
/// The release script writes the version into this file before it builds and
/// tags, so a released build knows the tag of its own source.
const BRAND_CONF: &str = include_str!("../../../src-tauri/brands/sokki/tauri.conf.json");
use crate::source::REPO;

pub const HELP: &str = "\
Sokki's own documentation, for you and for AI agents
  sokki docs                                 The topics
  sokki docs privacy [--json] [--general]    What leaves this computer, what is kept where and how long,
                                             how to delete; first for your settings now, then for everyone
  sokki docs files [--json]                  Where Sokki keeps what on this computer, with sizes
  sokki docs models [--json]                 Which models are set and downloaded, where they come from
  sokki docs settings|cli|hooks              Every setting (CONFIG.md), command (CLI.md), hook (HOOKS.md)
  sokki docs source                          Sokki's source code for this version, and which file does what
  sokki docs source --download               Download this version's whole code (no git needed), print the folder
";

struct Topic {
    name: &'static str,
    what: &'static str,
    source: &'static str,
}

const TOPICS: [Topic; 7] = [
    Topic {
        name: "privacy",
        what: "What leaves this computer and when, what is kept where and for how long, how to delete it. \
               First for this person's settings now, then Sokki's privacy page for everyone.",
        source: "your settings + https://sokki.org/privacy/",
    },
    Topic {
        name: "files",
        what: "Where Sokki keeps what on this computer (paths, sizes), and which files may be edited.",
        source: "your settings + CONFIG.md \"Other files\"",
    },
    Topic {
        name: "models",
        what: "The speech and language models set and downloaded here, and where downloads come from.",
        source: "your settings + https://sokki.org/privacy/",
    },
    Topic {
        name: "settings",
        what: "Every setting with its type, default and meaning; change one with `sokki config KEY VALUE`.",
        source: "CONFIG.md",
    },
    Topic {
        name: "cli",
        what: "Every `sokki` command and flag, the index's SQL views, the MCP server.",
        source: "CLI.md",
    },
    Topic {
        name: "hooks",
        what: "Your own commands that Sokki runs on events (before and after meetings, dictations, schedules).",
        source: "HOOKS.md",
    },
    Topic {
        name: "source",
        what: "Sokki is open source: where to read the code of this very version, and which files do \
               what the privacy topic describes.",
        source: "https://github.com/feynnon/sokki",
    },
];

/// What the platform knows about this computer. Gathered in `mac.rs`; none
/// on Linux, where the privacy page doesn't apply as written.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct Machine {
    /// The `settings` object of `settings_store.json` (Null: none yet).
    pub settings: Value,
    pub settings_file: PathBuf,
    pub data_dir: PathBuf,
    /// `voice-data/config.json`: the "Your data" consents.
    pub choices: Value,
    pub slack_connected: bool,
    /// AI programs that read Sokki over MCP: (name, provider, connected).
    pub mcp: Vec<(String, String, bool)>,
    /// The person's hooks: (name, on, what it may see).
    pub hooks: Vec<(String, bool, String)>,
    pub app_version: Option<String>,
    pub home: PathBuf,
    pub logs_dir: PathBuf,
}

/// Topics that say something about this computer.
fn live(topic: &str) -> bool {
    matches!(topic, "privacy" | "files" | "models" | "source")
}

/// This computer, where Sokki's settings say something about it (the Mac
/// and Windows, where the app owns the settings).
pub fn this_machine() -> Option<Machine> {
    #[cfg(app_host)]
    return Some(crate::mac::machine());
    #[cfg(not(app_host))]
    None
}

/// The topics' names, for the MCP tool's schema.
pub fn topic_names() -> Vec<&'static str> {
    TOPICS.iter().map(|t| t.name).collect()
}

/// One topic as the MCP tool answers it. For `source`, `file` reads one file
/// of this version's code and `find` searches it, downloading it first.
pub fn for_agent(
    topic: &str,
    file: Option<&str>,
    lines: Option<&str>,
    find: Option<&str>,
) -> std::result::Result<Value, String> {
    let t = TOPICS
        .iter()
        .find(|t| t.name == topic)
        .ok_or_else(|| format!("no topic {topic:?}; topics: {}", topic_names().join(", ")))?;
    if file.is_some() || find.is_some() || lines.is_some() {
        if t.name != "source" {
            return Err("file and find are for topic source".into());
        }
        let range = match lines {
            Some(l) => crate::source::parse_lines(l).map_err(|e| format!("{e:#}"))?,
            // A whole file can be thousands of lines: the first 300, and
            // `lines` for the rest (`find` gives the line numbers).
            None => (1, 300),
        };
        let (mut markdown, mut data) =
            source_lookup(file, Some(range), find).map_err(|e| format!("{e:#}"))?;
        if file.is_some() && data["lines"].as_u64().unwrap_or(0) as usize > range.1 {
            markdown.push_str(&format!(
                "\n(The file has {} lines; ask again with lines, like \"{}-{}\".)\n",
                data["lines"],
                range.1 + 1,
                range.1 + 300
            ));
        }
        // The markdown carries the text; don't send it twice.
        if let Some(o) = data.as_object_mut() {
            o.remove("text");
            o.remove("matches");
        }
        data["topic"] = json!("source");
        data["markdown"] = json!(markdown);
        return Ok(data);
    }
    let m = live(t.name).then(this_machine).flatten();
    let (markdown, this) = render(t.name, m.as_ref());
    let mut out = json!({ "topic": t.name, "source": t.source, "markdown": markdown });
    if let Some(this) = this {
        out["this_computer"] = this;
    }
    Ok(out)
}

pub fn run(words: &[&str]) -> Result<()> {
    let (mut json, mut general, mut download) = (false, false, false);
    let mut plain = Vec::new();
    for &w in words {
        match w {
            "--json" => json = true,
            "--general" => general = true,
            "--download" => download = true,
            f if f.starts_with('-') => bail!(
                "unknown flag {f} for `sokki docs`. Known: --json, --general; \
                 `sokki docs source --download`"
            ),
            w => plain.push(w),
        }
    }
    let topic = match plain.as_slice() {
        [] if !download => {
            list(json);
            return Ok(());
        }
        ["source"] if download => return download_source(json),
        [t] if !download => *t,
        _ => bail!("usage: sokki docs [TOPIC] [--json]; sokki docs source --download"),
    };
    let Some(t) = TOPICS.iter().find(|t| t.name == topic) else {
        bail!(
            "no topic {topic:?}. Topics: {}",
            TOPICS.iter().map(|t| t.name).collect::<Vec<_>>().join(", ")
        );
    };
    let m = (!general && live(t.name)).then(this_machine).flatten();
    let (markdown, this) = render(t.name, m.as_ref());
    if json {
        let mut out = json!({
            "topic": t.name,
            "source": t.source,
            "cli_version": env!("SOKKI_VERSION"),
            "markdown": markdown,
        });
        if let Some(this) = this {
            out["this_computer"] = this;
        }
        println!("{out}");
    } else {
        print!("{markdown}");
    }
    Ok(())
}

/// `sokki docs source --download`: the code goes into a folder, which the
/// agent then reads with its own tools.
fn download_source(json: bool) -> Result<()> {
    let (text, data) = source_lookup(None, None, None)?;
    if json {
        println!("{data}");
    } else {
        print!("{text}");
    }
    Ok(())
}

/// This version's code, downloaded if needed: the folder, or for MCP
/// clients, which can't read this computer's files, one file or where a
/// text occurs.
fn source_lookup(
    path: Option<&str>,
    lines: Option<(usize, usize)>,
    find: Option<&str>,
) -> Result<(String, Value)> {
    let v = version(this_machine().as_ref());
    let f = crate::source::fetch(&v)?;
    let mut text = String::new();
    if let Some(n) = &f.note {
        text.push_str(&format!("{n}\n\n"));
    }
    let mut data = json!({
        "version": v, "ref": f.git_ref, "dir": f.dir, "note": f.note,
        "browse": format!("{REPO}/tree/{}", f.git_ref),
    });
    if let Some(p) = path {
        let (body, total) = crate::source::read(&f.dir, p, lines)?;
        let part = match lines {
            Some((a, b)) if total > 0 => format!(", lines {a}-{} of {total}", b.min(total)),
            _ => String::new(),
        };
        text.push_str(&format!(
            "{p} in Sokki's code ({}{part}):\n\n{body}",
            f.git_ref
        ));
        data["path"] = json!(p);
        data["lines"] = json!(total);
        data["text"] = json!(body);
    } else if let Some(n) = find {
        let (hits, more) = crate::source::find(&f.dir, n, 100)?;
        text.push_str(&format!(
            "{} line{} with {n:?} in Sokki's code ({}){}:\n\n",
            hits.len(),
            if hits.len() == 1 { "" } else { "s" },
            f.git_ref,
            if more {
                ", the first 100; narrow the search"
            } else {
                ""
            }
        ));
        for h in &hits {
            text.push_str(&format!("{h}\n"));
        }
        data["find"] = json!(n);
        data["matches"] = json!(hits);
        data["more"] = json!(more);
    } else {
        text.push_str(&format!(
            "Sokki's code ({}) is in {}\nRead and search it there; start with ARCHITECTURE.md. \
             `sokki docs source` says which files do what.\n",
            f.git_ref,
            f.dir.display()
        ));
    }
    Ok((text, data))
}

fn list(json: bool) {
    if json {
        let rows: Vec<Value> = TOPICS
            .iter()
            .map(|t| json!({ "topic": t.name, "what": t.what, "source": t.source }))
            .collect();
        println!("{}", json!({ "topics": rows }));
        return;
    }
    println!("Sokki's documentation. `sokki docs TOPIC` prints one (`--json` for agents).\n");
    for t in &TOPICS {
        println!("  {:<10} {}", t.name, t.what);
    }
    println!(
        "\nAnswering a question about Sokki's privacy or data (what leaves this computer, what is \
         stored where, for how long, how to delete it)? Start with `sokki docs privacy`; to check it \
         in the code, `sokki docs source`."
    );
}

/// The text for one topic, and what was read from this computer.
pub fn render(topic: &str, m: Option<&Machine>) -> (String, Option<Value>) {
    match topic {
        "privacy" => {
            let general = privacy_markdown();
            let mut out = String::new();
            let mut this = None;
            match m {
                Some(m) => {
                    let live = Live::read(m);
                    out.push_str(&live.privacy_markdown(m));
                    this = Some(live.json(m));
                    out.push_str(
                        "\n---\n\n# Part 2: Sokki's privacy page, for everyone\n\n\
                         The privacy page as built into this version of Sokki (https://sokki.org/privacy/). \
                         Part 1 above says which of these apply to this computer now.\n\n",
                    );
                }
                None => out.push_str(
                    "# Sokki: privacy and data\n\n\
                     Sokki's privacy page as built into this version (https://sokki.org/privacy/). \
                     It describes the Mac and Android apps. Without the Mac app's settings (Linux, or \
                     `--general`) nothing is said about this computer's own setup; on Linux the \
                     settings are in ~/.config/sokki/sokki.toml and the language model is the one set there.\n\n",
                ),
            }
            out.push_str(&demote(&general));
            (out, this)
        }
        "files" => {
            let mut out = String::new();
            let mut this = None;
            if let Some(m) = m {
                let live = Live::read(m);
                out.push_str("# Where Sokki keeps what on this computer\n\n");
                out.push_str(&live.files_markdown(m));
                this = Some(json!({ "paths": live.paths_json(m) }));
            } else {
                out.push_str("# Where Sokki keeps what\n\n");
            }
            out.push_str("\n## Files next to the settings (from CONFIG.md)\n\n");
            out.push_str(&section(CONFIG_MD, "## Other files").unwrap_or_default());
            (out, this)
        }
        "models" => {
            let mut out = String::from("# Sokki's models\n\n");
            let mut this = None;
            if let Some(m) = m {
                let live = Live::read(m);
                out.push_str(&live.models_markdown(m));
                this = Some(live.models_json(m));
            }
            out.push_str("\n## Where models come from (privacy page, \"Model downloads\")\n\n");
            out.push_str(
                &section(&privacy_markdown(), "### Model downloads")
                    .map(|s| {
                        s.lines()
                            .skip(1)
                            .collect::<Vec<_>>()
                            .join("\n")
                            .trim()
                            .to_string()
                    })
                    .unwrap_or_default(),
            );
            out.push('\n');
            (out, this)
        }
        "settings" => (
            format!(
                "{CONFIG_MD}\n\nRead or change any of these with `sokki config [KEY [VALUE]]`; \
                 the running app applies a change within a second.\n"
            ),
            None,
        ),
        "source" => {
            let v = version(m);
            (
                source_markdown(&v),
                Some(json!({ "version": v, "tag": format!("v{v}"), "repo": REPO,
                "tree": format!("{REPO}/tree/v{v}") })),
            )
        }
        "cli" => (CLI_MD.to_string(), None),
        "hooks" => (HOOKS_MD.to_string(), None),
        _ => unreachable!(),
    }
}

/// One heading down, so the page's `#` title sits under the part's.
fn demote(md: &str) -> String {
    md.lines()
        .map(|l| {
            if l.starts_with('#') {
                format!("#{l}")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A Markdown section from its heading line to the next heading of the same
/// or a higher level.
fn section(md: &str, heading: &str) -> Option<String> {
    let level = heading.chars().take_while(|c| *c == '#').count();
    let mut out = Vec::new();
    let mut inside = false;
    for line in md.lines() {
        if inside {
            let l = line.chars().take_while(|c| *c == '#').count();
            if l > 0 && l <= level && line[l..].starts_with(' ') {
                break;
            }
            out.push(line);
        } else if line.trim_end() == heading {
            inside = true;
            out.push(line);
        }
    }
    inside.then(|| out.join("\n").trim().to_string() + "\n")
}

// ---------------------------------------------------------------------------
// The privacy page, as Markdown

/// The privacy page's main text as Markdown: headings, paragraphs, lists,
/// the two-column rows as "**label**: text", links with their address.
pub fn privacy_markdown() -> String {
    html_to_markdown(PRIVACY_HTML, "https://sokki.org")
}

fn html_to_markdown(html: &str, base: &str) -> String {
    let start = html
        .find("<main")
        .and_then(|i| html[i..].find('>').map(|j| i + j + 1))
        .unwrap_or(0);
    let end = html.find("</main>").unwrap_or(html.len());
    let src = &html[start..end];
    let mut out = String::new();
    // Inside an element whose text is dropped (svg, script, a hidden eyebrow).
    let mut skip: Vec<String> = Vec::new();
    let mut row_span: Option<usize> = None;
    let mut links: Vec<Option<String>> = Vec::new();
    let mut rest = src;
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            text(&mut out, rest, &skip);
            break;
        };
        text(&mut out, &rest[..lt], &skip);
        let Some(gt) = rest[lt..].find('>') else {
            break;
        };
        let tag = &rest[lt + 1..lt + gt];
        rest = &rest[lt + gt + 1..];
        if tag.starts_with('!') {
            continue;
        }
        let closing = tag.starts_with('/');
        let body = tag.trim_start_matches('/').trim_end_matches('/');
        let name = body
            .split(|c: char| c.is_whitespace())
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let class = attr(body, "class").unwrap_or_default();
        if let Some(top) = skip.last() {
            if closing && *top == name {
                skip.pop();
            } else if !closing && *top == name {
                skip.push(name);
            }
            continue;
        }
        if !closing
            && (matches!(name.as_str(), "svg" | "script" | "style")
                || (name == "p" && class.contains("eyebrow")))
        {
            skip.push(name);
            continue;
        }
        match (name.as_str(), closing) {
            ("h1", false) => out.push_str("\n\n# "),
            ("h2", false) => out.push_str("\n\n## "),
            ("h3", false) => out.push_str("\n\n### "),
            ("h4", false) => out.push_str("\n\n#### "),
            ("h1" | "h2" | "h3" | "h4" | "p" | "ul" | "ol", _) => out.push_str("\n\n"),
            ("li", false) => out.push_str("\n- "),
            ("br", _) => out.push('\n'),
            ("div", false) if class.split_whitespace().any(|c| c == "row") => {
                out.push_str("\n- ");
                row_span = Some(0);
            }
            ("div", true) => {
                if row_span.take().is_none() {
                    out.push('\n');
                }
            }
            ("span", false) if row_span == Some(0) => out.push_str("**"),
            ("span", true) => {
                if row_span == Some(0) {
                    out.push_str("**: ");
                }
                if let Some(n) = row_span.as_mut() {
                    *n += 1;
                }
            }
            ("strong" | "b", _) => out.push_str("**"),
            ("em" | "i", _) => out.push('*'),
            ("code", _) => out.push('`'),
            ("a", false) => {
                let href = attr(body, "href").filter(|h| !h.starts_with('#'));
                if href.is_some() {
                    out.push('[');
                }
                links.push(href.map(|h| {
                    if h.starts_with('/') {
                        format!("{base}{h}")
                    } else {
                        h
                    }
                }));
            }
            ("a", true) => {
                if let Some(Some(h)) = links.pop() {
                    out.push_str(&format!("]({h})"));
                }
            }
            _ => {}
        }
    }
    tidy(&out)
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let key = format!("{name}=\"");
    let i = tag.find(&key)? + key.len();
    let j = tag[i..].find('"')?;
    Some(entities(&tag[i..i + j]))
}

fn text(out: &mut String, s: &str, skip: &[String]) {
    if !skip.is_empty() {
        return;
    }
    let decoded = entities(s);
    let mut last_space = out.ends_with([' ', '\n']) || out.is_empty();
    for c in decoded.chars() {
        if c.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(c);
            last_space = false;
        }
    }
}

fn entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(j) = rest.find(';').filter(|j| *j < 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..j];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            "rsquo" => Some('’'),
            "lsquo" => Some('‘'),
            "ldquo" => Some('“'),
            "rdquo" => Some('”'),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            "rsaquo" => Some('›'),
            _ => name
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[j + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Lines trimmed, at most one empty line in a row, list items kept together.
fn tidy(s: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in s.lines() {
        let l = line.trim().replace(" **: ", "**: ");
        let l = l.replace("- ** ", "- **");
        if l.is_empty() {
            if out.last().is_some_and(|p| !p.is_empty()) {
                out.push(String::new());
            }
            continue;
        }
        // Two list items with an empty line between them: one list.
        if l.starts_with("- ")
            && out.last().is_some_and(|p| p.is_empty())
            && out.len() >= 2
            && out[out.len() - 2].starts_with("- ")
        {
            out.pop();
        }
        out.push(l);
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out.join("\n").trim_start().to_string() + "\n"
}

/// The headings of a Markdown text, without their `#`.
#[cfg(test)]
fn headings(md: &str) -> Vec<String> {
    md.lines()
        .filter(|l| l.starts_with('#'))
        .map(|l| l.trim_start_matches('#').trim().to_string())
        .collect()
}

// ---------------------------------------------------------------------------
// This computer, from its settings

/// The default of a setting, from CONFIG.md's tables (the generated docs of
/// settings.rs), so this file keeps no second list of defaults.
fn config_default(key: &str) -> Option<Value> {
    let needle = format!("| `{key}` |");
    let line = CONFIG_MD.lines().find(|l| l.starts_with(&needle))?;
    let cells: Vec<&str> = line.split(" | ").collect();
    let raw = cells.get(2)?.trim().trim_matches('`');
    serde_json::from_str(raw).ok()
}

/// Every setting this file reads. Tests check each is in CONFIG.md.
const KEYS: &[&str] = &[
    "meetings.notes_dir",
    "meetings.summary_enabled",
    "meetings.llm_provider",
    "meetings.cloud_model",
    "meetings.llm_base_url",
    "meetings.llm_model",
    "meetings.cli_model",
    "meetings.coach_enabled",
    "meetings.coach_profile_model",
    "meetings.keep_audio_days",
    "meetings.speaker_sample_hours",
    "meetings.keep_video_days",
    "meetings.meeting_clips",
    "meetings.only_my_voice",
    "meetings.mail_notes_auto",
    "meetings.mail_transcript",
    "meetings.gmail_address",
    "meetings.slack_post_huddles",
    "meetings.phone_link_enabled",
    "meetings.auto_start_enabled",
    "meetings.google_calendars",
    "meetings.reminders_enabled",
    "meetings.chat_notice",
    "meetings.detection_enabled",
    "update_checks_enabled",
    "selected_model",
    "keep_what_i_write",
    "learn_words",
    "history_limit",
    "recording_retention_period",
    "post_process_enabled",
    "post_process_provider_id",
    "dictation_cleanup_enabled",
    "dictation_cleanup_cli",
    "dictation_cleanup_cli_provider",
    "dictation_cleanup_cli_model",
    "autocorrect_enabled",
    "autocorrect_add_words",
    "writing_beta",
    "writing_beta_claude",
];

/// Privacy-page headings this file points to. Tests check each is there.
#[cfg(test)]
const SECTIONS: &[&str] = &[
    "What stays",
    "Every request that leaves",
    "Model downloads",
    "Sokki’s own code",
    "Updates",
    "Messages from Sokki",
    "Send error reports and Share usage",
    "Share my texts",
    "Share the sound of my dictations",
    "Share my typos",
    "Phone link",
    "Cloud language model",
    "AI programs you connect",
    "Gmail",
    "Apple Mail",
    "Slack",
    "Calendar",
    "Delete everything",
];

struct Live<'a> {
    s: &'a Value,
}

#[derive(Clone)]
struct Flow {
    id: &'static str,
    name: &'static str,
    on: bool,
    /// What goes where, for this setup.
    detail: String,
    /// Where it goes: "nowhere" when it stays on this computer.
    goes_to: String,
    /// The setting or file that turns it on or off.
    setting: &'static str,
    /// The privacy page's section about it; None: the page doesn't cover it.
    section: Option<&'static str>,
}

struct Kept {
    id: &'static str,
    what: &'static str,
    path: String,
    how_long: String,
    setting: &'static str,
    change: String,
}

/// "this Mac", or "this PC" on Windows, as a literal for `concat!`.
#[cfg(windows)]
macro_rules! this_computer {
    () => {
        "this PC"
    };
}
#[cfg(not(windows))]
macro_rules! this_computer {
    () => {
        "this Mac"
    };
}

/// The version of Sokki on this computer: the Mac app's own, else the one
/// this build was released as.
fn version(m: Option<&Machine>) -> String {
    m.and_then(|m| m.app_version.clone()).unwrap_or_else(|| {
        serde_json::from_str::<Value>(BRAND_CONF)
            .ok()
            .and_then(|c| c["version"].as_str().map(str::to_string))
            .unwrap_or_default()
    })
}

fn source_markdown(v: &str) -> String {
    let mut out = format!(
        "# Sokki's source code\n\n\
         Sokki is open source, so anything `sokki docs` says can be checked in the code itself. \
         Read the code of the version on this computer, Sokki {v}:\n\n\
         - On this computer, no git or browser needed: `sokki docs source --download` puts the whole \
         code of this version (about 45 MB, from GitHub) in a folder and prints its path; read and \
         search it there. An AI program connected over MCP, which can't read this computer's files, \
         uses about_sokki with topic source and `file` (300 lines at a time, `lines` for more) or `find`.\n\
         - On the web: {REPO}/tree/v{v}; one file as plain text at \
         https://raw.githubusercontent.com/feynnon/sokki/v{v}/PATH (any web-fetch tool reads it).\n\
         - With git: `git clone --depth 1 --branch v{v} {REPO}.git`\n\
         - Start with `ARCHITECTURE.md`, the map: the Mac app is `src-tauri/`, the engine \
         `crates/sokki-engine/`, the `sokki` command and its MCP server `crates/sokki/`.\n\n\
         Each release is tagged `v<version>`. A build between releases has no tag yet: use `main`, which \
         may be newer than this computer's Sokki.\n\n\
         Licence (`LICENSE`): MIT, except the Android app (`mobile/`) and the Mac autocorrect \
         (`crates/sokki-typos`, `crates/sokki-autocorrect`), which are GPL-3.0; the Mac app as shipped \
         is therefore GPL-3.0.\n\n\
         ## Which code does what `sokki docs privacy` describes\n\n\
         Paths from the repository's root. The ids are those of `sokki docs privacy --json` \
         (`this_computer.flows[].id` and `this_computer.kept[].id`).\n\n"
    );
    for (id, paths) in CODE {
        let list: Vec<String> = paths.iter().map(|p| format!("`{p}`")).collect();
        out.push_str(&format!("- `{id}`: {}\n", list.join(", ")));
    }
    out.push_str(
        "\nThe settings are defined in `src-tauri/src/settings.rs` (documented in `CONFIG.md`); \
         the privacy page is `website/privacy/index.html`.\n",
    );
    out
}

/// Where the code does each flow and keeps each thing, so an agent can check
/// what `sokki docs` says against the source of this very version (`sokki
/// docs source`). Tests check that every path exists and every flow and kept
/// thing has one.
const CODE: &[(&str, &[&str])] = &[
    // What leaves
    (
        "meeting_notes",
        &[
            "src-tauri/src/meeting/process.rs",
            "crates/meeting-core/src/summary.rs",
            "crates/meeting-core/src/cli_llm.rs",
        ],
    ),
    (
        "coach",
        &[
            "src-tauri/src/coach.rs",
            "crates/sokki-engine/src/coach.rs",
            "crates/sokki-engine/src/profile.rs",
        ],
    ),
    (
        "learn_words_while_typing",
        &[
            "src-tauri/src/learn_words.rs",
            "src-tauri/src/word_judge.rs",
        ],
    ),
    (
        "dictation_cleanup",
        &[
            "src-tauri/src/dictation_cleanup.rs",
            "crates/sokki-engine/src/cleanup.rs",
        ],
    ),
    ("writing_mode", &["src-tauri/src/writing.rs"]),
    (
        "notes_mail",
        &[
            "src-tauri/src/meeting/mail.rs",
            "crates/meeting-mail/src/recipients.rs",
            "crates/meeting-mail/src/gmail.rs",
            "crates/meeting-mail/src/apple_mail.rs",
        ],
    ),
    (
        "slack",
        &[
            "src-tauri/src/meeting/slack.rs",
            "crates/sokki-slack/src/api.rs",
        ],
    ),
    (
        "google_calendar",
        &[
            "src-tauri/src/meeting/gcal_account.rs",
            "crates/meeting-mail/src/gcal.rs",
        ],
    ),
    (
        "meeting_chat_notice",
        &["src-tauri/src/meeting/chat_notice.rs"],
    ),
    (
        "phone_link",
        &[
            "src-tauri/src/meeting/phone_link.rs",
            "crates/sokki-link/src/lib.rs",
        ],
    ),
    (
        "ai_programs",
        &[
            "crates/sokki/src/mcp/tools.rs",
            "crates/sokki/src/mcp/mod.rs",
        ],
    ),
    (
        "hooks",
        &[
            "src-tauri/src/hooks.rs",
            "crates/sokki-engine/src/hooks/mod.rs",
        ],
    ),
    ("updates", &["src-tauri/src/auto_update.rs"]),
    ("messages", &["src-tauri/src/voice_data.rs"]),
    (
        "model_downloads",
        &[
            "src-tauri/src/managers/model.rs",
            "crates/sokki-engine/src/download_link.rs",
        ],
    ),
    ("error_reports", &["src-tauri/src/voice_data.rs"]),
    (
        "share_usage",
        &["src-tauri/src/voice_data.rs", "src-tauri/src/usage.rs"],
    ),
    ("share_texts", &["src-tauri/src/voice_data.rs"]),
    ("share_dictation_audio", &["src-tauri/src/voice_data.rs"]),
    ("share_typos", &["src-tauri/src/typo_share.rs"]),
    ("share_all_recordings", &["src-tauri/src/voice_data.rs"]),
    // What is kept
    (
        "meeting_audio",
        &[
            "src-tauri/src/meeting/process.rs",
            "src-tauri/src/meeting/store.rs",
        ],
    ),
    (
        "notes",
        &[
            "crates/meeting-core/src/note.rs",
            "src-tauri/src/meeting/store.rs",
        ],
    ),
    ("meeting_records", &["src-tauri/src/meeting/store.rs"]),
    (
        "voice_clips",
        &[
            "src-tauri/src/meeting/voices.rs",
            "src-tauri/src/voice_data.rs",
        ],
    ),
    ("voiceprints", &["src-tauri/src/meeting/voices.rs"]),
    ("screen_video", &["src-tauri/src/video/mod.rs"]),
    ("dictation_history", &["src-tauri/src/managers/history.rs"]),
    (
        "typing_journal",
        &[
            "src-tauri/src/journal.rs",
            "crates/sokki-journal/src/lib.rs",
        ],
    ),
    (
        "search_index",
        &[
            "src-tauri/src/local_index.rs",
            "crates/sokki-index/src/lib.rs",
        ],
    ),
    (
        "settings_and_tokens",
        &[
            "src-tauri/src/settings.rs",
            "src-tauri/src/secrets.rs",
            "src-tauri/src/meeting/slack.rs",
        ],
    ),
    ("logs", &["src-tauri/src/lib.rs"]),
    ("source_code", &["crates/sokki/src/source.rs"]),
    ("source_code_copy", &["crates/sokki/src/source.rs"]),
];

fn code(id: &str) -> &'static [&'static str] {
    CODE.iter()
        .find(|(i, _)| *i == id)
        .map(|(_, p)| *p)
        .unwrap_or(&[])
}

fn code_note(id: &str) -> String {
    let paths = code(id);
    if paths.is_empty() {
        return String::new();
    }
    let list: Vec<String> = paths.iter().map(|p| format!("`{p}`")).collect();
    format!(" Code: {}.", list.join(", "))
}

fn provider_name(p: &str) -> &'static str {
    match p {
        "builtin" => concat!(
            "the built-in model (Gemma 4 E4B, run inside Sokki on ",
            this_computer!(),
            ")"
        ),
        "local" => "a local model server (Ollama or an OpenAI-compatible server)",
        "anthropic" => "Anthropic's API, with the person's own key",
        "openai" => "OpenAI's API, with the person's own key",
        "openrouter" => "OpenRouter, with the person's own key",
        "claude_cli" => concat!("Claude Code, signed in on ", this_computer!()),
        "codex_cli" => concat!("Codex, signed in on ", this_computer!()),
        "copilot_cli" => concat!("GitHub Copilot, signed in on ", this_computer!()),
        "opencode_cli" => concat!("OpenCode, signed in on ", this_computer!()),
        _ => "an unknown provider",
    }
}

/// Who receives text sent to a provider; None: it stays on this computer.
fn provider_receiver(p: &str, base_url: &str) -> Option<String> {
    match p {
        "builtin" => None,
        "local" => {
            let local = ["//localhost", "//127.", "//[::1]", "//0.0.0.0"]
                .iter()
                .any(|h| base_url.contains(h));
            (!local).then(|| format!("the server at {base_url}"))
        }
        "anthropic" => Some("Anthropic (your API key)".into()),
        "openai" => Some("OpenAI (your API key)".into()),
        "openrouter" => Some("OpenRouter and the model's provider (your API key)".into()),
        "claude_cli" => Some("Anthropic, under the account Claude Code is signed in to".into()),
        "codex_cli" => Some("OpenAI, under the account Codex is signed in to".into()),
        "copilot_cli" => Some("GitHub, under the account GitHub Copilot is signed in to".into()),
        "opencode_cli" => Some("OpenCode's provider, under the account it is signed in to".into()),
        other => Some(format!("the provider {other:?}")),
    }
}

fn size_of(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.is_file() {
        return Some((meta.len(), 1));
    }
    let (mut bytes, mut files) = (0u64, 0u64);
    let mut stack = vec![path.to_path_buf()];
    let mut seen = 0usize;
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            seen += 1;
            if seen > 200_000 {
                return Some((bytes, files));
            }
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() && !m.file_type().is_symlink() {
                stack.push(e.path());
            } else if m.is_file() {
                bytes += m.len();
                files += 1;
            }
        }
    }
    Some((bytes, files))
}

fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1000.0 && u < UNITS.len() - 1 {
        v /= 1000.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

fn tilde(p: &Path, home: &Path) -> String {
    match p.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => p.display().to_string(),
    }
}

fn days(n: u64, unit: &str) -> String {
    if n == 1 {
        format!("1 {unit}")
    } else {
        format!("{n} {unit}s")
    }
}

impl<'a> Live<'a> {
    fn read(m: &'a Machine) -> Live<'a> {
        Live { s: &m.settings }
    }

    /// A setting's value, else its default from CONFIG.md.
    fn get(&self, key: &str) -> Value {
        debug_assert!(KEYS.contains(&key), "{key} is not in KEYS");
        let mut node = self.s;
        for part in key.split('.') {
            node = &node[part];
        }
        if node.is_null() {
            config_default(key).unwrap_or(Value::Null)
        } else {
            node.clone()
        }
    }

    fn on(&self, key: &str) -> bool {
        self.get(key).as_bool().unwrap_or(false)
    }

    fn text(&self, key: &str) -> String {
        self.get(key).as_str().unwrap_or("").to_string()
    }

    fn num(&self, key: &str) -> u64 {
        self.get(key).as_u64().unwrap_or(0)
    }

    fn notes_dir(&self, m: &Machine) -> PathBuf {
        let t = self.text("meetings.notes_dir");
        if t.trim().is_empty() {
            m.home.join("Documents/Sokki")
        } else if let Some(rest) = t.strip_prefix("~/") {
            m.home.join(rest)
        } else {
            PathBuf::from(t)
        }
    }

    fn provider(&self) -> (String, String) {
        (
            self.text("meetings.llm_provider"),
            self.text("meetings.llm_base_url"),
        )
    }

    fn choice(m: &Machine, key: &str) -> bool {
        m.choices[key].as_bool().unwrap_or(false)
    }

    fn flows(&self, m: &Machine) -> Vec<Flow> {
        let mut v = Vec::new();
        let (provider, base) = self.provider();
        let receiver = provider_receiver(&provider, &base);
        let cli = provider.ends_with("_cli");
        let model = match provider.as_str() {
            "local" => self.text("meetings.llm_model"),
            "anthropic" | "openai" | "openrouter" => self.text("meetings.cloud_model"),
            p if p.ends_with("_cli") => self.text("meetings.cli_model"),
            _ => String::new(),
        };
        let model = if model.is_empty() {
            String::new()
        } else {
            format!(", model {model}")
        };
        let summaries = self.on("meetings.summary_enabled");
        v.push(Flow {
            id: "meeting_notes",
            name: "Meeting notes (summary, title, tasks, decisions)",
            on: summaries && receiver.is_some(),
            detail: if !summaries {
                "Summaries are off: no language model reads the transcripts.".into()
            } else {
                match &receiver {
                    None => format!(
                        "Written by {}{model}. The transcript stays on this computer.",
                        provider_name(&provider)
                    ),
                    Some(r) => format!(
                        "Written by {}{model}: each meeting's whole transcript goes to {r}.{}",
                        provider_name(&provider),
                        if cli {
                            " The tool also gets each meeting's transcript in parts once more, to write \
                             short context lines for search by meaning. If the tool fails or is at its \
                             usage limit, the built-in model writes the note instead, on this computer."
                        } else {
                            ""
                        }
                    ),
                }
            },
            goes_to: if summaries {
                receiver.clone().unwrap_or_else(|| "nowhere".into())
            } else {
                "nowhere".into()
            },
            setting: "meetings.llm_provider, meetings.summary_enabled",
            section: Some("Cloud language model"),
        });
        let coach_on = summaries && self.on("meetings.coach_enabled");
        let coach_model = self.text("meetings.coach_profile_model");
        let (coach_provider, coach_receiver) = if coach_model.is_empty() {
            (provider.clone(), receiver.clone())
        } else {
            let p = coach_model.split('|').next().unwrap_or("").to_string();
            let r = provider_receiver(&p, &base);
            (p, r)
        };
        v.push(Flow {
            id: "coach",
            name: "Coach pages (\"Who you are\", \"This week\")",
            on: coach_on && coach_receiver.is_some(),
            detail: if !coach_on {
                "The coach is off: no pages are written.".into()
            } else {
                match &coach_receiver {
                    None => format!(
                        "Written by {} from the person's recent meetings; nothing leaves. Opening a \
                         page loads layout scripts and fonts from jsDelivr, cdnjs, unpkg and Google Fonts.",
                        provider_name(&coach_provider)
                    ),
                    Some(r) => format!(
                        "Written by {}: transcripts of the person's last 20 meetings (\"Who you are\", \
                         every four weeks) and of the last seven days (\"This week\", Mondays) go to {r}. \
                         Opening a page loads layout scripts and fonts from jsDelivr, cdnjs, unpkg and \
                         Google Fonts.",
                        provider_name(&coach_provider)
                    ),
                }
            },
            goes_to: if coach_on {
                coach_receiver.unwrap_or_else(|| "nowhere (fonts and scripts are fetched when a page opens)".into())
            } else {
                "nowhere".into()
            },
            setting: "meetings.coach_enabled, meetings.coach_profile_model",
            section: Some("Cloud language model"),
        });
        let judge = self.on("autocorrect_enabled") && self.on("autocorrect_add_words");
        let judge_sends = judge && receiver.is_some() && provider != "local";
        v.push(Flow {
            id: "learn_words_while_typing",
            name: "Learn words and typos while typing",
            on: judge_sends,
            detail: if !judge {
                "Off.".into()
            } else if judge_sends {
                format!(
                    "When the person pauses, each paragraph typed in another app that has a word the \
                     Mac doesn't know goes to {}, to judge that word.",
                    receiver.clone().unwrap_or_default()
                )
            } else {
                "On, but it only judges words with Claude Code, Codex or a cloud model; with this \
                 setup nothing is judged and nothing leaves."
                    .into()
            },
            goes_to: if judge_sends {
                receiver.clone().unwrap_or_default()
            } else {
                "nowhere".into()
            },
            setting: "autocorrect_add_words",
            section: Some("Cloud language model"),
        });
        let cli_cleanup = self.on("dictation_cleanup_cli");
        enum CleanupRecipient {
            Copilot,
            Claude,
            AutoPreferCopilot,
            AutoPreferClaude,
        }
        let cli_recipient = match self.text("dictation_cleanup_cli_provider").trim() {
            "copilot_cli" => CleanupRecipient::Copilot,
            "claude_cli" => CleanupRecipient::Claude,
            _ if self.text("meetings.llm_provider").trim() == "copilot_cli" => {
                CleanupRecipient::AutoPreferCopilot
            }
            _ => CleanupRecipient::AutoPreferClaude,
        };
        let pp = self.on("post_process_enabled");
        let pp_provider = self.text("post_process_provider_id");
        let pp_local = pp_provider == "apple_intelligence";
        v.push(Flow {
            id: "dictation_cleanup",
            name: "Dictation cleanup",
            on: cli_cleanup || (pp && !pp_local),
            detail: {
                let mut d = if cli_cleanup {
                    match cli_recipient {
                        CleanupRecipient::Copilot => format!(
                            "\"Clean up with GitHub Copilot\" is on: the text of each dictation goes to GitHub \
                             through the person's GitHub Copilot CLI (model {}), under their GitHub Copilot account; \
                             offline or at the plan's limit, the Mac cleans up.",
                            match self.text("dictation_cleanup_cli_model").as_str() {
                                "" => "default".to_string(),
                                m => m.to_string(),
                            }
                        ),
                        CleanupRecipient::Claude => format!(
                            "\"Clean up with Claude\" is on: the text of each dictation goes to Anthropic \
                             through the person's Claude Code (model {}), under their Claude account; \
                             offline or at the plan's limit, the Mac cleans up.",
                            match self.text("dictation_cleanup_cli_model").as_str() {
                                "" => "Sonnet".to_string(),
                                m => m.to_string(),
                            }
                        ),
                        CleanupRecipient::AutoPreferCopilot => format!(
                            "CLI dictation cleanup is on with automatic provider selection: each dictation goes to \
                             GitHub through the person's GitHub Copilot CLI if installed, or falls back to Anthropic \
                             through Claude Code (model {}); offline or at the plan's limit, the Mac cleans up.",
                            match self.text("dictation_cleanup_cli_model").as_str() {
                                "" => "default".to_string(),
                                m => m.to_string(),
                            }
                        ),
                        CleanupRecipient::AutoPreferClaude => format!(
                            "CLI dictation cleanup is on with automatic provider selection: each dictation goes to \
                             Anthropic through the person's Claude Code if installed, or falls back to GitHub \
                             through the GitHub Copilot CLI (model {}); offline or at the plan's limit, the Mac cleans up.",
                            match self.text("dictation_cleanup_cli_model").as_str() {
                                "" => "default".to_string(),
                                m => m.to_string(),
                            }
                        ),
                    }
                } else if self.on("dictation_cleanup_enabled") {
                    concat!("Dictations are cleaned up by the built-in model on ", this_computer!(), "; nothing leaves.").into()
                } else {
                    "Dictations are pasted as transcribed; nothing leaves.".into()
                };
                if pp {
                    d.push_str(&format!(
                        " The second shortcut's AI cleanup (Advanced) is on with provider {pp_provider:?}{}.",
                        if pp_local {
                            concat!(", which runs on ", this_computer!())
                        } else {
                            ": the dictated text goes to that provider"
                        }
                    ));
                }
                d
            },
            goes_to: if cli_cleanup {
                match cli_recipient {
                    CleanupRecipient::Copilot => {
                        "GitHub, under the person's GitHub Copilot account".into()
                    }
                    CleanupRecipient::Claude => {
                        "Anthropic, under the person's Claude account".into()
                    }
                    CleanupRecipient::AutoPreferCopilot => {
                        "GitHub (Copilot CLI) if installed, otherwise Anthropic (Claude Code)".into()
                    }
                    CleanupRecipient::AutoPreferClaude => {
                        "Anthropic (Claude Code) if installed, otherwise GitHub (Copilot CLI)".into()
                    }
                }
            } else if pp && !pp_local {
                format!("the cleanup provider {pp_provider:?}")
            } else {
                "nowhere".into()
            },
            setting: "dictation_cleanup_cli, dictation_cleanup_cli_provider, post_process_enabled",
            section: Some("Cloud language model"),
        });
        if self.on("writing_beta") {
            let cli_writing = self.on("writing_beta_claude");
            v.push(Flow {
                id: "writing_mode",
                name: "Writing mode (beta)",
                on: cli_writing,
                detail: if cli_writing {
                    match cli_recipient {
                        CleanupRecipient::Copilot => {
                            "With GitHub Copilot: the spoken instruction, the text of the window in front and \
                             the meeting passages it found go to GitHub under the person's GitHub Copilot account."
                                .into()
                        }
                        CleanupRecipient::Claude => {
                            "With Claude Code: the spoken instruction, the text of the window in front and \
                             the meeting passages it found go to Anthropic under the person's Claude account."
                                .into()
                        }
                        CleanupRecipient::AutoPreferCopilot => {
                            "With automatic CLI selection (GitHub Copilot if installed, otherwise Claude Code): \
                             the spoken instruction, the text of the window in front and the meeting passages it \
                             found go to GitHub or Anthropic under the person's active account."
                                .into()
                        }
                        CleanupRecipient::AutoPreferClaude => {
                            "With automatic CLI selection (Claude Code if installed, otherwise GitHub Copilot): \
                             the spoken instruction, the text of the window in front and the meeting passages it \
                             found go to Anthropic or GitHub under the person's active account."
                                .into()
                        }
                    }
                } else {
                    "With the built-in model; nothing leaves.".into()
                },
                goes_to: if cli_writing {
                    match cli_recipient {
                        CleanupRecipient::Copilot => {
                            "GitHub, under the person's GitHub Copilot account".into()
                        }
                        CleanupRecipient::Claude => {
                            "Anthropic, under the person's Claude account".into()
                        }
                        CleanupRecipient::AutoPreferCopilot => {
                            "GitHub (Copilot CLI) if installed, otherwise Anthropic (Claude Code)".into()
                        }
                        CleanupRecipient::AutoPreferClaude => {
                            "Anthropic (Claude Code) if installed, otherwise GitHub (Copilot CLI)".into()
                        }
                    }
                } else {
                    "nowhere".into()
                },
                setting: "writing_beta, writing_beta_claude",
                section: None,
            });
        }
        let mail = self.on("meetings.mail_notes_auto");
        let gmail = self.get("meetings.gmail_address");
        let gmail = gmail.as_str().filter(|a| !a.is_empty());
        let via = match gmail {
            Some(a) => format!("from the connected Gmail account {a}"),
            #[cfg(not(windows))]
            None => "through the Mail app on this Mac, from the person's own account".into(),
            #[cfg(windows)]
            None => "through classic Outlook on this PC, from the person's own account".into(),
        };
        let transcript = self.on("meetings.mail_transcript");
        v.push(Flow {
            id: "notes_mail",
            name: "Notes by mail after each meeting",
            on: mail,
            detail: if mail {
                format!(
                    "15 minutes after each meeting's note is done (for meetings from the last day), Sokki \
                     sends its summary, decisions and tasks{} {via} to the meeting's named speakers who have \
                     an address (their own, or the matching calendar invitee's); after a Slack huddle also to \
                     everyone who was in it. Invitees who didn't speak get nothing, nor does anyone on the \
                     \"stop\" list. The person can hold or send it at once from the note.",
                    if transcript {
                        ", with the whole transcript attached as a text file,"
                    } else {
                        " (without the transcript)"
                    }
                )
            } else {
                "Off: nothing is mailed by itself; a note's \"Send to everyone\" button still sends it by hand.".into()
            },
            goes_to: match (mail, gmail) {
                (false, _) => "nowhere".into(),
                (true, Some(_)) => "the meeting's participants, sent through Gmail".into(),
                (true, None) => {
                    "the meeting's participants, through the person's own mail account".into()
                }
            },
            setting: "meetings.mail_notes_auto, meetings.mail_transcript",
            section: Some(if gmail.is_some() { "Gmail" } else { "Apple Mail" }),
        });
        let huddles = m.slack_connected && self.on("meetings.slack_post_huddles");
        v.push(Flow {
            id: "slack",
            name: "Slack huddle notes",
            on: huddles,
            detail: match (m.slack_connected, huddles) {
                (false, _) => "Slack is not connected.".into(),
                (true, false) => "Slack is connected, but posting after huddles is off.".into(),
                (true, true) => {
                    "After a Slack huddle, the summary is posted as the person into the \
                                 huddle's thread, with the transcript as a file."
                        .into()
                }
            },
            goes_to: if huddles {
                "Slack (the huddle's thread)".into()
            } else {
                "nowhere".into()
            },
            setting: "slack_auth.json (Connect Slack), meetings.slack_post_huddles",
            section: Some("Slack"),
        });
        let gcal: Vec<String> = self
            .get("meetings.google_calendars")
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_str().map(str::to_string))
            .collect();
        v.push(Flow {
            id: "google_calendar",
            name: "Google Calendar",
            on: !gcal.is_empty(),
            detail: if gcal.is_empty() {
                "Not connected. Sokki may still read the Mac's own calendar through macOS, if it was \
                 allowed to; that stays on this computer."
                    .into()
            } else {
                format!(
                    "Connected for {}: every five minutes Sokki asks Google for the events from six hours \
                     ago to tomorrow night (read only). The request goes to Google; events stay on this \
                     computer.",
                    gcal.join(", ")
                )
            },
            goes_to: if gcal.is_empty() {
                "nowhere".into()
            } else {
                "Google (requests for the person's own events)".into()
            },
            setting: "meetings.google_calendars",
            section: Some("Calendar"),
        });
        let chat = self.text("meetings.chat_notice");
        v.push(Flow {
            id: "meeting_chat_notice",
            name: "Notice in the meeting chat",
            on: chat == "always" || chat == "ask",
            detail: match chat.as_str() {
                "always" => {
                    "When Sokki records a detected call, it posts one line into the call's chat \
                             from the person's account, saying Sokki records locally."
                        .into()
                }
                "ask" => {
                    "On each recorded call Sokki offers to post a line into the call's chat; only \
                          posted when the person agrees."
                        .into()
                }
                _ => "Off: nothing is posted into meeting chats.".into(),
            },
            goes_to: match chat.as_str() {
                "always" | "ask" => "the call's chat (its other participants)".into(),
                _ => "nowhere".into(),
            },
            setting: "meetings.chat_notice",
            section: None,
        });
        let phone = self.on("meetings.phone_link_enabled");
        v.push(Flow {
            id: "phone_link",
            name: "Phone link",
            on: phone,
            detail: if phone {
                "On: the paired phone sends recordings straight to this Mac, end-to-end encrypted; n0's \
                 address service and relays see only encrypted bytes."
                    .into()
            } else {
                "Off.".into()
            },
            goes_to: if phone {
                "the paired phone (via n0's relays, encrypted)".into()
            } else {
                "nowhere".into()
            },
            setting: "meetings.phone_link_enabled",
            section: Some("Phone link"),
        });
        let mcp: Vec<String> = m
            .mcp
            .iter()
            .filter(|(_, _, on)| *on)
            .map(|(n, p, _)| format!("{n} (→ {p})"))
            .collect();
        v.push(Flow {
            id: "ai_programs",
            name: "AI programs connected over MCP",
            on: !mcp.is_empty(),
            detail: if mcp.is_empty() {
                "None connected.".into()
            } else {
                format!(
                    "Connected: {}. What such a program reads from Sokki (transcripts, notes, dictations, \
                     names, addresses) goes to its provider with the conversation. Sokki itself sends \
                     nothing; every read is logged in agent-access.log.",
                    mcp.join(", ")
                )
            },
            goes_to: if mcp.is_empty() {
                "nowhere".into()
            } else {
                "each program's AI provider, when the person asks it".into()
            },
            setting: "sokki mcp connect|disconnect",
            section: Some("AI programs you connect"),
        });
        let hooks_on: Vec<String> = m
            .hooks
            .iter()
            .filter(|(_, on, _)| *on)
            .map(|(n, _, scope)| format!("{n} (sees: {scope})"))
            .collect();
        v.push(Flow {
            id: "hooks",
            name: "The person's own hooks and workflows",
            on: !hooks_on.is_empty(),
            detail: if hooks_on.is_empty() {
                "No hook is switched on.".into()
            } else {
                format!(
                    "Switched on: {}. These are the person's own commands; what they send and where is \
                     up to them (`sokki hooks list`, HOOKS.md).",
                    hooks_on.join(", ")
                )
            },
            goes_to: if hooks_on.is_empty() {
                "nowhere".into()
            } else {
                "wherever those commands send it".into()
            },
            setting: "~/.config/sokki/hooks.toml",
            section: None,
        });
        let updates = self.on("update_checks_enabled");
        v.push(Flow {
            id: "updates",
            name: "Update checks",
            on: updates,
            detail: if updates {
                "A minute after start, on wake and every hour Sokki asks sokki.org (GitHub as fallback) for \
                 a new version; the request carries nothing about the person."
                    .into()
            } else {
                "Off.".into()
            },
            goes_to: if updates {
                "sokki.org (GitHub as fallback)".into()
            } else {
                "nowhere".into()
            },
            setting: "update_checks_enabled",
            section: Some("Updates"),
        });
        v.push(Flow {
            id: "messages",
            name: "Messages from Sokki",
            on: true,
            detail: "Always: every 6 hours Sokki downloads one small file from its counter; it sends nothing \
                     with it."
                .into(),
            goes_to: "Sokki's counter (download only)".into(),
            setting: "(no switch)",
            section: Some("Messages from Sokki"),
        });
        v.push(Flow {
            id: "source_code",
            name: "Sokki's own code (only when asked)",
            on: false,
            detail: "Only when the person or an agent asks to read Sokki's code (`sokki docs source \
                     --download`; about_sokki topic source with a file or a search): the public code of this \
                     version is downloaded from GitHub into the cache folder. Nothing is sent with the request."
                .into(),
            goes_to: "GitHub (download only, only when asked)".into(),
            setting: "(asking for it)",
            section: Some("Sokki’s own code"),
        });
        v.push(Flow {
            id: "model_downloads",
            name: "Model downloads",
            on: true,
            detail: "Once per model the person picks, from Hugging Face or Handy's mirror, asked for \
                     through sokki.org (which counts the file name only). Then the model runs offline."
                .into(),
            goes_to: "Hugging Face / blob.handy.computer, through sokki.org".into(),
            setting: "(picking a model)",
            section: Some("Model downloads"),
        });
        let consent = |key: &str| Self::choice(m, key);
        for (id, key, name, what, section) in [
            (
                "error_reports",
                "errors",
                "Send error reports",
                "Once a day under a random ID: Sokki's version, chosen models and languages, the Mac's model \
                 and macOS, warnings and errors from Sokki's log (quoted words and the home folder blanked), \
                 crashes, speed.",
                "Send error reports and Share usage",
            ),
            (
                "share_usage",
                "improve",
                "Share usage",
                "Once a day under a random ID: counts of dictations and meetings, features and settings used, \
                 never what was said or typed.",
                "Send error reports and Share usage",
            ),
            (
                "share_texts",
                "texts",
                "Share my texts",
                "The text of every dictation and of the person's own parts in meetings, unchanged; never audio.",
                "Share my texts",
            ),
            (
                "share_dictation_audio",
                "dictation_audio",
                "Share the sound of my dictations",
                "The audio of every dictation with its text (Opus); never meetings.",
                "Share the sound of my dictations",
            ),
            (
                "share_typos",
                "typos",
                "Share my typos",
                "Once a day, typo/fix word pairs (never a sentence, no names or own terms).",
                "Share my typos",
            ),
            (
                "share_all_recordings",
                "support",
                "Share all my recordings (retired)",
                "Every recording kept here with its transcript. No longer offered; still on for this person \
                 if set before December 2026.",
                "Share the sound of my dictations",
            ),
        ] {
            let on = consent(key);
            if id == "share_all_recordings" && !on {
                continue;
            }
            v.push(Flow {
                id,
                name,
                on,
                detail: if on {
                    format!("On. {what}")
                } else {
                    "Off (nothing of this is sent).".into()
                },
                goes_to: if on {
                    "Sokki's counter (Cloudflare, EU storage; reports passed to PostHog in Frankfurt)".into()
                } else {
                    "nowhere".into()
                },
                setting: match key {
                    "errors" => "voice-data/config.json: errors",
                    "improve" => "voice-data/config.json: improve",
                    "texts" => "voice-data/config.json: texts",
                    "dictation_audio" => "voice-data/config.json: dictation_audio",
                    "typos" => "voice-data/config.json: typos",
                    _ => "voice-data/config.json: support",
                },
                section: Some(section),
            });
        }
        v
    }

    fn kept(&self, m: &Machine) -> Vec<Kept> {
        let d = &m.data_dir;
        let h = &m.home;
        let audio_days = self.num("meetings.keep_audio_days");
        let sample_h = self.num("meetings.speaker_sample_hours");
        let video_days = self.num("meetings.keep_video_days");
        let clips = self.text("meetings.meeting_clips");
        let only_me = self.on("meetings.only_my_voice");
        let journal = self.on("keep_what_i_write");
        let retention = self.text("recording_retention_period");
        let limit = self.num("history_limit");
        vec![
            Kept {
                id: "meeting_audio",
                what: "Meeting audio (microphone and call, as two tracks)",
                path: tilde(&d.join("meetings"), h) + "/<meeting>/",
                how_long: if audio_days == 0 {
                    format!(
                        "Deleted as soon as the note is written. {}",
                        if sample_h == 0 {
                            "No speaker sample is kept.".to_string()
                        } else {
                            format!(
                                "A sample of a few seconds per speaker stays {} so the person can hear \
                                 who speaks while naming them.",
                                days(sample_h, "hour")
                            )
                        }
                    )
                } else {
                    format!("Kept {} after the note, then deleted.", days(audio_days, "day"))
                },
                setting: "meetings.keep_audio_days, meetings.speaker_sample_hours",
                change: "sokki config meetings.keep_audio_days 0   # delete right after the note".into(),
            },
            Kept {
                id: "notes",
                what: "Meeting notes: summary, decisions, tasks and the whole transcript, as Markdown",
                path: tilde(&self.notes_dir(m), h),
                how_long: "Until the person deletes them: plain files.".into(),
                setting: "meetings.notes_dir",
                change: "delete the files (deleting a meeting in Sokki keeps its note)".into(),
            },
            Kept {
                id: "meeting_records",
                what: "Each meeting's record: transcript segments, speakers (with voiceprints, see below), \
                       timing, the calendar event and its guests, the person's own notes",
                path: tilde(&d.join("meetings"), h) + "/<meeting>/ and index.json",
                how_long: "Until the meeting is deleted in Sokki or with `sokki meeting delete ID`.".into(),
                setting: "(none)",
                change: "sokki meeting delete ID".into(),
            },
            Kept {
                id: "voice_clips",
                what: "The person's own voice clips: every dictation, and their own lines from meetings, with text",
                path: tilde(&d.join("voice-data/clips"), h),
                how_long: format!(
                    "Dictations: until deleted (Settings › Your data › Delete my recordings). Lines from \
                     meetings: {}.",
                    match clips.as_str() {
                        "keep" => "until deleted",
                        "none" => "not kept",
                        _ => "deleted 30 days after the meeting",
                    }
                ),
                setting: "meetings.meeting_clips",
                change: "sokki config meetings.meeting_clips none   # keep none from meetings".into(),
            },
            Kept {
                id: "voiceprints",
                what: "Voiceprints (biometric data, GDPR Art. 9), names and addresses of people",
                path: format!(
                    "{} and each meeting's speakers.json",
                    tilde(&d.join("voice-profiles.json"), h)
                ),
                how_long: if only_me {
                    "\"Remember only my voice\" is on: only the person's own voiceprint is kept. Each meeting's \
                     speakers.json loses the other speakers' voiceprints once they are named; others are named \
                     from the invitation or by hand. Names and addresses stay."
                        .into()
                } else {
                    "Each meeting's speakers.json keeps a voiceprint of every speaker in it until the meeting is \
                     deleted. A person's voice is remembered across meetings (voice-profiles.json) only once the \
                     user ticked that this person agreed, and dropped a year after it was last heard. Names and \
                     addresses stay until removed."
                        .into()
                },
                setting: "meetings.only_my_voice",
                change: "sokki config meetings.only_my_voice true   # deletes everyone else's voiceprints".into(),
            },
            Kept {
                id: "screen_video",
                what: "Screen video of \"Meeting with screen\"",
                path: tilde(&h.join("Movies/Sokki"), h),
                how_long: if video_days == 0 {
                    "Kept until deleted. Its sound goes when the meeting's audio goes.".into()
                } else {
                    format!(
                        "Deleted after {}. Its sound goes when the meeting's audio goes.",
                        days(video_days, "day")
                    )
                },
                setting: "meetings.keep_video_days",
                change: "sokki config meetings.keep_video_days 30".into(),
            },
            Kept {
                id: "dictation_history",
                what: "Dictation history (text, the app it went into, audio)",
                path: format!(
                    "{} and {}",
                    tilde(&d.join("history.db"), h),
                    tilde(&d.join("recordings"), h)
                ),
                how_long: match retention.as_str() {
                    "never" => "Kept until deleted (starred ones always).".into(),
                    "days3" => "Deleted after 3 days (starred ones stay).".into(),
                    "weeks2" => "Deleted after 2 weeks (starred ones stay).".into(),
                    "months3" => "Deleted after 3 months (starred ones stay).".into(),
                    _ => format!("The newest {limit} are kept (starred ones stay); older ones are deleted."),
                },
                setting: "recording_retention_period, history_limit",
                change: "sokki config recording_retention_period days3".into(),
            },
            Kept {
                id: "typing_journal",
                what: "\"Keep what I write\": text the person sends or leaves in other apps, with app and time \
                       (never password fields, secure input, terminals, password managers)",
                path: tilde(&d.join("typing_log"), h),
                how_long: if journal {
                    "On: kept until deleted (Settings › Developer mode › Delete all). Never uploaded.".into()
                } else {
                    "Off: nothing new is kept.".into()
                },
                setting: "keep_what_i_write",
                change: "sokki config keep_what_i_write false".into(),
            },
            Kept {
                id: "search_index",
                what: "The search index of meetings, notes and dictations, and the log of agent reads",
                path: format!(
                    "{} and {}",
                    tilde(&d.join("index.sqlite"), h),
                    tilde(&d.join("agent-access.log"), h)
                ),
                how_long: "Rebuilt from the notes and history; a deleted meeting leaves it. The log keeps \
                           time, program, command and ids, no text."
                    .into(),
                setting: "(none)",
                change: "sokki index rebuild".into(),
            },
            Kept {
                id: "settings_and_tokens",
                what: "Settings; sign-ins for Gmail and Google Calendar (macOS Keychain) and Slack",
                path: format!(
                    "{}; Slack: {}",
                    tilde(&m.settings_file, h),
                    tilde(&d.join("slack_auth.json"), h)
                ),
                how_long: "Until changed or disconnected in Settings.".into(),
                setting: "(none)",
                change: "sokki config".into(),
            },
            Kept {
                id: "logs",
                what: "Sokki's log (warnings, errors, timings)",
                path: tilde(&m.logs_dir, h),
                how_long: "Files of up to 2 MB, the newest 20 kept. Stays on this computer; with Send error reports on, \
                           its warnings and errors go out once a day (see above).".into(),
                setting: "log_level",
                change: "delete the folder".into(),
            },
            Kept {
                id: "source_code_copy",
                what: "Sokki's own code, if an agent downloaded it",
                path: tilde(&crate::source::cache_dir(), h),
                how_long: "Until deleted. A copy of public code, nothing personal.".into(),
                setting: "(none)",
                change: "delete the folder".into(),
            },
        ]
    }

    fn other_facts(&self) -> Vec<String> {
        let mut f = Vec::new();
        if self.on("meetings.auto_start_enabled") {
            f.push(
                "Start meetings by themselves is on: once the person's own voice is known, Sokki listens \
                 on the built-in microphone while nothing records (macOS shows the orange dot). The last \
                 35 seconds stay in memory only, never written or sent. (`sokki config \
                 meetings.auto_start_enabled false` turns it off.)"
                    .to_string(),
            );
        }
        if self.on("meetings.detection_enabled") {
            f.push(
                "When a call app starts using the microphone, Sokki asks whether to record; it records \
                 only after a yes (or a reminder's \"record\")."
                    .to_string(),
            );
        }
        f.push(
            "Speech recognition and speaker detection always run on this computer; no audio is ever sent \
             to a language model."
                .to_string(),
        );
        f
    }

    fn privacy_markdown(&self, m: &Machine) -> String {
        let flows = self.flows(m);
        let mut out = String::from("# Sokki: privacy and data on this computer\n\n");
        out.push_str(&format!(
            "Read from this computer's settings now ({}){}. Part 1 is this person's setup; Part 2 is \
             Sokki's privacy page for everyone. When they differ, Part 1 is what happens here. Every \
             setting named below can be read or changed with `sokki config KEY [VALUE]`. \
             Sokki is open source: each line names the code that does it, and `sokki docs source` says \
             where to read the code of this version.\n\n",
            tilde(&m.settings_file, &m.home),
            m.app_version
                .as_ref()
                .map(|v| format!(", Sokki {v}"))
                .unwrap_or_default()
        ));
        if m.settings.is_null() {
            out.push_str(
                "No settings file was found, so Sokki hasn't run here yet; defaults are shown.\n\n",
            );
        }
        out.push_str(
            "# Part 1: this computer now\n\n## What leaves this computer with these settings\n\n",
        );
        for f in flows.iter().filter(|f| f.on) {
            out.push_str(&flow_line(f));
        }
        out.push_str("\n## Off or staying on this computer\n\n");
        for f in flows.iter().filter(|f| !f.on) {
            out.push_str(&flow_line(f));
        }
        out.push_str("\n## What is kept on this computer, where, and for how long\n\n");
        for k in self.kept(m) {
            let change = if k.change.starts_with("sokki ") {
                format!("`{}`", k.change)
            } else {
                k.change.clone()
            };
            out.push_str(&format!(
                "- **{}**: {} Where: `{}`. Setting: {}. Change: {change}{}\n",
                k.what,
                k.how_long,
                k.path,
                k.setting,
                code_note(k.id)
            ));
        }
        out.push_str("\n## Other facts for this setup\n\n");
        for f in self.other_facts() {
            out.push_str(&format!("- {f}\n"));
        }
        out.push_str(
            "\n## How to delete\n\n\
             - A meeting: in Sokki (right-click › delete) or `sokki meeting delete ID` (IDs from `sokki notes \
             --json`): its record and audio go; the Markdown note stays and is deleted like any file.\n\
             - The person's own recordings and what was shared: Settings › Your data (Delete my recordings; \
             Delete what was shared, which also turns sharing off).\n\
             - Voice clips from meetings: `sokki config meetings.meeting_clips none` deletes them at once.\n\
             - Other people's voiceprints: `sokki config meetings.only_my_voice true` deletes them at once.\n\
             - The typing journal: Settings › Developer mode › Delete all.\n\
             - Connected accounts: disconnect in Settings (Google also at myaccount.google.com/permissions).\n\
             - Everything: quit Sokki and delete the folders listed above (`sokki docs files` shows each \
             with its size).\n",
        );
        let uncovered: Vec<&str> = flows
            .iter()
            .filter(|f| f.section.is_none())
            .map(|f| f.name)
            .collect();
        if !uncovered.is_empty() {
            out.push_str(&format!(
                "\nNot described on the privacy page (Part 2), so only here: {}.\n",
                uncovered.join("; ")
            ));
        }
        out
    }

    fn paths(&self, m: &Machine) -> Vec<(&'static str, PathBuf)> {
        let d = &m.data_dir;
        vec![
            ("Meeting notes (Markdown)", self.notes_dir(m)),
            ("Meeting records and audio", d.join("meetings")),
            ("Own voice clips", d.join("voice-data/clips")),
            ("Voiceprints and people", d.join("voice-profiles.json")),
            ("Screen videos", m.home.join("Movies/Sokki")),
            ("Dictation history", d.join("history.db")),
            ("Dictation audio (history)", d.join("recordings")),
            ("Typing journal", d.join("typing_log")),
            ("Coach pages", d.join("coach")),
            ("Search index", d.join("index.sqlite")),
            ("Agent read log", d.join("agent-access.log")),
            ("Speech and language models", d.join("models")),
            ("Speaker-detection models", d.join("meeting-models")),
            ("Settings", m.settings_file.clone()),
            ("\"Your data\" choices", d.join("voice-data/config.json")),
            ("Logs", m.logs_dir.clone()),
            ("Hooks", m.home.join(".config/sokki/hooks.toml")),
        ]
    }

    fn files_markdown(&self, m: &Machine) -> String {
        let mut out = format!(
            "Sokki's data folder: `{}`. Everything below is on this computer; sizes as of now.\n\n\
             | What | Path | Size |\n|---|---|---|\n",
            tilde(&m.data_dir, &m.home)
        );
        for (what, p) in self.paths(m) {
            let size = match size_of(&p) {
                Some((b, n)) if p.is_dir() => {
                    format!("{} in {n} file{}", human(b), if n == 1 { "" } else { "s" })
                }
                Some((b, _)) => human(b),
                None => "not there".into(),
            };
            out.push_str(&format!("| {what} | `{}` | {size} |\n", tilde(&p, &m.home)));
        }
        out.push_str(
            "\nHow long each is kept and how to change it: `sokki docs privacy`, \"What is kept on this \
             computer\".\n",
        );
        out
    }

    fn paths_json(&self, m: &Machine) -> Value {
        Value::Array(
            self.paths(m)
                .into_iter()
                .map(|(what, p)| {
                    let size = size_of(&p);
                    json!({
                        "what": what,
                        "path": p,
                        "exists": size.is_some(),
                        "bytes": size.map(|s| s.0),
                        "files": size.filter(|_| p.is_dir()).map(|s| s.1),
                    })
                })
                .collect(),
        )
    }

    fn downloaded(&self, m: &Machine) -> Vec<(String, u64)> {
        let mut found = Vec::new();
        for dir in [m.data_dir.join("models"), m.data_dir.join("meeting-models")] {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') {
                        continue;
                    }
                    let bytes = size_of(&e.path()).map(|s| s.0).unwrap_or(0);
                    found.push((
                        format!(
                            "{}/{name}",
                            dir.file_name().unwrap_or_default().to_string_lossy()
                        ),
                        bytes,
                    ));
                }
            }
        }
        found.sort();
        found
    }

    fn models_markdown(&self, m: &Machine) -> String {
        let (provider, base) = self.provider();
        let speech = self.text("selected_model");
        let mut out = format!(
            "- **Speech model** (dictation and meetings, always on this computer): {}\n\
             - **Language model for meeting notes**: {}{}\n",
            if speech.is_empty() {
                "none picked yet".to_string()
            } else {
                format!("`{speech}`")
            },
            provider_name(&provider),
            match provider_receiver(&provider, &base) {
                Some(r) => format!(" — the transcript goes to {r}"),
                None => " — nothing leaves this computer".into(),
            }
        );
        let found = self.downloaded(m);
        out.push_str(&format!(
            "\n## Downloaded on this computer ({})\n\n",
            tilde(&m.data_dir, &m.home)
        ));
        if found.is_empty() {
            out.push_str("None yet.\n");
        }
        for (name, bytes) in found {
            out.push_str(&format!("- `{name}`: {}\n", human(bytes)));
        }
        out
    }

    fn models_json(&self, m: &Machine) -> Value {
        let (provider, base) = self.provider();
        json!({
            "speech_model": self.text("selected_model"),
            "llm_provider": provider,
            "llm_leaves_computer_to": provider_receiver(&provider, &base),
            "downloaded": self.downloaded(m).into_iter()
                .map(|(n, b)| json!({ "name": n, "bytes": b })).collect::<Vec<_>>(),
        })
    }

    fn json(&self, m: &Machine) -> Value {
        let flows: Vec<Value> = self
            .flows(m)
            .into_iter()
            .map(|f| {
                json!({
                    "id": f.id, "name": f.name, "on": f.on, "detail": f.detail,
                    "goes_to": f.goes_to, "setting": f.setting,
                    "privacy_page_section": f.section,
                    "code": code(f.id),
                })
            })
            .collect();
        let kept: Vec<Value> = self
            .kept(m)
            .into_iter()
            .map(|k| {
                json!({
                    "id": k.id, "what": k.what, "path": k.path, "how_long": k.how_long,
                    "setting": k.setting, "change": k.change,
                    "code": code(k.id),
                })
            })
            .collect();
        json!({
            "settings_file": m.settings_file,
            "data_dir": m.data_dir,
            "app_version": m.app_version,
            "flows": flows,
            "kept": kept,
            "facts": self.other_facts(),
        })
    }
}

fn flow_line(f: &Flow) -> String {
    format!(
        "- **{}** — {} Goes to: {}. Setting: `{}`.{}{}\n",
        f.name,
        f.detail,
        f.goes_to,
        f.setting,
        f.section
            .map(|s| format!(" Privacy page: \"{s}\"."))
            .unwrap_or_default(),
        code_note(f.id)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(settings: Value, choices: Value) -> Machine {
        Machine {
            settings,
            settings_file: PathBuf::from(
                "/Users/alex/Library/Application Support/org.sokki.app/settings_store.json",
            ),
            data_dir: PathBuf::from("/nonexistent/org.sokki.app"),
            choices,
            slack_connected: false,
            mcp: vec![("Claude Code".into(), "Anthropic".into(), true)],
            hooks: vec![],
            app_version: Some("0.2.150".into()),
            home: PathBuf::from("/Users/alex"),
            logs_dir: PathBuf::from("/Users/alex/Library/Logs/org.sokki.app"),
        }
    }

    #[test]
    fn every_key_is_in_config_md() {
        for k in KEYS {
            assert!(
                config_default(k).is_some(),
                "{k} is read by `sokki docs` but has no row with a default in CONFIG.md's tables"
            );
        }
        // Defaults come from CONFIG.md, typed.
        assert_eq!(config_default("meetings.keep_video_days"), Some(json!(90)));
        assert_eq!(
            config_default("meetings.meeting_clips"),
            Some(json!("days30"))
        );
        assert_eq!(
            config_default("meetings.llm_provider"),
            Some(json!("builtin"))
        );
        assert_eq!(config_default("update_checks_enabled"), Some(json!(true)));
    }

    #[test]
    fn every_flow_and_kept_thing_names_code_that_exists() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for (id, paths) in CODE {
            assert!(!paths.is_empty(), "{id}");
            for p in *paths {
                assert!(root.join(p).is_file(), "{id}: {p} is gone; update CODE");
            }
        }
        let m = machine(json!({ "writing_beta": true }), json!({ "support": true }));
        let live = Live::read(&m);
        let ids: Vec<&str> = live
            .flows(&m)
            .iter()
            .map(|f| f.id)
            .chain(live.kept(&m).iter().map(|k| k.id))
            .collect();
        for id in &ids {
            assert!(!code(id).is_empty(), "{id} names no code; add it to CODE");
        }
        for (id, _) in CODE {
            assert!(
                ids.contains(id),
                "CODE has {id}, which is no flow or kept thing"
            );
        }
    }

    #[test]
    fn source_points_at_this_versions_tag() {
        let mut m = machine(json!({}), json!({}));
        m.app_version = Some("0.2.150".into());
        let (md, this) = render("source", Some(&m));
        assert!(md.contains("https://github.com/feynnon/sokki/tree/v0.2.150"));
        assert!(md.contains("git clone --depth 1 --branch v0.2.150"));
        assert!(md.contains("`notes_mail`: `src-tauri/src/meeting/mail.rs`"));
        assert_eq!(this.unwrap()["tag"], "v0.2.150");
        let (privacy, _) = render("privacy", Some(&m));
        assert!(privacy.contains("Code: `src-tauri/src/voice_data.rs`."));
        // Without the app, the version this build was released as.
        assert!(!version(None).is_empty());
    }

    #[test]
    fn every_section_is_on_the_privacy_page() {
        let h = headings(&privacy_markdown());
        for s in SECTIONS {
            assert!(
                h.iter().any(|x| x == s),
                "privacy page has no section {s:?}: {h:?}"
            );
        }
        let m = machine(Value::Null, Value::Null);
        for f in Live::read(&m).flows(&m) {
            if let Some(s) = f.section {
                assert!(SECTIONS.contains(&s), "{s} not in SECTIONS");
            }
        }
    }

    #[test]
    fn privacy_page_reads_as_markdown() {
        let md = privacy_markdown();
        assert!(md.starts_with("# Stays on your computer."), "{}", &md[..80]);
        assert!(md.contains("\n## What stays\n"));
        assert!(md.contains("- **Meeting audio**: on your Mac"));
        assert!(md.contains("- **Share my texts**: off until you turn it on"));
        assert!(md.contains(
            "[myaccount.google.com/permissions](https://myaccount.google.com/permissions)"
        ));
        assert!(md.contains("**Keep what I write** is on"));
        assert!(md.contains("`gmail.send`"));
        assert!(!md.contains('<') || !md.contains("</"), "tags left");
        assert!(!md.contains("&rsquo;") && !md.contains("&amp;"));
        assert!(!md.contains("\n\n\n"));
    }

    #[test]
    fn defaults_say_nothing_leaves_but_the_basics() {
        let m = machine(json!({}), json!({}));
        let flows = Live::read(&m).flows(&m);
        let on: Vec<&str> = flows.iter().filter(|f| f.on).map(|f| f.id).collect();
        // Out of the box: notes mail (on by default), updates, messages, model
        // downloads, and here the connected Claude Code.
        assert_eq!(
            on,
            [
                "notes_mail",
                "ai_programs",
                "updates",
                "messages",
                "model_downloads"
            ]
        );
        let md = Live::read(&m).privacy_markdown(&m);
        assert!(md.contains("Deleted as soon as the note is written."));
        assert!(md.contains("stays 48 hours"));
        assert!(md.contains("deleted 30 days after the meeting"));
        assert!(md.contains("Deleted after 90 days"));
        assert!(md.contains("`~/Documents/Sokki`"));
    }

    #[test]
    fn a_cloud_setup_says_where_transcripts_go() {
        let m = machine(
            json!({
                "meetings": {
                    "llm_provider": "claude_cli", "cli_model": "sonnet",
                    "keep_audio_days": 7, "meeting_clips": "none", "only_my_voice": true,
                    "mail_notes_auto": false, "notes_dir": "~/Notes/Meetings",
                },
                "dictation_cleanup_cli": true,
                "keep_what_i_write": false,
            }),
            json!({ "errors": true, "texts": false }),
        );
        let live = Live::read(&m);
        let flows = live.flows(&m);
        let get = |id: &str| flows.iter().find(|f| f.id == id).unwrap();
        assert!(get("meeting_notes").on);
        assert!(get("meeting_notes").detail.contains("Claude Code"));
        assert!(get("meeting_notes").goes_to.contains("Anthropic"));
        assert!(get("coach").on);
        assert!(get("learn_words_while_typing").on);
        assert!(get("dictation_cleanup").on);
        assert!(get("error_reports").on);
        assert!(!get("share_texts").on);
        assert!(!get("notes_mail").on);
        let md = live.privacy_markdown(&m);
        assert!(md.contains("Kept 7 days after the note"));
        assert!(md.contains("Lines from meetings: not kept"));
        assert!(md.contains("\"Remember only my voice\" is on"));
        assert!(md.contains("`~/Notes/Meetings`"));
        assert!(md.contains("Off: nothing new is kept."));
    }

    #[test]
    fn dictation_cleanup_and_writing_mode_flows_disclose_active_recipient() {
        // 1. Explicit GitHub Copilot provider.
        let m = machine(
            json!({
                "dictation_cleanup_cli": true,
                "dictation_cleanup_cli_provider": "copilot_cli",
                "dictation_cleanup_cli_model": "gpt-4.1",
                "writing_beta": true,
                "writing_beta_claude": true,
            }),
            json!({}),
        );
        let flows = Live::read(&m).flows(&m);
        let cleanup = flows.iter().find(|f| f.id == "dictation_cleanup").unwrap();
        assert!(cleanup.on);
        assert!(cleanup.detail.contains("Clean up with GitHub Copilot"));
        assert!(cleanup.detail.contains("gpt-4.1"));
        assert_eq!(
            cleanup.goes_to,
            "GitHub, under the person's GitHub Copilot account"
        );
        let writing = flows.iter().find(|f| f.id == "writing_mode").unwrap();
        assert!(writing.on);
        assert!(writing.detail.contains("With GitHub Copilot"));
        assert_eq!(
            writing.goes_to,
            "GitHub, under the person's GitHub Copilot account"
        );

        // 2. Explicit Claude Code provider.
        let m = machine(
            json!({
                "dictation_cleanup_cli": true,
                "dictation_cleanup_cli_provider": "claude_cli",
                "writing_beta": true,
                "writing_beta_claude": true,
            }),
            json!({}),
        );
        let flows = Live::read(&m).flows(&m);
        let cleanup = flows.iter().find(|f| f.id == "dictation_cleanup").unwrap();
        assert!(cleanup.on);
        assert!(cleanup.detail.contains("Clean up with Claude"));
        assert!(cleanup.detail.contains("Sonnet"));
        assert_eq!(
            cleanup.goes_to,
            "Anthropic, under the person's Claude account"
        );
        let writing = flows.iter().find(|f| f.id == "writing_mode").unwrap();
        assert!(writing.on);
        assert!(writing.detail.contains("With Claude Code"));
        assert_eq!(
            writing.goes_to,
            "Anthropic, under the person's Claude account"
        );

        // 3. Automatic provider selection when meetings.llm_provider == "copilot_cli" (prefers GitHub Copilot, falls back to Claude).
        let m = machine(
            json!({
                "meetings": { "llm_provider": "copilot_cli" },
                "dictation_cleanup_cli": true,
                "dictation_cleanup_cli_provider": "",
                "writing_beta": true,
                "writing_beta_claude": true,
            }),
            json!({}),
        );
        let flows = Live::read(&m).flows(&m);
        let cleanup = flows.iter().find(|f| f.id == "dictation_cleanup").unwrap();
        assert!(cleanup.on);
        assert!(cleanup.detail.contains("automatic provider selection"));
        assert!(cleanup.detail.contains("GitHub Copilot CLI if installed"));
        assert_eq!(
            cleanup.goes_to,
            "GitHub (Copilot CLI) if installed, otherwise Anthropic (Claude Code)"
        );
        let writing = flows.iter().find(|f| f.id == "writing_mode").unwrap();
        assert!(writing.on);
        assert!(writing
            .detail
            .contains("GitHub Copilot if installed, otherwise Claude Code"));
        assert_eq!(
            writing.goes_to,
            "GitHub (Copilot CLI) if installed, otherwise Anthropic (Claude Code)"
        );

        // 4. Automatic provider selection otherwise (prefers Claude Code, falls back to GitHub Copilot).
        let m = machine(
            json!({
                "meetings": { "llm_provider": "claude_cli" },
                "dictation_cleanup_cli": true,
                "dictation_cleanup_cli_provider": "",
                "writing_beta": true,
                "writing_beta_claude": true,
            }),
            json!({}),
        );
        let flows = Live::read(&m).flows(&m);
        let cleanup = flows.iter().find(|f| f.id == "dictation_cleanup").unwrap();
        assert!(cleanup.on);
        assert!(cleanup.detail.contains("automatic provider selection"));
        assert!(cleanup.detail.contains("Claude Code if installed"));
        assert_eq!(
            cleanup.goes_to,
            "Anthropic (Claude Code) if installed, otherwise GitHub (Copilot CLI)"
        );
        let writing = flows.iter().find(|f| f.id == "writing_mode").unwrap();
        assert!(writing.on);
        assert!(writing
            .detail
            .contains("Claude Code if installed, otherwise GitHub Copilot"));
        assert_eq!(
            writing.goes_to,
            "Anthropic (Claude Code) if installed, otherwise GitHub (Copilot CLI)"
        );

        // 5. Whitespace-padded pinned provider still reports GitHub Copilot rather than auto.
        let m = machine(
            json!({
                "meetings": { "llm_provider": "claude_cli" },
                "dictation_cleanup_cli": true,
                "dictation_cleanup_cli_provider": " copilot_cli ",
                "writing_beta": true,
                "writing_beta_claude": true,
            }),
            json!({}),
        );
        let flows = Live::read(&m).flows(&m);
        let cleanup = flows.iter().find(|f| f.id == "dictation_cleanup").unwrap();
        assert_eq!(
            cleanup.goes_to,
            "GitHub, under the person's GitHub Copilot account"
        );
        let writing = flows.iter().find(|f| f.id == "writing_mode").unwrap();
        assert_eq!(
            writing.goes_to,
            "GitHub, under the person's GitHub Copilot account"
        );
    }

    #[test]
    fn a_remote_ollama_counts_as_leaving() {
        assert_eq!(provider_receiver("local", "http://localhost:11434"), None);
        assert!(provider_receiver("local", "http://gpu-box.lan:11434").is_some());
        assert_eq!(provider_receiver("builtin", ""), None);
    }

    #[test]
    fn topics_render() {
        let m = machine(json!({}), json!({}));
        for t in &TOPICS {
            let (md, _) = render(t.name, Some(&m));
            assert!(md.len() > 200, "{}", t.name);
            let (md, _) = render(t.name, None);
            assert!(!md.is_empty(), "{}", t.name);
        }
        let (files, _) = render("files", None);
        assert!(
            files.contains("voice-profiles.json"),
            "CONFIG.md's Other files"
        );
    }
}

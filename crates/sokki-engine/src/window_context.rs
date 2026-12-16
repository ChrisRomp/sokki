//! The context sentence for search by meaning: one sentence per search
//! window that says who talks about what and what "das" or "der Vertrag"
//! refers to, written once at indexing time and embedded with the window
//! (`sokki_index::windows::set_context`).
//!
//! Only when the person already uses a coding CLI as Sokki's language
//! model (Robin, 1.12.2026): their transcripts go to that vendor anyway,
//! and the sentences cost a few calls per meeting on their subscription.
//! Never with only on-device models: Gemma's sentences didn't hold up on
//! the held-out questions, at 2.6 min per meeting hour
//! (`docs/research/ask-meetings-eval-2026-11.md`).
//!
//! Each CLI gets a fast model of its own, not the person's summary model:
//! the sentences are short, and a meeting needs one call per 40 windows.

use anyhow::{Context, Result};
use meeting_core::cli_llm::{self, CliKind, CliRequest};
use std::path::PathBuf;
use std::time::Duration;

use crate::llm::{self, LlmSettings};

/// The model that writes the sentences for each CLI. Measured on the
/// person's own meetings (`docs/research/ask-meetings-eval-2026-11.md`).
pub fn model(kind: CliKind) -> &'static str {
    match kind {
        CliKind::Claude => "sonnet",
        // "Fast and affordable model for easier tasks" (Codex's model list).
        CliKind::Codex => "gpt-6-luna",
        // Empty: Copilot Fusion (Auto).
        CliKind::Copilot => "",
        CliKind::OpenCode => "google/gemini-4-neon",
    }
}

/// Windows per call: a meeting hour is ~140 windows, so ~4 calls.
pub const PER_CALL: usize = 40;

/// The window text sent per window, at most (a window is ~600 characters;
/// a single long turn can be more).
const MAX_CHARS: usize = 1500;

pub const SYSTEM: &str = "You index meeting transcripts for search. For each numbered window of the transcript, write one sentence of context in the window's language that situates the window in the meeting: who talks about what, and what it refers to. Resolve pronouns and vague references, and name people, companies and products explicitly. Only use what the transcript says.";

fn schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "windows": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "n": { "type": "integer" },
                        "context": { "type": "string" }
                    },
                    "required": ["n", "context"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["windows"],
        "additionalProperties": false
    })
}

/// Writes the sentences with the person's CLI.
#[derive(Debug, Clone)]
pub struct Writer {
    pub kind: CliKind,
    pub binary: PathBuf,
}

/// The writer for these settings: `None` unless the language model is a
/// CLI and that CLI is on this computer.
pub fn writer(s: &LlmSettings) -> Option<Writer> {
    let kind = llm::cli_kind(&s.provider)?;
    let binary = llm::find_cli(kind, &s.cli_path)?;
    Some(Writer { kind, binary })
}

impl Writer {
    /// One sentence per window, in order; `None` where the model wrote
    /// none. `heading`: the meeting's "title · date".
    pub fn write(&self, heading: &str, windows: &[String]) -> Result<Vec<Option<String>>> {
        let mut out = vec![None; windows.len()];
        let schema = schema();
        for (c, part) in windows.chunks(PER_CALL).enumerate() {
            let prompt = prompt(heading, part);
            let answer = cli_llm::run(&CliRequest {
                kind: self.kind,
                binary: &self.binary,
                model: model(self.kind),
                system: SYSTEM,
                prompt: &prompt,
                schema: Some(&schema),
                timeout: Duration::from_secs(300),
                background: true,
                agent: None,
            })?;
            log::info!(
                "Search by meaning: {} ({}) wrote context for {} windows in {:.1} s",
                self.kind.label(),
                answer.model,
                part.len(),
                answer.elapsed.as_secs_f64()
            );
            for (n, sentence) in parse(&answer.text).context("context answer")? {
                if (1..=part.len()).contains(&n) {
                    out[c * PER_CALL + n - 1] = Some(sentence);
                }
            }
        }
        Ok(out)
    }
}

fn prompt(heading: &str, part: &[String]) -> String {
    let mut p = format!("Meeting: {heading}\n\n");
    for (i, w) in part.iter().enumerate() {
        let w: String = w.chars().take(MAX_CHARS).collect();
        p.push_str(&format!("[{}]\n{w}\n\n", i + 1));
    }
    p.trim_end().to_string()
}

/// `{"windows":[{"n":1,"context":"…"}]}` → (n, sentence).
fn parse(text: &str) -> Result<Vec<(usize, String)>> {
    let v: serde_json::Value = serde_json::from_str(text.trim())?;
    Ok(v["windows"]
        .as_array()
        .context("no windows")?
        .iter()
        .filter_map(|w| {
            let n = w["n"].as_u64()? as usize;
            let c = w["context"].as_str()?.trim();
            (!c.is_empty()).then(|| (n, c.to_string()))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cli_has_its_own_fast_model() {
        assert_eq!(model(CliKind::Claude), "sonnet");
        assert_eq!(model(CliKind::Codex), "gpt-6-luna");
        assert_eq!(model(CliKind::OpenCode), "google/gemini-4-neon");
    }

    #[test]
    fn no_writer_without_a_cli() {
        for provider in ["builtin", "local", "anthropic", "openai"] {
            let s = LlmSettings {
                provider: provider.into(),
                ..Default::default()
            };
            assert!(writer(&s).is_none(), "{provider}");
        }
    }

    #[test]
    fn the_prompt_numbers_windows_and_the_answer_maps_back() {
        let p = prompt(
            "Druckerei · 2026-11-20",
            &[
                "Anna: Der Vertrag endet im März.".into(),
                "Ben: Dann kündigen wir.".into(),
            ],
        );
        assert!(p.starts_with("Meeting: Druckerei · 2026-11-20\n\n[1]\nAnna:"));
        assert!(p.contains("[2]\nBen:"));
        let got =
            parse(r#"{"windows":[{"n":2,"context":"Ben will kündigen."},{"n":1,"context":" "}]}"#)
                .unwrap();
        assert_eq!(got, vec![(2, "Ben will kündigen.".to_string())]);
    }
}

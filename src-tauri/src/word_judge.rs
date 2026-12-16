//! The word judge. Robin, 30.11.2026: "In cases where we flag stuff, don't do anything live.
//! Send the whole section to an LLM, ask it about Typo, new word, misspelled. And use whatever
//! it answers as the new quick rule for our system. Thereby, the user needn't decide anything."
//!
//! A word typed key by key that no dictionary knows (dictionary.rs, `check_typed`) waits here
//! with the paragraph it stood in. Once the user pauses, the waiting words go to the person's
//! language model (`meetings.llm_provider`: the built-in Gemma by default, on the Mac; a cloud
//! model or their Claude Code / Codex only if they picked it), one call per paragraph. The
//! answer becomes a rule autocorrect applies from then on:
//!
//! - a typo or misspelling: a typo fix (`typo_fixes`, written out like an abbreviation),
//! - a new word: the Wörterbuch (also taught to the Mac's spell checker),
//! - unsure: nothing.
//!
//! Each word is judged once (`word_judge.jsonl` in the app data folder: the verdicts, which
//! words were learned, and the undos; never in Sokki's log). Nothing asks while typing. Once a
//! check learned something, the dictionary pill says so for a moment, with Undo (Robin,
//! 01.12.2026: "anzeigen, dass das gelernt wurde … Dann kann der User das noch live
//! revoken"); the Wörterbuch page lists everything Sokki learned, with Undo. Measured on Robin's typing:
//! docs/research/llm-word-judge-2026-11.md.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use specta::Type;
use tauri::{AppHandle, Emitter, Manager};

use crate::settings;

/// The instructions the model gets (also used by scripts/word-judge/judge.py, the eval).
pub const PROMPT: &str = include_str!("word_judge_prompt.md");

/// Words waiting longer than this since the last flagged word are judged (the user paused).
/// A model on the Mac loads for each batch (~5 s, ~5 GB), so it waits for a longer pause.
const PAUSE_REMOTE: Duration = Duration::from_secs(30);
const PAUSE_LOCAL: Duration = Duration::from_secs(120);
/// Someone typing without a pause still gets their words judged after this.
const LONGEST_WAIT: Duration = Duration::from_secs(10 * 60);
/// At most this many words in one batch; the rest wait for the next.
const BATCH: usize = 40;
/// After a failed batch (no model, signed out), the words wait this long.
const RETRY: Duration = Duration::from_secs(15 * 60);

/// What the model said about one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Typo,
    Misspelling,
    NewWord,
    Unsure,
}

/// What Sokki did with a verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Action {
    /// `typed` is written as `fix` from now on
    Fix { fix: String },
    /// into the Wörterbuch, written as `word`
    Add { word: String },
    /// nothing (unsure, or an answer Sokki doesn't trust)
    Nothing,
}

/// One line of `word_judge.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct Judged {
    /// when, ms since 1970
    pub t: i64,
    pub word: String,
    pub verdict: Verdict,
    /// the model's spelling of the word
    pub correct: String,
    pub action: Action,
    /// the user took it back on the Wörterbuch page
    #[serde(default)]
    pub undone: bool,
    /// where the word was typed: "mac" or "phone"
    #[serde(default = "mac")]
    pub from: String,
    /// the word before it in its paragraph, for "Share my typos" (`typo_share`, which only
    /// sends it when it is a lower-case dictionary word)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[specta(skip)]
    pub before: String,
}

fn mac() -> String {
    "mac".into()
}

/// A word waiting for the judge.
#[derive(Debug, Clone)]
struct Waiting {
    word: String,
    context: String,
    app: String,
    from: String,
}

#[derive(Default)]
struct Queue {
    waiting: Vec<Waiting>,
    /// when the newest word came, and the oldest waiting one
    newest: Option<Instant>,
    oldest: Option<Instant>,
    /// no batch before this (after a failure)
    not_before: Option<Instant>,
    /// words judged before (from the file), or waiting
    seen: Option<HashSet<String>>,
}

static QUEUE: Mutex<Option<Queue>> = Mutex::new(None);

fn file(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_data_dir().ok()?.join("word_judge.jsonl"))
}

/// Every line of the judge's file, oldest first; a line undone later counts as undone.
pub fn read_all(app: &AppHandle) -> Vec<Judged> {
    let Some(p) = file(app) else {
        return Vec::new();
    };
    let Ok(body) = std::fs::read_to_string(p) else {
        return Vec::new();
    };
    let mut out: Vec<Judged> = Vec::new();
    for line in body.lines() {
        let Ok(j) = serde_json::from_str::<Judged>(line) else {
            continue;
        };
        if j.undone {
            if let Some(prev) = out.iter_mut().rev().find(|p| p.word == j.word) {
                prev.undone = true;
            }
            continue;
        }
        out.push(j);
    }
    out
}

fn append(app: &AppHandle, j: &Judged) {
    let Some(p) = file(app) else { return };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    use std::io::Write;
    let line = match serde_json::to_string(j) {
        Ok(l) => l,
        Err(_) => return,
    };
    if let Err(e) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&p)
        .and_then(|mut f| writeln!(f, "{line}"))
    {
        log::warn!("word judge: can't save a verdict: {e}");
    }
}

/// Judge with a model on this Mac (the built-in Gemma, Ollama). Off: on Robin's typing
/// (1.12.2026) Gemma 4 E4B harmed 15 of 58 real words ("iwas" -> "etwas") and put 7 of 83
/// typos into the Wörterbuch; Sonnet harmed 1 of 198, Opus 1 of 198
/// (docs/research/llm-word-judge-2026-11.md). With a local model the words are left as typed.
const JUDGE_ON_DEVICE: bool = false;

/// Whether the person's model may judge words: a cloud model or their CLI, or a local one
/// once [`JUDGE_ON_DEVICE`] is on.
pub fn may_judge(provider: &str) -> bool {
    JUDGE_ON_DEVICE || sokki_engine::llm::leaves_device(provider)
}

/// A word Sokki's dictionaries don't know, typed key by key on the Mac (`context`: the
/// paragraph up to it, `app`: the app it was typed in) or on the phone. It waits for the
/// next batch, unless it was judged before.
pub fn note(app: &AppHandle, word: &str, context: &str, in_app: &str, from: &str) {
    if !may_judge(&settings::get_settings(app).meetings.llm_provider) {
        return;
    }
    {
        let mut guard = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        let q = guard.get_or_insert_with(Queue::default);
        let seen = q
            .seen
            .get_or_insert_with(|| read_all(app).into_iter().map(|j| j.word).collect());
        if !seen.insert(word.to_string()) {
            return;
        }
        let now = Instant::now();
        q.waiting.push(Waiting {
            word: word.to_string(),
            context: if context.trim().is_empty() {
                word.to_string()
            } else {
                context.to_string()
            },
            app: in_app.to_string(),
            from: from.to_string(),
        });
        q.newest = Some(now);
        q.oldest.get_or_insert(now);
    }
    start(app);
}

/// The paragraphs to send: words typed in the same app whose paragraph a later word's
/// paragraph contains go with that later one (it has more of the text around them).
fn sections(waiting: &[Waiting]) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, String, Vec<String>)> = Vec::new(); // app, text, words
    for w in waiting.iter().rev() {
        if let Some(s) = out
            .iter_mut()
            .find(|(a, text, _)| *a == w.app && text.contains(&w.word))
        {
            s.2.insert(0, w.word.clone());
            continue;
        }
        out.push((w.app.clone(), w.context.clone(), vec![w.word.clone()]));
    }
    out.reverse();
    out.into_iter().map(|(_, t, w)| (t, w)).collect()
}

/// The user message for one paragraph (the same shape the eval sends).
pub fn user_message(text: &str, words: &[String]) -> String {
    format!(
        "Text:\n<<<\n{text}\n>>>\n\nWords: {}",
        serde_json::to_string(words).unwrap_or_default()
    )
}

/// The answer's JSON schema.
pub fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "words": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "word": {"type": "string"},
                        "verdict": {"type": "string", "enum": ["typo", "misspelling", "new_word", "unsure"]},
                        "correct": {"type": "string"}
                    },
                    "required": ["word", "verdict", "correct"]
                }
            }
        },
        "required": ["words"]
    })
}

#[derive(Deserialize)]
struct Answer {
    words: Vec<AnswerWord>,
}

#[derive(Deserialize)]
struct AnswerWord {
    #[serde(default)]
    word: String,
    verdict: Verdict,
    #[serde(default)]
    correct: String,
}

/// The verdicts in `reply` for `words`: by word, or by position where the model changed
/// the word.
pub fn parse(reply: &str, words: &[String]) -> HashMap<String, (Verdict, String)> {
    let mut out = HashMap::new();
    let Ok(a) = serde_json::from_str::<Answer>(reply.trim()) else {
        return out;
    };
    for (i, w) in words.iter().enumerate() {
        let hit = a
            .words
            .iter()
            .find(|x| x.word == *w)
            .or_else(|| a.words.get(i).filter(|x| x.word.eq_ignore_ascii_case(w)));
        if let Some(x) = hit {
            let correct = if x.correct.trim().is_empty() {
                w.clone()
            } else {
                x.correct.trim().to_string()
            };
            out.insert(w.clone(), (x.verdict, correct));
        }
    }
    out
}

/// Only fix to a word the spell checker or the Wörterbuch knows. Off: on Robin's typing
/// (30.11.2026) it blocked 13 right fixes of Opus and Sonnet (compounds and names the Mac's
/// dictionary lacks: "Abstraktionelevel" -> "Abstraktionslevel") and no harmful one; the
/// harmful fixes measured (Haiku: "ieine" -> "eine") went to known words anyway. Turn it on
/// once a real case needs it (AGENTS.md "As few rules as possible").
const FIX_ONLY_TO_KNOWN: bool = false;

/// What to do with a verdict. `known(w)`: the spell checker or the Wörterbuch knows `w`
/// (asked only with `guard`, see [`FIX_ONLY_TO_KNOWN`]).
pub fn action(
    word: &str,
    verdict: Verdict,
    correct: &str,
    guard: bool,
    known: &dyn Fn(&str) -> bool,
) -> Action {
    let plain = |w: &str| {
        !w.is_empty()
            && w.split(' ').count() <= 3
            && w.chars()
                .all(|c| c.is_alphabetic() || c == '-' || c == '\'' || c == ' ')
    };
    match verdict {
        Verdict::Typo | Verdict::Misspelling => {
            if correct == word || !plain(correct) {
                return Action::Nothing;
            }
            if !guard || correct.split(' ').all(known) {
                Action::Fix {
                    fix: correct.to_string(),
                }
            } else {
                Action::Nothing
            }
        }
        Verdict::NewWord => {
            // the model may give the usual capitals ("omarchy" -> "Omarchy"); a different
            // spelling of a new word is no rule Sokki can trust
            if correct.to_lowercase() == word.to_lowercase() && plain(correct) {
                Action::Add {
                    word: correct.to_string(),
                }
            } else {
                Action::Nothing
            }
        }
        Verdict::Unsure => Action::Nothing,
    }
}

fn known_word(app: &AppHandle, w: &str) -> bool {
    let s = settings::get_settings(app);
    crate::dictionary::in_dictionary(&s, w) || crate::dictionary::spell_known_any(&s, w)
}

/// Makes the rule.
fn apply(app: &AppHandle, word: &str, a: &Action) {
    match a {
        Action::Fix { fix } => crate::dictionary::add_typo_fix(app, word, fix),
        Action::Add { word: w } => {
            crate::dictionary::add_word(app, w);
        }
        Action::Nothing => {}
    }
}

/// Starts the judge's thread once.
fn start(app: &AppHandle) {
    static STARTED: std::sync::Once = std::sync::Once::new();
    let app = app.clone();
    STARTED.call_once(move || {
        let _ = std::thread::Builder::new()
            .name("word-judge".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_secs(5));
                if let Some(batch) = due(&app) {
                    judge(&app, batch);
                }
            });
    });
}

/// The words to judge now, if the user paused (or waited long enough).
fn due(app: &AppHandle) -> Option<Vec<Waiting>> {
    let s = settings::get_settings(app);
    let local = !sokki_engine::llm::leaves_device(&s.meetings.llm_provider);
    // a model on the Mac never loads next to a recording or another local job
    if local && (crate::meeting::priority::recording() || sokki_engine::llm::local_job_running()) {
        return None;
    }
    let mut q = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let q = q.as_mut()?;
    if q.waiting.is_empty() || q.not_before.is_some_and(|t| Instant::now() < t) {
        return None;
    }
    let pause = if local { PAUSE_LOCAL } else { PAUSE_REMOTE };
    let paused = q.newest.is_some_and(|t| t.elapsed() >= pause);
    let long = q.oldest.is_some_and(|t| t.elapsed() >= LONGEST_WAIT);
    if !(paused || long) {
        return None;
    }
    let n = q.waiting.len().min(BATCH);
    let batch: Vec<Waiting> = q.waiting.drain(..n).collect();
    q.oldest = (!q.waiting.is_empty()).then(Instant::now);
    Some(batch)
}

/// A batch nobody judged waits again, first in line, for [`RETRY`].
fn requeue(batch: Vec<Waiting>) {
    requeue_until(batch, Instant::now() + RETRY);
}

/// [`requeue`] until `not_before`: a CLI's usage limit resets then.
fn requeue_until(batch: Vec<Waiting>, not_before: Instant) {
    let mut q = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(q) = q.as_mut() {
        let mut back = batch;
        back.append(&mut q.waiting);
        q.waiting = back;
        q.oldest.get_or_insert_with(Instant::now);
        q.not_before = Some(not_before);
    }
}

/// Judges one batch with the person's language model and makes the rules.
fn judge(app: &AppHandle, batch: Vec<Waiting>) {
    let s = settings::get_settings(app);
    let llm = crate::meeting::process::engine_settings(&s).llm;
    let t0 = Instant::now();
    let secs = sections(&batch);
    if let Some(until) = sokki_engine::llm::cli_limited_until(&llm) {
        let wait = (until - chrono::Utc::now().timestamp()).max(60) as u64;
        log::info!(
            "word judge: the CLI's usage limit holds; the {} words wait {wait} s",
            batch.len()
        );
        requeue_until(batch, Instant::now() + Duration::from_secs(wait));
        return;
    }
    // no fallback to the built-in model when the CLI fails (llm::run_job would): it may
    // not judge (JUDGE_ON_DEVICE); the words wait and are tried again
    let result = sokki_engine::llm::open_with(&llm, &s.meetings.user_name, true).map(|m| {
        let chat = meeting_core::summary::LlmSummarizer::new(m.config());
        let mut got = HashMap::new();
        for (text, words) in &secs {
            match chat.chat_json(PROMPT, &user_message(text, words), &schema()) {
                Ok(reply) => got.extend(parse(&reply, words)),
                Err(e) => {
                    log::warn!("word judge: a paragraph failed: {e:#}");
                    // the first paragraph failing means the model is down (2 Dec 2026: a
                    // Claude usage limit made every paragraph of every retry fail, ~1000
                    // calls in a day); the whole batch waits for the next try
                    if got.is_empty() {
                        break;
                    }
                }
            }
        }
        got
    });
    let got = match result {
        Ok(got) if !got.is_empty() || secs.is_empty() => got,
        Ok(_) => {
            log::warn!(
                "word judge: no paragraph answered; the {} words wait",
                batch.len()
            );
            requeue(batch);
            return;
        }
        Err(e) => {
            log::warn!(
                "word judge: no language model for {} words: {e:#}",
                batch.len()
            );
            requeue(batch);
            return;
        }
    };
    let mut counts = [0usize; 4];
    let mut learned: Vec<(String, Action)> = Vec::new();
    let now = chrono::Utc::now().timestamp_millis();
    for w in &batch {
        let Some((verdict, correct)) = got.get(&w.word) else {
            continue; // not answered: judged again when typed again
        };
        let a = action(&w.word, *verdict, correct, FIX_ONLY_TO_KNOWN, &|x| {
            known_word(app, x)
        });
        counts[match a {
            Action::Fix { .. } => 0,
            Action::Add { .. } => 1,
            Action::Nothing if *verdict == Verdict::Unsure => 2,
            Action::Nothing => 3,
        }] += 1;
        apply(app, &w.word, &a);
        if a != Action::Nothing {
            learned.push((w.word.clone(), a.clone()));
        }
        append(
            app,
            &Judged {
                t: now,
                word: w.word.clone(),
                verdict: *verdict,
                correct: correct.clone(),
                action: a,
                undone: false,
                from: w.from.clone(),
                before: crate::typo_share::word_before(&w.context),
            },
        );
    }
    // words with no answer may come again
    {
        let mut q = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(seen) = q.as_mut().and_then(|q| q.seen.as_mut()) {
            for w in &batch {
                if !got.contains_key(&w.word) {
                    seen.remove(&w.word);
                }
            }
        }
    }
    log::info!(
        "word judge: {} words in {} paragraphs judged in {:.1} s: {} typo fixes, {} new words, {} unsure, {} not trusted, {} unanswered",
        batch.len(),
        secs.len(),
        t0.elapsed().as_secs_f64(),
        counts[0],
        counts[1],
        counts[2],
        counts[3],
        batch.len() - got.len().min(batch.len())
    );
    let _ = app.emit("word-judge-changed", ());
    if let Some(pill) = pill_for(&learned) {
        // not over a dictation, not with the overlay off, not in a test app
        let shown = crate::overlay::show_word_pill(app, pill);
        log::info!(
            "word judge: pill for {} learned, shown: {shown}",
            learned.len()
        );
    }
}

/// What the dictionary pill shows after a check: one rule as it is, with Undo; several as
/// counts, with a button to the list. Nothing when it learned nothing.
fn pill_for(learned: &[(String, Action)]) -> Option<crate::overlay::WordPill> {
    use crate::overlay::WordPill;
    Some(match learned {
        [] => return None,
        [(typed, Action::Fix { fix })] => WordPill {
            kind: "judged_fix",
            word: typed.clone(),
            long: Some(fix.clone()),
            ..Default::default()
        },
        [(typed, Action::Add { word })] => WordPill {
            kind: "judged_add",
            word: typed.clone(),
            long: Some(word.clone()),
            ..Default::default()
        },
        many => WordPill {
            kind: "judged_many",
            fixes: many
                .iter()
                .filter(|(_, a)| matches!(a, Action::Fix { .. }))
                .count() as u32,
            words: many
                .iter()
                .filter(|(_, a)| matches!(a, Action::Add { .. }))
                .count() as u32,
            ..Default::default()
        },
    })
}

/// Every rule the phone keyboard should know (`sokki_link::Request::Words`): the user's
/// words and typo fixes, whether the judge, the user or a pill made them.
pub fn rules(app: &AppHandle) -> sokki_link::WordRules {
    let s = settings::get_settings(app);
    let mut words: Vec<String> = s
        .all_vocabulary()
        .iter()
        .flat_map(|e| e.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .collect();
    words.sort();
    words.dedup();
    sokki_link::WordRules {
        words,
        fixes: s
            .typo_fixes
            .iter()
            .map(|t| (t.typed.clone(), t.fix.clone()))
            .collect(),
    }
}

/// What Sokki learned, newest first, for the Wörterbuch page.
#[tauri::command]
#[specta::specta]
pub fn word_judge_learned(app: AppHandle) -> Vec<Judged> {
    let mut all: Vec<Judged> = read_all(&app)
        .into_iter()
        .filter(|j| j.action != Action::Nothing)
        .collect();
    all.reverse();
    all.truncate(200);
    all
}

/// Undo on the Wörterbuch page: the rule goes. A typo fix taken back means the word was
/// right: it goes into the Wörterbuch. A new word taken back is never learned again.
#[tauri::command]
#[specta::specta]
pub fn word_judge_undo(app: AppHandle, word: String) -> Result<(), String> {
    let Some(j) = read_all(&app)
        .into_iter()
        .rev()
        .find(|j| j.word == word && !j.undone)
    else {
        return Err("not learned".into());
    };
    match &j.action {
        Action::Fix { .. } => {
            crate::dictionary::dictionary_remove_typo_fix(app.clone(), word.clone())?;
            crate::dictionary::add_word(&app, &word);
        }
        Action::Add { word: w } => {
            crate::dictionary::remove_word(&app, w);
            crate::dictionary::dictionary_decline_word(app.clone(), w.clone())?;
        }
        Action::Nothing => {}
    }
    append(
        &app,
        &Judged {
            t: chrono::Utc::now().timestamp_millis(),
            undone: true,
            ..j
        },
    );
    let _ = app.emit("word-judge-changed", ());
    Ok(())
}

/// The pill's Undo: as on the Wörterbuch page, and the pill goes.
#[tauri::command]
#[specta::specta]
pub fn word_judge_undo_on_pill(app: AppHandle, word: String) -> Result<(), String> {
    crate::overlay::dismiss_overlay_notice(&app);
    word_judge_undo(app, word)
}

/// The pill's "Bearbeiten" on a new word: it leaves the Wörterbuch (not declined), and the
/// Wörterbuch page opens with it in its field, to write it right and add it again.
#[tauri::command]
#[specta::specta]
pub fn word_judge_edit(app: AppHandle, word: String) -> Result<(), String> {
    let Some(j) = read_all(&app)
        .into_iter()
        .rev()
        .find(|j| j.word == word && !j.undone)
    else {
        return Err("not learned".into());
    };
    let Action::Add { word: added } = &j.action else {
        return Err("not a new word".into());
    };
    crate::dictionary::remove_word(&app, added);
    let added = added.clone();
    append(
        &app,
        &Judged {
            t: chrono::Utc::now().timestamp_millis(),
            undone: true,
            ..j
        },
    );
    let _ = app.emit("word-judge-changed", ());
    crate::dictionary::dictionary_edit_word(app, added)
}

/// The pill's "Zeigen" after a check that learned several: the Wörterbuch page, with the list.
#[tauri::command]
#[specta::specta]
pub fn word_judge_show(app: AppHandle) {
    crate::overlay::dismiss_overlay_notice(&app);
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        crate::show_main_window(&a);
        let _ = a.emit_to("main", "vocabulary-edit", String::new());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(word: &str, context: &str, app: &str) -> Waiting {
        Waiting {
            word: word.into(),
            context: context.into(),
            app: app.into(),
            from: "mac".into(),
        }
    }

    #[test]
    fn the_pill_shows_one_rule_or_counts() {
        let fix = || {
            (
                "morgne".to_string(),
                Action::Fix {
                    fix: "morgen".into(),
                },
            )
        };
        let add = || {
            (
                "quorbit".to_string(),
                Action::Add {
                    word: "Quorbit".into(),
                },
            )
        };
        assert!(pill_for(&[]).is_none());
        let p = pill_for(&[fix()]).unwrap();
        assert_eq!(
            (p.kind, p.word.as_str(), p.long.as_deref()),
            ("judged_fix", "morgne", Some("morgen"))
        );
        let p = pill_for(&[add()]).unwrap();
        assert_eq!(
            (p.kind, p.word.as_str(), p.long.as_deref()),
            ("judged_add", "quorbit", Some("Quorbit"))
        );
        let p = pill_for(&[fix(), add(), fix()]).unwrap();
        assert_eq!((p.kind, p.fixes, p.words), ("judged_many", 2, 1));
    }

    #[test]
    fn only_a_cli_or_cloud_model_judges() {
        assert!(may_judge("claude_cli"));
        assert!(may_judge("codex_cli"));
        assert!(may_judge("copilot_cli"));
        assert!(!may_judge("builtin"), "Gemma harmed 15 of 58 real words");
    }

    #[test]
    fn words_of_one_paragraph_go_together() {
        let s = sections(&[
            w("Quorbit", "Ruf Quorbit", "a"),
            w("morgne", "Ruf Quorbit morgne", "a"),
            w("Zelvan", "Zelvan", "b"),
            w("Quorbit", "Quorbit", "b"),
        ]);
        assert_eq!(
            s,
            vec![
                (
                    "Ruf Quorbit morgne".to_string(),
                    vec!["Quorbit".to_string(), "morgne".to_string()]
                ),
                ("Zelvan".to_string(), vec!["Zelvan".to_string()]),
                ("Quorbit".to_string(), vec!["Quorbit".to_string()]),
            ]
        );
    }

    #[test]
    fn an_answer_is_read_by_word_or_by_position() {
        let words = vec!["morgne".to_string(), "Quorbit".to_string()];
        let got = parse(
            r#"{"words":[{"word":"morgne","verdict":"typo","correct":"morgen"},{"word":"quorbit","verdict":"new_word","correct":"Quorbit"}]}"#,
            &words,
        );
        assert_eq!(got["morgne"], (Verdict::Typo, "morgen".into()));
        assert_eq!(got["Quorbit"], (Verdict::NewWord, "Quorbit".into()));
        assert!(parse("not json", &words).is_empty());
    }

    #[test]
    fn a_typo_verdict_becomes_a_fix() {
        let known = |w: &str| ["morgen", "mehr", "als"].contains(&w);
        assert_eq!(
            action("morgne", Verdict::Typo, "morgen", false, &known),
            Action::Fix {
                fix: "morgen".into()
            }
        );
        assert_eq!(
            action("mehrals", Verdict::Typo, "mehr als", false, &known),
            Action::Fix {
                fix: "mehr als".into()
            }
        );
        // a compound the Mac's dictionary lacks is fixed too (the guard is off)
        assert_eq!(
            action(
                "Zelvanstrase",
                Verdict::Typo,
                "Zelvanstraße",
                FIX_ONLY_TO_KNOWN,
                &known
            ),
            Action::Fix {
                fix: "Zelvanstraße".into()
            }
        );
        // with the guard: only to a known word
        assert_eq!(
            action("Zelvan", Verdict::Typo, "Zelvann", true, &known),
            Action::Nothing
        );
        assert_eq!(
            action("morgne", Verdict::Typo, "morgne", false, &known),
            Action::Nothing
        );
        assert_eq!(
            action("morgne", Verdict::Unsure, "morgne", false, &known),
            Action::Nothing
        );
        // not a word: no rule
        assert_eq!(
            action("morgne", Verdict::Typo, "morgen!", false, &known),
            Action::Nothing
        );
    }

    #[test]
    fn a_new_word_is_added_with_its_usual_capitals_only() {
        let known = |_: &str| false;
        assert_eq!(
            action("quorbit", Verdict::NewWord, "Quorbit", false, &known),
            Action::Add {
                word: "Quorbit".into()
            }
        );
        assert_eq!(
            action("quorbit", Verdict::NewWord, "Quorbitt", false, &known),
            Action::Nothing
        );
    }
}

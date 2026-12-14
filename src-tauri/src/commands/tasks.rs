//! The Aufgaben page (design 1 "Liste + Erledigen lassen", standard A,
//! Robin 2026-12-10): every task from every meeting, ticked off where it
//! stands (the meeting's note), and one task at a time handed to the
//! person's Claude Code or Codex. What the agent prepares waits at the
//! task itself (`workflows_view().waiting`, decided with `workflows_item`).
//! Every command here runs off the main thread.

use serde::Serialize;
use sokki_engine::hooks::{HookEvent, Meta};
use specta::Type;
use std::io::Write;
use std::process::{Command, Stdio};
use tauri::{AppHandle, Emitter};

/// One task from one meeting's note, as the index has it.
#[derive(Debug, Clone, Serialize, Type)]
pub struct TaskRow {
    pub meeting_id: String,
    pub meeting_title: String,
    /// When the meeting started, RFC 3339.
    pub date: String,
    pub text: String,
    pub owner: Option<String>,
    /// Owned by the person (person id "me").
    pub mine: bool,
    pub done: bool,
    /// Where the transcript says it, ms into the meeting.
    pub at_ms: Option<f64>,
    /// What was said there.
    pub quote: Option<String>,
    /// "bis Freitag" as said.
    pub due_text: Option<String>,
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

fn rows(app: &AppHandle) -> Result<Vec<TaskRow>, String> {
    let p = crate::local_index::paths(app).ok_or("no app data folder")?;
    let ix = sokki_index::Index::open(&p.index).map_err(|e| format!("{e:#}"))?;
    let o = sokki_index::ListOpts {
        n: 5_000,
        max_tokens: 50_000_000,
        ..Default::default()
    };
    let v = sokki_index::query::items(&ix, "task", None, None, None, None, &o)
        .map_err(|e| format!("{e:#}"))?;
    let s = |v: &serde_json::Value, k: &str| v[k].as_str().map(str::to_string);
    Ok(v["results"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|r| TaskRow {
            meeting_id: s(r, "meeting").unwrap_or_default(),
            meeting_title: s(r, "title").unwrap_or_default(),
            date: s(r, "date").unwrap_or_default(),
            text: s(r, "text").unwrap_or_default(),
            owner: s(r, "owner"),
            mine: r["owner_person_id"].as_str() == Some("me"),
            done: r["status"].as_str() == Some("done"),
            at_ms: cite_ms(r),
            quote: r["evidence"]["quote"].as_str().map(str::to_string),
            due_text: s(r, "due_text"),
        })
        .collect())
}

/// The evidence's place in ms, from its cite ("m:<id>@mm:ss").
fn cite_ms(r: &serde_json::Value) -> Option<f64> {
    let c = r["evidence"]["cite"].as_str()?;
    let (_, t) = c.rsplit_once('@')?;
    let mut ms = 0f64;
    for part in t.split(':') {
        ms = ms * 60.0 + part.parse::<f64>().ok()?;
    }
    Some(ms * 1000.0)
}

/// Every task from every meeting, newest meeting first.
#[tauri::command]
#[specta::specta]
pub async fn tasks_list(app: AppHandle) -> Result<Vec<TaskRow>, String> {
    blocking(move || rows(&app)).await
}

/// Ticks (`done`) or unticks a task in its meeting's note.
#[tauri::command]
#[specta::specta]
pub async fn task_set_done(
    app: AppHandle,
    meeting_id: String,
    text: String,
    done: bool,
) -> Result<(), String> {
    blocking(move || {
        let p = crate::local_index::paths(&app).ok_or("no app data folder")?;
        let _g = crate::local_index::LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let ix = sokki_index::Index::open(&p.index).map_err(|e| format!("{e:#}"))?;
        sokki_index::write::task_set_done(&ix, &p, &meeting_id, &text, done)
            .map_err(|e| format!("{e:#}"))?;
        log::info!("Tasks: a task {}", if done { "ticked" } else { "unticked" });
        Ok(())
    })
    .await
}

/// How a hand-over ended, for the row that shows it running.
#[derive(Debug, Clone, Serialize)]
pub struct TaskHandOffDone {
    pub meeting_id: String,
    pub text: String,
    pub ok: bool,
    /// The last lines of the agent's output when it failed.
    pub error: Option<String>,
}

/// "Erledigen lassen": hands this one task to the person's Claude Code or
/// Codex (`agent`), the same run as "Neue Aufgaben" after a meeting
/// (`sokki workflow tasks`), and returns at once. What it prepares joins
/// what already waits for the meeting; [`TaskHandOffDone`] says when it
/// ended.
#[tauri::command]
#[specta::specta]
pub async fn task_hand_off(
    app: AppHandle,
    meeting_id: String,
    text: String,
    agent: String,
) -> Result<(), String> {
    if agent != "claude" && agent != "codex" {
        return Err(format!("unknown agent {agent:?}"));
    }
    let p = crate::local_index::paths(&app).ok_or("no app data folder")?;
    let rec = sokki_index::sync::records(&p.meetings_dir)
        .into_iter()
        .find(|r| r.id == meeting_id)
        .ok_or("meeting not found")?;
    let bin = crate::commands::workflows::sokki_bin(&app)
        .map(|b| b.to_string_lossy().into_owned())
        .unwrap_or_else(|| "sokki".into());
    let mut event = HookEvent::meeting(
        "meeting.note_ready",
        &meeting_id,
        rec.note_path.as_deref().map(std::path::Path::new),
        Meta {
            title: rec.title.clone(),
            started_at: Some(rec.started_at.clone()),
            app: rec.source_app.clone(),
            ..Default::default()
        },
    );
    // The person handed it over, so it is theirs to do, whoever was named.
    event.content.tasks = Some(vec![sokki_engine::hooks::event::Task {
        text: text.clone(),
        owner: Some("Ich".into()),
        done: false,
    }]);
    let input = serde_json::to_string(&event).map_err(|e| e.to_string())?;
    let env = crate::hooks::env(&app);
    log::info!("Tasks: one task handed to {agent}");
    std::thread::spawn(move || {
        let result = (|| -> Result<(), String> {
            let mut child = Command::new(&bin)
                .args(["workflow", "tasks", "--agent", &agent])
                .envs(env)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("{bin}: {e}"))?;
            if let Some(mut s) = child.stdin.take() {
                let _ = s.write_all(input.as_bytes());
            }
            let out = child.wait_with_output().map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(())
            } else {
                let err = String::from_utf8_lossy(&out.stderr);
                let tail: Vec<&str> = err.lines().rev().take(3).collect();
                Err(tail.into_iter().rev().collect::<Vec<_>>().join("\n"))
            }
        })();
        if let Err(e) = &result {
            log::warn!("Tasks: hand-over failed: {e}");
        }
        let _ = app.emit(
            "task-hand-off-done",
            TaskHandOffDone {
                meeting_id,
                text,
                ok: result.is_ok(),
                error: result.err(),
            },
        );
    });
    Ok(())
}

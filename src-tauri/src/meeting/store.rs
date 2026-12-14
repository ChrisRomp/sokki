//! The list of meetings shown in the app: one JSON index file next to the
//! meeting audio. A record follows a meeting from recording to its note.
//!
//! The note itself lives in the notes folder as Markdown; this index only
//! remembers where it went, so the app can open it, reprocess it or delete it.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Where a meeting is in its life.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MeetingStatus {
    Recording,
    /// `stage`: "waiting" (queued), "decoding", "diarizing", "transcribing", "summarizing" or "writing".
    /// `progress`: 0..=1 within the whole job, when known.
    Processing {
        stage: String,
        progress: Option<f32>,
    },
    Done,
    Failed {
        error: String,
    },
}

/// Why a done meeting's note has no summary although summaries are on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SummaryMissing {
    /// The language model wasn't ready; the summary is added once it is.
    Waiting,
    /// The language model answered but the summary failed; the card offers
    /// to try again.
    Failed,
}

impl From<sokki_engine::SummaryMissing> for SummaryMissing {
    fn from(m: sokki_engine::SummaryMissing) -> Self {
        match m {
            sokki_engine::SummaryMissing::Waiting => Self::Waiting,
            sokki_engine::SummaryMissing::Failed => Self::Failed,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct MeetingRecord {
    pub id: String,
    /// Local start time, RFC 3339.
    pub started_at: String,
    pub duration_s: f64,
    pub status: MeetingStatus,
    /// Track files in the meeting's audio folder ("mic.flac", "system.flac").
    pub tracks: Vec<String>,
    /// The meeting app that held the microphone, if detection saw one.
    pub source_app: Option<String>,
    pub title: Option<String>,
    pub note_path: Option<String>,
    pub speakers: Vec<String>,
    /// Problems that did not stop the note, one short sentence each (e.g.
    /// the summary model was offline). The error text is in the log.
    pub warnings: Vec<String>,
    /// The button for a warning, keyed by its line: the line said what's
    /// wrong, the button fixes it right there (`crate::fix`, such as "Gmail
    /// verbinden" under "Notes not sent: Gmail is no longer connected.").
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub warning_fixes: std::collections::BTreeMap<String, crate::fix::Fix>,
    /// Set while the note lacks a summary that should be there.
    #[serde(default)]
    pub summary_missing: Option<SummaryMissing>,
    /// When the audio was deleted, if it was.
    pub audio_deleted: bool,
    /// Until when (RFC 3339) a few seconds of each speaker stay after the
    /// audio was deleted (`meetings.speaker_sample_hours`), so the user can
    /// still hear who speaks. `None`: no samples.
    #[serde(default)]
    pub samples_until: Option<String>,
    /// The person chose to keep this meeting's recording, whatever
    /// `meetings.keep_audio_days` says (a doctor's visit to listen to again).
    #[serde(default)]
    pub keep_audio: bool,
    /// After processing: `true` for an online meeting (someone spoke on the
    /// system track), `false` for everything on one microphone.
    #[serde(default)]
    pub online: Option<bool>,
    /// The person typed this title; nothing replaces it.
    #[serde(default)]
    pub title_by_hand: bool,
    /// The title is a first guess from the live transcript, until the
    /// summary names the meeting.
    #[serde(default)]
    pub title_provisional: bool,
    /// The sample meeting (`meeting::sample`): invented people, shown as a
    /// sample, left out of "Your data" and the milestones.
    #[serde(default)]
    pub sample: bool,
    /// The notes went to the meeting's attendees (`meeting/mail.rs`).
    #[serde(default)]
    pub mailed: Option<Mailed>,
    /// A note the person typed without a recording ("+ Notiz"): no audio,
    /// never processed. Its text is `notes.md` in its folder
    /// ([`super::own_notes`]). Starting a recording from it makes a meeting.
    #[serde(default)]
    pub note_only: bool,
    /// The model that wrote the summary, as "provider|model"
    /// (`sokki_engine::llm::model_key`). None: no summary, or from before
    /// it was recorded.
    #[serde(default)]
    pub summary_model: Option<String>,
    /// Sokki is bringing the summary along with a speaker named again
    /// (`meeting/summary_names.rs`). Never left set by a quit.
    #[serde(default)]
    pub summary_updating: bool,
    /// When the automatic mail goes out (RFC 3339): 15 minutes after the
    /// note is done, so a wrong name can be fixed first (Robin, 3 Dec 2026;
    /// `meeting/mail.rs`). None when nothing waits.
    #[serde(default)]
    pub mail_at: Option<String>,
    /// The person said "Nicht senden": the automatic mail doesn't go.
    #[serde(default)]
    pub mail_held: bool,
    /// People who were in the meeting but said nothing, added by hand
    /// (Robin, 4 Dec 2026: someone joined the call unplanned and never
    /// spoke). In the note's participants and the mail, not a speaker.
    #[serde(default)]
    pub present: Vec<String>,
    /// "Neu zusammenfassen": running, done (the summary before it is kept,
    /// "Vorherige zurück"), or failed (`meeting/summary_redo.rs`).
    #[serde(default)]
    pub summary_redo: Option<SummaryRedo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SummaryRedo {
    Running,
    Done,
    Failed,
}

impl MeetingRecord {
    /// Everyone in the meeting: its speakers, then those added by hand,
    /// each once.
    pub fn people(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in self.speakers.iter().chain(self.present.iter()) {
            if !out.contains(p) {
                out.push(p.clone());
            }
        }
        out
    }
}

/// When the notes were mailed, and to whom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Mailed {
    /// RFC 3339.
    pub at: String,
    /// The addresses, lower case.
    pub to: Vec<String>,
    /// Sent by the automatic setting, not the button.
    pub auto: bool,
}

/// The meeting index, safe to share between threads.
pub struct MeetingStore {
    root: PathBuf,
    records: Mutex<Vec<MeetingRecord>>,
}

impl MeetingStore {
    /// Opens (or creates) the index under `root`. Meetings left in
    /// `Recording` or `Processing` by a crash are marked failed, so they can
    /// be reprocessed from their audio. Old meetings without speech go to
    /// the Trash ([`trash_no_speech`]).
    pub fn open(root: &Path) -> Result<Self> {
        std::fs::create_dir_all(root).with_context(|| format!("creating {}", root.display()))?;
        let path = root.join("index.json");
        let mut records: Vec<MeetingRecord> = match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
                log::warn!("Meeting index unreadable ({e}); starting a new one");
                let _ = std::fs::rename(&path, root.join("index.corrupt.json"));
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        for r in &mut records {
            upgrade_warnings(r);
            known_fixes(r);
            if matches!(
                r.status,
                MeetingStatus::Recording | MeetingStatus::Processing { .. }
            ) {
                r.status = MeetingStatus::Failed {
                    error: "Interrupted: the app quit while this meeting was in progress.".into(),
                };
            }
        }
        for r in &mut records {
            r.summary_updating = false;
            if r.summary_redo == Some(SummaryRedo::Running) {
                r.summary_redo = None;
            }
        }
        trash_no_speech(root, &mut records);
        let store = Self {
            root: root.to_path_buf(),
            records: Mutex::new(records),
        };
        store.save()?;
        Ok(store)
    }
    /// The audio folder of one meeting.
    pub fn audio_dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    /// Newest first.
    pub fn list(&self) -> Vec<MeetingRecord> {
        let mut v = self.lock().clone();
        v.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        v
    }

    pub fn get(&self, id: &str) -> Option<MeetingRecord> {
        self.lock().iter().find(|r| r.id == id).cloned()
    }

    pub fn insert(&self, record: MeetingRecord) -> Result<()> {
        {
            let mut g = self.lock();
            g.retain(|r| r.id != record.id);
            let mut record = record;
            known_fixes(&mut record);
            g.push(record);
        }
        self.save()
    }

    /// Applies `f` to the record and saves. Returns the updated record.
    pub fn update(&self, id: &str, f: impl FnOnce(&mut MeetingRecord)) -> Result<MeetingRecord> {
        let updated = {
            let mut g = self.lock();
            let r = g
                .iter_mut()
                .find(|r| r.id == id)
                .with_context(|| format!("meeting {id} not found"))?;
            f(r);
            known_fixes(r);
            r.clone()
        };
        self.save()?;
        Ok(updated)
    }

    /// Removes the record and its audio folder. The note is left alone.
    pub fn remove(&self, id: &str) -> Result<()> {
        self.lock().retain(|r| r.id != id);
        let dir = self.audio_dir(id);
        if dir.starts_with(&self.root) && dir != self.root && dir.exists() {
            std::fs::remove_dir_all(&dir).with_context(|| format!("deleting {}", dir.display()))?;
        }
        self.save()
    }

    /// Moves the meeting's audio folder to the Trash (the person can put it
    /// back) and removes the record. The note, if any, is left alone.
    pub fn trash(&self, id: &str) -> Result<()> {
        let dir = self.audio_dir(id);
        if dir.starts_with(&self.root) && dir != self.root && dir.exists() {
            move_to_trash(&dir)?;
        }
        self.lock().retain(|r| r.id != id);
        self.save()
    }

    fn save(&self) -> Result<()> {
        let text = serde_json::to_string_pretty(&*self.lock())?;
        let tmp = self.root.join("index.json.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, self.root.join("index.json"))?;
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<MeetingRecord>> {
        self.records.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Meetings with nothing in them leave the list: their audio and note go to
/// the Trash, where Finder can put them back. Robin (2026-11-25): "Would be
/// great to delete them anyways"; (2026-11-29): "at least the meeting note
/// should not stay around as trash". A meeting the person named stays, and
/// one whose transcription failed (the audio had speech). When the Trash
/// refuses the audio, the meeting stays too.
fn trash_no_speech(root: &Path, records: &mut Vec<MeetingRecord>) {
    records.retain(|r| {
        let Some(why) = nothing_in_it(r) else {
            return true;
        };
        let dir = root.join(&r.id);
        if dir.starts_with(root) && dir != root && dir.exists() {
            if let Err(e) = move_to_trash(&dir) {
                log::warn!("Meeting {}: {why}, but kept: {e:#}", r.id);
                return true;
            }
        }
        if let Some(note) = r.note_path.as_deref().map(Path::new) {
            if let Err(e) = move_to_trash(note) {
                log::warn!("Meeting {}: its empty note stays: {e:#}", r.id);
            }
        }
        log::info!(
            "Meeting {} ({:.0} s, {}): {why}; moved to the Trash",
            r.id,
            r.duration_s,
            r.source_app.as_deref().unwrap_or("no app")
        );
        false
    });
}

/// Why a meeting holds nothing worth keeping, or `None` when it does:
/// - nothing was recorded (no track, e.g. the microphone never delivered);
/// - its note says nobody spoke (written before 2026-11-25);
/// - its transcript has fewer than [`sokki_engine::MIN_WORDS`] words
///   (written before 2026-11-29).
fn nothing_in_it(r: &MeetingRecord) -> Option<&'static str> {
    if r.sample || r.title_by_hand {
        return None;
    }
    match &r.status {
        MeetingStatus::Failed { error } if r.tracks.is_empty() && error == NOTHING_RECORDED => {
            return Some("nothing recorded");
        }
        MeetingStatus::Done => {}
        _ => return None,
    }
    let failed = meeting_core::pipeline::PARTS_NOT_TRANSCRIBED;
    if r.warnings.iter().any(|w| w == failed) {
        return None;
    }
    let md = std::fs::read_to_string(r.note_path.as_deref()?).ok()?;
    if meeting_core::note::is_no_speech_note(&md) {
        return Some("no speech");
    }
    // Only a transcript in today's shape counts: a note whose lines can't be
    // read back (older shape, edited by hand) stays.
    let segments = meeting_core::note::transcript_from_note(&md).segments;
    let words: usize = segments
        .iter()
        .map(|s| s.text.split_whitespace().count())
        .sum();
    (!segments.is_empty() && words < sokki_engine::MIN_WORDS).then_some("next to nothing said")
}

/// The card's line for a meeting with no track at all. New ones go to the
/// Trash at the stop; this matches the ones left from before.
pub const NOTHING_RECORDED: &str = "Nothing was recorded.";

/// Moves a file or folder to the Trash, where Finder can put it back.
#[cfg(all(target_os = "macos", not(test)))]
pub fn move_to_trash(path: &Path) -> Result<()> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| {
            anyhow::anyhow!(
                "moving {} to the Trash: {}",
                path.display(),
                e.localizedDescription()
            )
        })
}

/// Tests leave the person's Trash alone: "trash" next to the item instead.
#[cfg(test)]
pub fn move_to_trash(path: &Path) -> Result<()> {
    let name = path.file_name().context("nothing to move")?;
    let trash = path.parent().context("no parent")?.join("trash");
    std::fs::create_dir_all(&trash)?;
    std::fs::rename(path, trash.join(name))?;
    Ok(())
}

/// Moves a file or folder to the Recycle Bin, where Explorer can put it
/// back (`SHFileOperationW` with undo, no dialog).
#[cfg(all(target_os = "windows", not(test)))]
pub fn move_to_trash(path: &Path) -> Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
        SHFILEOPSTRUCTW,
    };
    // A list of paths, each NUL-terminated, the list ending in one more NUL.
    let from: Vec<u16> = path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain([0, 0])
        .collect();
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    // SAFETY: `from` outlives the call; no window, no progress callback.
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 || op.fAnyOperationsAborted.as_bool() {
        anyhow::bail!(
            "moving {} to the Recycle Bin: error {code:#x}",
            path.display()
        );
    }
    Ok(())
}

/// Moves a file or folder to the Trash, where Finder can put it back.
#[cfg(all(not(any(target_os = "macos", target_os = "windows")), not(test)))]
pub fn move_to_trash(path: &Path) -> Result<()> {
    anyhow::bail!("no Trash for {} on this system", path.display())
}

/// The buttons for warnings Sokki writes without knowing the app: a line
/// that says which setting is missing gets the button that opens it
/// (docs/design/fix-in-place.md). Lines whose fix went away lose it.
fn known_fixes(r: &mut MeetingRecord) {
    use crate::fix::{Fix, SystemPane};
    let audio = super::system_audio_warning();
    for w in &r.warnings {
        if *w == audio && SystemPane::ScreenRecording.url().is_some() && cfg!(target_os = "macos") {
            r.warning_fixes
                .entry(w.clone())
                .or_insert(Fix::SystemSettings {
                    // "Screen & System Audio Recording" holds the audio-only
                    // list too (support.apple.com/guide/mac-help/mchl2844ecab).
                    pane: SystemPane::ScreenRecording,
                });
        }
    }
    let warnings = &r.warnings;
    r.warning_fixes.retain(|line, _| warnings.contains(line));
}

/// Records written before 0.2.5 kept raw error text in `warnings` (model
/// URLs, hashes, ggml logs). Turns them into the card's short sentences;
/// the error text was logged when it happened. A note that waits for its
/// summary gets [`SummaryMissing::Waiting`], so it is summarized later.
fn upgrade_warnings(r: &mut MeetingRecord) {
    use meeting_core::pipeline::{PARTS_NOT_TRANSCRIBED, SPEAKERS_NOT_SEPARATED};
    if r.warnings.is_empty() {
        return;
    }
    let mut out: Vec<String> = Vec::new();
    let mut summary = false;
    for w in std::mem::take(&mut r.warnings) {
        let new = if w.starts_with("Diarization failed") || w.starts_with("Speakers not separated")
        {
            Some(SPEAKERS_NOT_SEPARATED.to_string())
        } else if w.starts_with("Transcription failed for")
            || w.ends_with("transcriber calls failed in total.")
        {
            Some(PARTS_NOT_TRANSCRIBED.to_string())
        } else if w.starts_with("No summary:") {
            summary = true;
            None
        } else if w.starts_with("Speaker detection on the GPU failed")
            || w.starts_with("Transcript correction partly skipped")
            || w.starts_with("Transcribing ")
        {
            None
        } else if w.starts_with("Only the microphone was recorded; system audio was unavailable")
            || w.starts_with("Only the microphone was recorded. To record calls too")
        {
            Some(super::system_audio_warning())
        } else if w.starts_with("Microphone problem during the recording") {
            Some(super::MIC_PROBLEM.to_string())
        } else {
            Some(w)
        };
        if let Some(new) = new {
            if !out.contains(&new) {
                out.push(new);
            }
        }
    }
    if summary && r.note_path.is_some() && r.summary_missing.is_none() {
        r.summary_missing = Some(SummaryMissing::Waiting);
    }
    if r.summary_missing == Some(SummaryMissing::Waiting)
        && !out.iter().any(|w| w == sokki_engine::SUMMARY_WAITING)
    {
        out.push(sokki_engine::SUMMARY_WAITING.to_string());
    }
    r.warnings = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_audio_line_gets_its_settings_button() {
        let mut r = record("m", "2026-12-14T10:00:00+01:00", MeetingStatus::Done);
        // The line as written before 14 Dec 2026, with the path in it.
        r.warnings = vec!["Only the microphone was recorded. To record calls too, allow System Audio Recording for Sokki in System Settings → Privacy & Security.".into()];
        upgrade_warnings(&mut r);
        known_fixes(&mut r);
        assert_eq!(r.warnings, vec![crate::meeting::system_audio_warning()]);
        #[cfg(target_os = "macos")]
        assert_eq!(
            r.warning_fixes.get(&r.warnings[0]),
            Some(&crate::fix::Fix::SystemSettings {
                pane: crate::fix::SystemPane::ScreenRecording
            })
        );
        // The line gone: its button goes too.
        r.warnings.clear();
        known_fixes(&mut r);
        assert!(r.warning_fixes.is_empty());
    }

    #[test]
    fn old_raw_warnings_become_short_sentences() {
        let mut r = record("m", "2026-11-19T16:36:00+01:00", MeetingStatus::Done);
        r.note_path = Some("/notes/2026-11-19 1636 Meeting.md".into());
        r.warnings = vec![
            "Diarization failed for the microphone track (checksum mismatch for https://x: expected a, got b); treating the whole track as one speaker.".into(),
            "Diarization failed for the system audio track (checksum mismatch for https://x: expected a, got b); treating the whole track as one speaker.".into(),
            "Speaker detection on the GPU failed (diarization worker failed (exit status: 1): ggml_metal_device_init: …); the CPU was used instead (slower).".into(),
            "No summary: connection refused".into(),
            "About 3 s of microphone audio were lost (the disk was too slow).".into(),
        ];
        upgrade_warnings(&mut r);
        assert_eq!(
            r.warnings,
            vec![
                meeting_core::pipeline::SPEAKERS_NOT_SEPARATED.to_string(),
                "About 3 s of microphone audio were lost (the disk was too slow).".into(),
                sokki_engine::SUMMARY_WAITING.to_string(),
            ]
        );
        assert_eq!(r.summary_missing, Some(SummaryMissing::Waiting));
        // A second load changes nothing.
        let before = r.clone();
        upgrade_warnings(&mut r);
        assert_eq!(r, before);
    }

    #[test]
    fn people_are_the_speakers_then_those_added_by_hand_once() {
        let mut r = record("m", "2026-12-03T10:00:00+01:00", MeetingStatus::Done);
        r.speakers = vec!["Ich".into(), "Lea".into()];
        r.present = vec!["Mia".into(), "Lea".into()];
        assert_eq!(r.people(), vec!["Ich", "Lea", "Mia"]);
        // A record saved before the field loads with nobody added.
        let mut v = serde_json::to_value(&r).unwrap();
        v.as_object_mut().unwrap().remove("present");
        let old: MeetingRecord = serde_json::from_value(v).unwrap();
        assert!(old.present.is_empty());
    }

    fn record(id: &str, started: &str, status: MeetingStatus) -> MeetingRecord {
        MeetingRecord {
            id: id.into(),
            started_at: started.into(),
            duration_s: 60.0,
            status,
            tracks: vec!["mic.flac".into()],
            source_app: None,
            title: None,
            note_path: None,
            speakers: vec![],
            warnings: vec![],
            warning_fixes: Default::default(),
            summary_missing: None,
            audio_deleted: false,
            samples_until: None,
            keep_audio: false,
            online: None,
            title_by_hand: false,
            title_provisional: false,
            sample: false,
            mailed: None,
            note_only: false,
            summary_model: None,
            summary_updating: false,
            mail_at: None,
            mail_held: false,
            present: Vec::new(),
            summary_redo: None,
        }
    }

    fn tempdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hm-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn old_meetings_without_speech_go_to_the_trash() {
        let dir = tempdir("nospeech");
        let notes = dir.join("notes");
        std::fs::create_dir_all(&notes).unwrap();
        let empty = "# Meeting 2026-11-24 14:43\n\n## Transkript\n\n_Keine Sprache erkannt._\n";
        let spoken =
            "# Plan\n\n## Transkript\n\n**[00:03] Anna:** Hallo, wie war dein Wochenende?\n";
        let two_words = "# Treffen ohne Inhalt\n\n## Zusammenfassung\n\n- Nichts.\n\n## Transkript\n\n**[00:40] Speaker 1:** Okay gut.\n";
        let old_shape = "# Alt\n\n## Transkript\n\nAnna sagt hallo.\n";
        let mut records = Vec::new();
        for (id, md, by_hand) in [
            ("e", empty, false),
            ("s", spoken, false),
            ("named", empty, true),
            ("two", two_words, false),
            ("old", old_shape, false),
        ] {
            let note = notes.join(format!("{id}.md"));
            std::fs::write(&note, md).unwrap();
            std::fs::create_dir_all(dir.join(id)).unwrap();
            std::fs::write(dir.join(id).join("mic.flac"), b"x").unwrap();
            let mut r = record(id, "2026-11-24T14:43:00+01:00", MeetingStatus::Done);
            r.note_path = Some(note.to_string_lossy().into_owned());
            r.title_by_hand = by_hand;
            records.push(r);
        }
        // Its transcription failed: the audio had speech, it stays.
        let mut broken = record("broken", "2026-11-24T15:00:00+01:00", MeetingStatus::Done);
        let note = notes.join("broken.md");
        std::fs::write(&note, two_words).unwrap();
        broken.note_path = Some(note.to_string_lossy().into_owned());
        broken.warnings = vec![meeting_core::pipeline::PARTS_NOT_TRANSCRIBED.into()];
        records.push(broken);
        // The microphone never delivered: no track, no note.
        let mut nothing = record(
            "nothing",
            "2026-11-29T04:47:00+01:00",
            MeetingStatus::Failed {
                error: NOTHING_RECORDED.into(),
            },
        );
        nothing.tracks = vec![];
        std::fs::create_dir_all(dir.join("nothing")).unwrap();
        records.push(nothing);
        // A failed meeting with audio stays: it can be processed again.
        records.push(record(
            "interrupted",
            "2026-11-24T16:00:00+01:00",
            MeetingStatus::Failed {
                error: "Interrupted.".into(),
            },
        ));
        std::fs::write(
            dir.join("index.json"),
            serde_json::to_string(&records).unwrap(),
        )
        .unwrap();
        let s = MeetingStore::open(&dir).unwrap();
        let mut ids: Vec<String> = s.list().into_iter().map(|r| r.id).collect();
        ids.sort();
        assert_eq!(ids, ["broken", "interrupted", "named", "old", "s"]);
        assert!(dir.join("trash").join("two").join("mic.flac").exists());
        assert!(notes.join("trash").join("two.md").exists());
        assert!(dir.join("trash").join("nothing").exists());
        // Moved, not deleted.
        assert!(!dir.join("e").exists() && dir.join("trash").join("e").join("mic.flac").exists());
        assert!(!notes.join("e.md").exists() && notes.join("trash").join("e.md").exists());
        assert!(notes.join("s.md").exists() && notes.join("named.md").exists());
        // Saved: the next start finds the same list.
        drop(s);
        assert_eq!(MeetingStore::open(&dir).unwrap().list().len(), 5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trash_moves_the_audio_and_forgets_the_meeting() {
        let dir = tempdir("trash");
        let s = MeetingStore::open(&dir).unwrap();
        s.insert(record(
            "a",
            "2026-11-17T09:00:00+01:00",
            MeetingStatus::Done,
        ))
        .unwrap();
        std::fs::create_dir_all(s.audio_dir("a")).unwrap();
        std::fs::write(s.audio_dir("a").join("mic.flac"), b"x").unwrap();
        s.trash("a").unwrap();
        assert!(s.get("a").is_none());
        assert!(dir.join("trash").join("a").join("mic.flac").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn persists_and_lists_newest_first() {
        let dir = tempdir("persist");
        let s = MeetingStore::open(&dir).unwrap();
        s.insert(record(
            "a",
            "2026-11-17T09:00:00+01:00",
            MeetingStatus::Done,
        ))
        .unwrap();
        s.insert(record(
            "b",
            "2026-11-17T10:00:00+01:00",
            MeetingStatus::Done,
        ))
        .unwrap();
        drop(s);
        let s = MeetingStore::open(&dir).unwrap();
        let ids: Vec<_> = s.list().into_iter().map(|r| r.id).collect();
        assert_eq!(ids, vec!["b", "a"]);
    }

    #[test]
    fn interrupted_meetings_become_failed_on_open() {
        let dir = tempdir("interrupt");
        let s = MeetingStore::open(&dir).unwrap();
        s.insert(record("a", "t1", MeetingStatus::Recording))
            .unwrap();
        s.insert(record(
            "b",
            "t2",
            MeetingStatus::Processing {
                stage: "transcribing".into(),
                progress: None,
            },
        ))
        .unwrap();
        drop(s);
        let s = MeetingStore::open(&dir).unwrap();
        assert!(s
            .list()
            .iter()
            .all(|r| matches!(r.status, MeetingStatus::Failed { .. })));
    }

    #[test]
    fn update_and_remove_deletes_audio() {
        let dir = tempdir("remove");
        let s = MeetingStore::open(&dir).unwrap();
        s.insert(record("m1", "t", MeetingStatus::Done)).unwrap();
        std::fs::create_dir_all(s.audio_dir("m1")).unwrap();
        std::fs::write(s.audio_dir("m1").join("mic.flac"), b"x").unwrap();
        let r = s.update("m1", |r| r.title = Some("Hi".into())).unwrap();
        assert_eq!(r.title.as_deref(), Some("Hi"));
        s.remove("m1").unwrap();
        assert!(s.get("m1").is_none());
        assert!(!s.audio_dir("m1").exists());
    }

    #[test]
    fn corrupt_index_is_set_aside() {
        let dir = tempdir("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.json"), "{not json").unwrap();
        let s = MeetingStore::open(&dir).unwrap();
        assert!(s.list().is_empty());
        assert!(dir.join("index.corrupt.json").exists());
    }
}

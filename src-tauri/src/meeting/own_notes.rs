//! The person's own notes of a meeting, kept next to its audio as
//! `meetings/<id>/notes.md` ([`meeting_core::own_notes`]). Saved as they
//! are typed; deleting the audio keeps them.

use anyhow::{Context, Result};
use meeting_core::own_notes::{self, NoteLine};
use std::path::PathBuf;

use super::store::{MeetingRecord, MeetingStatus, MeetingStore};

fn path(store: &MeetingStore, id: &str) -> PathBuf {
    store.audio_dir(id).join(own_notes::FILE_NAME)
}

/// The meeting's notes, every line as typed.
pub fn read(store: &MeetingStore, id: &str) -> Vec<NoteLine> {
    std::fs::read_to_string(path(store, id))
        .map(|md| own_notes::parse(&md))
        .unwrap_or_default()
}

/// What processing hands the engine; `None` when nothing was typed.
pub fn for_processing(store: &MeetingStore, id: &str) -> Option<sokki_engine::OwnNotes> {
    let lines = read(store, id);
    if own_notes::content_lines(&lines).is_empty() {
        return None;
    }
    Some(sokki_engine::OwnNotes {
        id: id.to_string(),
        lines,
    })
}

/// Seconds since the recording started, while it records.
fn seconds_in(record: &MeetingRecord) -> Option<u32> {
    if record.status != MeetingStatus::Recording {
        return None;
    }
    let start = chrono::DateTime::parse_from_rfc3339(&record.started_at).ok()?;
    let secs = chrono::Local::now()
        .signed_duration_since(start)
        .num_seconds();
    u32::try_from(secs).ok()
}

/// Longest title a note takes from its first line.
const TITLE_CHARS: usize = 80;

/// A note's title: its first line, unless the person typed one.
fn title_from(lines: &[NoteLine]) -> Option<String> {
    let first = own_notes::content_lines(lines).into_iter().next()?;
    let t: String = first.chars().take(TITLE_CHARS).collect();
    Some(t.trim().to_string()).filter(|t| !t.is_empty())
}

/// A new, empty note without a recording ("+ Notiz"). Older notes that
/// were never typed into go, so clicking "+ Notiz" twice leaves one.
pub fn new_note(store: &MeetingStore) -> Result<MeetingRecord> {
    for r in store.list() {
        if r.note_only && !r.title_by_hand && !path(store, &r.id).exists() {
            store.remove(&r.id)?;
        }
    }
    let now = chrono::Local::now();
    // Two notes in the same millisecond must not share an id: the second
    // would replace the first, and its text with it.
    let base = format!("note-{}", now.format("%Y%m%d-%H%M%S-%3f"));
    let mut id = base.clone();
    let mut n = 1;
    while store.get(&id).is_some() || store.audio_dir(&id).exists() {
        n += 1;
        id = format!("{base}-{n}");
    }
    let record = MeetingRecord {
        id,
        started_at: now.to_rfc3339(),
        duration_s: 0.0,
        status: MeetingStatus::Done,
        tracks: Vec::new(),
        source_app: None,
        title: None,
        note_path: None,
        speakers: Vec::new(),
        warnings: Vec::new(),
        warning_fixes: Default::default(),
        summary_missing: None,
        audio_deleted: false,
        samples_until: None,
        online: None,
        title_by_hand: false,
        title_provisional: false,
        sample: false,
        mailed: None,
        note_only: true,
        summary_model: None,
        summary_updating: false,
        mail_at: None,
        mail_held: false,
        present: Vec::new(),
        summary_redo: None,
        keep_audio: false,
    };
    store.insert(record.clone())?;
    Ok(record)
}

/// Moves a note's lines into the meeting `to` (a recording started from
/// the note). The lines keep their text; they have no time in the meeting.
pub fn move_lines(store: &MeetingStore, from: &str, to: &MeetingRecord) -> Result<()> {
    let lines = read(store, from);
    if own_notes::content_lines(&lines).is_empty() {
        return Ok(());
    }
    let lines: Vec<NoteLine> = lines
        .into_iter()
        .map(|l| NoteLine {
            text: l.text,
            t: None,
        })
        .collect();
    write(store, to, &lines)
}

fn write(store: &MeetingStore, record: &MeetingRecord, lines: &[NoteLine]) -> Result<()> {
    let file = path(store, &record.id);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let md = own_notes::render(&record.id, Some(&record.started_at), lines);
    let tmp = file.with_extension("md.tmp");
    std::fs::write(&tmp, md).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, &file).with_context(|| format!("saving {}", file.display()))
}

/// Saves the editor's text. Each line keeps the time it was started at.
/// A note without a recording takes its first line as its title.
pub fn save(store: &MeetingStore, record: &MeetingRecord, text: &str) -> Result<()> {
    let file = path(store, &record.id);
    let old = read(store, &record.id);
    let texts: Vec<&str> = text.split('\n').collect();
    let lines = own_notes::merge_times(&old, &texts, seconds_in(record));
    if record.note_only && !record.title_by_hand {
        let title = title_from(&lines);
        if title != record.title {
            store.update(&record.id, |r| r.title = title)?;
        }
    }
    // Nothing typed and no file yet: nothing to keep.
    if own_notes::content_lines(&lines).is_empty() && !file.exists() {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let md = own_notes::render(&record.id, Some(&record.started_at), &lines);
    let tmp = file.with_extension("md.tmp");
    std::fs::write(&tmp, md).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, &file).with_context(|| format!("saving {}", file.display()))?;
    // Hooks hear of it once the typing rests (HOOKS.md).
    #[cfg(meetings)]
    crate::hooks::own_notes_saved(record, &file);
    Ok(())
}

/// The editor's text from the saved lines.
pub fn text(store: &MeetingStore, id: &str) -> String {
    read(store, id)
        .into_iter()
        .map(|l| l.text)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_takes_its_first_line_as_title_and_moves_into_a_meeting() {
        let dir = tempfile::tempdir().unwrap();
        let store = MeetingStore::open(dir.path()).unwrap();
        let note = new_note(&store).unwrap();
        assert!(note.note_only);
        // Nothing typed: "+ Notiz" again leaves one note, not two.
        let note = {
            let again = new_note(&store).unwrap();
            assert_eq!(store.list().len(), 1);
            again
        };
        save(
            &store,
            &note,
            "Ideen Herbstaktion\n- Gutschein für Stammkunden",
        )
        .unwrap();
        let saved = store.get(&note.id).unwrap();
        assert_eq!(saved.title.as_deref(), Some("Ideen Herbstaktion"));
        // A typed note stays when the next one is made.
        new_note(&store).unwrap();
        assert_eq!(store.list().len(), 2);

        let mut meeting = saved.clone();
        meeting.id = "meeting-20261129-100000-000".into();
        meeting.note_only = false;
        meeting.status = MeetingStatus::Recording;
        store.insert(meeting.clone()).unwrap();
        move_lines(&store, &note.id, &meeting).unwrap();
        assert_eq!(
            text(&store, &meeting.id),
            "Ideen Herbstaktion\n- Gutschein für Stammkunden"
        );
        assert!(read(&store, &meeting.id).iter().all(|l| l.t.is_none()));
    }

    #[test]
    fn notes_made_in_one_millisecond_get_their_own_ids() {
        let dir = tempfile::tempdir().unwrap();
        let store = MeetingStore::open(dir.path()).unwrap();
        let mut ids = Vec::new();
        for i in 0..20 {
            let note = new_note(&store).unwrap();
            save(&store, &note, &format!("Zeile {i}")).unwrap();
            ids.push(note.id);
        }
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 20);
        assert_eq!(store.list().len(), 20);
        for id in &ids {
            assert!(text(&store, id).starts_with("Zeile "));
        }
    }
}

# Search page in the app (card ask-meetings, 29–30 Nov 2026)

**Task** (release manager's brief, from Robin's request): search meetings,
own notes and dictations inside Sokki. Every result is a cited passage
(speaker, date, meeting, quote); a click opens the transcript at that turn
and plays from there while the audio exists. Filters for date and person.
No language model in version 1. Also a topic's thread across meetings and a
per-meeting "keep this recording". Four designs first; Robin picks.

## Decision

Robin picked **C, its own page "Suchen"** on 30 Nov 2026 ("I think I like
option C … I like all the filtering options there"). Built as designed,
with two changes after looking at the real page: the Stellen/Verlauf switch
moved next to the title (one filter row fits 680 px), and the "Fragen ·
später" button is left out until an answer exists.

Dropped, and why:

| Version | What | Why not |
|---|---|---|
| A | Field above the Meetings list, ⌘F | Only meetings in reach; dictations and own notes would need a second place |
| B | ⌘K palette over any page | Too small for passages with context and the thread; ⌘K kept as the shortcut to C |
| D | From the menu bar, in any app | A second window to keep in sync; revisit with the "Ask" answer |
| Gedächtnis A–D (memory designs) | "Fragen", "Seiten", "Von selbst", menu bar | Settled by the same pick: "Fragen" becomes this page; pages and briefs come later on top of the index |

## How it works

- **Matching:** two keyword searches over the same index, fused by rank
  (reciprocal rank fusion, k = 60): whole words with accents folded (FTS5
  `unicode61`) and parts of words (FTS5 `trigram`, so "Angebot" finds
  "Agenturangebot"). No embeddings yet: they come behind the eval in
  `memory-layer-2026-11.md` ("Eval gate before vectors"), as a third list in
  the same fusion. Known misses: other word endings and an English question
  about a German meeting (KNOWN_ISSUES IX2).
- **Passages:** only what was said or written by the person (transcript
  turns, own notes lines, dictations), never the summary, so every result
  is a quote with its cite (`m:<id>@mm:ss`, `n:<id>`, `d:<id>`). Each
  carries the turn before and after, and the matched words marked
  (`sokki_index::passages`).
- **Verlauf (thread):** the passages of one query from meetings only, up to
  two per meeting and twelve meetings, oldest first; decisions and tasks
  from the meetings' own lists whose text matches join as steps at their
  turn (or at their line, when no turn is found). The earliest mention is
  "Erste Erwähnung". Without a model it can't tell a proposal from an
  objection, so the design's "Vorschlag" and "Einwand" are not shown
  (KNOWN_ISSUES IX21).

## Measurements

| What | Where | Result |
|---|---|---|
| Search per query | `sokki-index` test `latency_on_a_large_archive`, 300 made-up meetings × 200 turns (60,000), release build | median 41.6 ms, max 68.8 ms; thread 67.5 ms |
| Keystroke → results on screen, page only | Playwright, fake index (`tests/search.spec.ts`) | 2–22 ms |
| Keystroke → search in the app, typed letter by letter | test app, 3 made-up meetings (`scripts/test-cli.sh`, `SOKKI_TEST_SEARCH`), 30 Nov | 0.2–0.4 ms per keystroke; thread 0.2 ms; all 26 checks pass |

Target: under 100 ms from keystroke to results (AGENTS.md "Every action
feels instant"). Each keystroke searches, no delay; only the newest answer
is shown. The page writes its time to `data-search-ms` and the console.

Found by the test app (fixed in 4f825afe): a decision with no time (its
turn not found) sorted as minute 0 and opened its meeting's thread before
the first mention; it now closes it.

## Calmer results (2 Dec 2026)

Robin, on the built page before release: "zu noisy, rein visuell. Ich will
mir die Stellen gar nicht anhören, nur den Text finden." Four versions, all
without "Ab … anhören", frames, the line under the title and the key hints:
A the sentence with its source below, filters behind a button; B grouped by
meeting with the minute on the left; C the sentence with the one before and
after, no frame; D a list with a reading pane. Robin picked B with A's
hidden filters. Dropped: A's flat list (the meeting repeats on every row),
C (the sentences before and after were the noise), D (two columns for what
one list does). That also drops the sentence before and after from
Trullemans 2018 below: Robin finds by text alone and opens the transcript
for the context. A click or ↩ opens the transcript at the passage; the
filter button lights up while a filter is set.

## Sources

- Vemuri 2004: narrowing by time helped people find half-remembered
  moments; transcripts with many errors plus search were enough
  ([PDF](https://www.media.mit.edu/speech/old/papers/2004/vemuri_UBI04_Audio-BasedPersonalMemoryAid.pdf)).
- Trullemans 2018: people prefer the transcript's context over audio
  ([PDF](https://beatsigner.com/publications/designing-prosthetic-memory-audio-or-transcript-that-is-the-question.pdf)),
  hence the sentence before and after on every result.
- Earlier notes: `memory-layer-2026-11.md`, `second-brain-2026-11.md`,
  `memory-index-recall-2026-11.md`.

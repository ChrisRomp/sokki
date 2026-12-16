# A new user's first ten minutes (card `first-impression`)

3 Dec 2026. **Task (Robin, 3 Dec, via the CEO thread):** "Lass uns jetzt
Onboarding und Verbesserung der Basis-Features und Versprechen angehen."
Launch freeze until 10 Dec: bugs and friction only. In the first ten minutes
a new user should get what sokki.org promises: setup, first dictation, first
meeting, first note. Targets by 10 Dec: "app opened" to "first dictation
pasted" under 3 minutes (with and without the model download), no promise
on the website the app doesn't keep, no dead ends in setup.

## How it was measured

- **The real app, fresh:** `scripts/test-first-run.sh` installs nothing; it
  starts the test app "Sokki Test First" (`org.sokki.test.first`) with an
  empty data folder, empty browser storage and its own Hugging Face cache,
  so every model really downloads. Its window is off-screen and pressed
  through Accessibility (no mouse, no keyboard). Test mode
  `SOKKI_TEST_FIRST_RUN` simulates macOS's permissions (asking allows at
  once, no system window) and plays a WAV as the first dictation once setup
  shows "Try it" and the speech model is on disk; then it plays the sample
  meeting silently. Reading time per screen: `THINK=<s>`.
- **Screens:** the fake app in a browser (`tests/setup.spec.ts`, a
  walk-through spec), English, a Mac with 16 GB, no Claude Code.
- **Downloads alone:** `curl` from Hugging Face, the same files as setup.
- **Promises:** every claim on sokki.org (repo `website/`, and live; they
  match) against the code and `docs/research/`.

## The setup today (0.2.111 + meetings, 3 Dec)

What for → Permissions (Microphone, Accessibility, System sound) →
Calendar → Models (speech + notes, "Download 5.8 GB") → Try it → All set →
main window. Six screens and about 9 presses for someone who allows
everything and takes Gemma.

## Downloads (curl, 3 Dec 2026, this Mac's line)

| File | Size | Alone | Beside Gemma |
|---|---|---|---|
| Parakeet Unified English 0.6B (setup's pick for English) | 731 MB | 13.2 MB/s, about 55 s | 3.8 MB/s, about 190 s |
| Gemma 4 E4B Q4_K_M + MTP draft | 5.1 GB | — | 8.8 MB/s |

Setup started both with one click. With curl (one stream each) the speech
model got a quarter of the line; in the app (4 streams) the loss is about
10 s, see below.

## The real app, fresh (scripts/test-first-run.sh)

Mac: Robin's (Apple silicon, under memory pressure from other jobs at the
time), home line, 3 Dec 2026 evening. All uses picked, Gemma for notes,
3 s of reading per screen (`THINK=3`). Setup itself (6 screens, 9 presses)
took 24–28 s every run. Speech model: Parakeet Ultra (740 MB, setup's pick
for this Mac's languages), downloaded with 4 streams.

| Run | Speech model on disk | First dictation pasted | First meeting (sample call) |
|---|---|---|---|
| Fresh, fix on (Gemma waits), run 1 | 88.5 s | **98.6 s** | note 48 s after the call, without summary |
| Fresh, fix on, run 2 | 92.8 s | **101.3 s** | note 70 s after the call, without summary |
| Fresh, both downloads at once (before, `PARALLEL=1`) | 99.4 s | **108.6 s** | note 32 s after the call, without summary |
| Models already there (`CACHED=1`) | at launch | **35.1 s** | note 10 s after the call, without summary (Gemma incomplete) |

- Target "under 3 minutes" is met with and without the download.
- Speech-model-first gains about 10 s in the app (99 → 89–93 s on disk).
  curl's 3.5× (single stream each) overstates it: the app's 4 streams take
  most of the line even beside Gemma. The search model (334 MB, 28–36 s)
  also downloads at the same moment.
- Gemma (5.1 GB) was on disk about 6.5 min after it started (~13 MB/s).
- The test mode starts the sample call from the backend; in the app its
  Play button stays disabled until Gemma is on disk and shows the download
  ("Ready once the summary model is in · 37% of 5.1 GB",
  `tests/summary-wait.spec.ts`). A real meeting started in that time is
  what goes without summary at first.
- **The first meeting has no summary** when it ends before Gemma is on disk:
  the note says "The summary follows once the language model is ready" and
  the summary is added later in the background. In run 2 it never came in
  30 min: the Mac's memory pressure was at level 2, and the retry waits for
  memory without a word in the log (now logged). On an idle 16 GB Mac
  expect the summary about a minute after Gemma is on disk (44 s median,
  `summary-mixups-2026-12.md`); not measured here.
- The test voice (`say`, Samantha) saying "Sokki" was transcribed "sake"
  every run, though "Sokki" is in the default vocabulary. Unclear whether
  the synthetic voice or the vocabulary is at fault; check with a person.
- After setup, Meetings offered "No meeting today? Hear a sample." at once.

## Friction found

| # | Where | What | Fixed |
|---|---|---|---|
| F1 | Models → Try it | The speech model (0.7 GB) and Gemma (5.1 GB) download at the same time; the first dictation waits about 10 s longer (108.6 against 98.6–101.3 s) | yes: Gemma starts once no speech model downloads (`commands/meeting.rs` `wait_for_speech_downloads`) |
| F2 | Try it | Says "Hold ⌥Space and talk" while the speech model still downloads; the shortcut then raises "no model". Nothing on the screen says it is downloading (Demo used to, until it left setup on 30 Nov) | yes: the footer shows the download |
| F3 | Try it | A stopped download leaves only "Skip": the footer said "Retry picks up where it stopped" with no button | yes: "Retry download" |
| F4 | After setup | A new user lands on "Your data", a page of zeros; the first meeting (the sample call) is on Meetings | yes: with Meetings picked, setup ends on Meetings |
| F5 | Permissions › Gmail | "Google may say Sokki isn't verified yet": Google verified Sokki on 1 Dec (`GOOGLE_VERIFIED`) | yes, all 26 languages |
| F6 | Permissions | "Three permissions, then you're set", then three more screens | no (wording; small) |
| F7 | What for | Workflows were picked at first: with Claude Code signed in, every meeting's tasks went to Anthropic, the card said only "Uses your Claude plan" | yes: unpicked, "Your tasks go to Anthropic (Claude plan)" (CEO, Robin's 3 Dec CLI opt-in) |
| F8 | First meeting | No summary until Gemma is on disk (~8 min after opening); on a busy Mac it waited 30 min without a word, and a CLI's summary also waited for the Mac's memory | the card says what it waits for (memory: needed and free; download), "Try now", "Write with Claude Code/Codex"; a notice after 10 min; only a model on this Mac waits for memory |
| F9 | Texts | "Everything stays on this Mac" (Search), "Everything stays on your Mac" (Welcome) while a signed-in CLI is picked for notes | yes |

## Promises on sokki.org

Kept (with a source in the code): free, no account, no paid tier; usage
reports opt-in; updates every 4 h, signed; messages every 6 h send
nothing; phone link and chat notice off by default; cloud and CLI models
only when picked; Gmail asks only `gmail.send`; Parakeet v3 25 languages,
Whisper about 100; Zoom, Teams, Slack, FaceTime detected; no bot in the
call; Apple silicon only; "about twice as fast" with a CLI (20 s against
44 s median, `summary-mixups-2026-12.md`).

Not kept, or kept only on the privacy page:

| Claim | Where | Reality | Fix |
|---|---|---|---|
| "MIT" (schema, facts, why-free, llms.txt, LICENSE, README) | site and repo | The Mac app links `sokki-typos` and `sokki-autocorrect`, both `GPL-3.0-only` (`crates/*/Cargo.toml`) | Robin decides: relicense the two crates or say GPL-3.0 |
| "Asks before it records." | home | Auto start is on by default once Sokki knows your voice (`auto_start_enabled: true`) | website branch: "…records a call." |
| "Transcripts and notes: on your Mac" | home | After a call the note, with the transcript attached, is mailed to the people in it, on by default (`mail_notes_auto`, `mail_transcript`) | website branch: says so |
| "48 MB, plus 1.2 GB of models" | facts | Gemma alone is 5.1 GB | website branch |
| `fileSize` 31MB | schema | 0.2.111's zip is 48.9 MB | website branch |
| Calendar "reads your Mac's calendar through macOS" | privacy | Google Calendar can be connected too (`calendar.events.readonly`) | website branch |
| "Every request that leaves" | privacy | The Coach profile page loads from jsDelivr, cdnjs, unpkg, Google Fonts | website branch |
| "Notes in 3 min" | home, facts | Only source: `MEETINGS.md` (21-min call, undated). The sample meeting measured here: see above | — |

Website fixes are on branch `claude-r/first-impression-website`, held until
Robin's OK (merging into `meetings` publishes them with the next release).

## Sources

- `scripts/test-first-run.sh`, `tests/setup.spec.ts` ("Try it waits for the
  speech model", "after setup with Meetings").
- `src-tauri/src/settings.rs` defaults; `crates/sokki-typos/Cargo.toml`,
  `crates/sokki-autocorrect/Cargo.toml`.
- https://sokki.org, /facts, /privacy, /why-free (3 Dec 2026).

## Round 2: "Das Onboarding muss makellos sein" (Robin, 3 Dec, evening)

Robin: the sample meeting shows the call and its transcript even before
Gemma is in, the summary follows with a note; "In der Demo muss jedes Wort
passen"; fix everything, "loop until provably achieved".

Criteria, all checked by `scripts/test-first-run.sh` in a fresh install:
setup under 30 s; first dictation under 3 min with the download; no dead
end; the sample's live transcript and its note word for word as the script
(`scripts/sample-transcript-check.py`, 264 live / 307 note words).

| Found | Cause | Fix | Proof |
|---|---|---|---|
| Every sample's live transcript began with "En todos los objetos de la hora de la hora." (4 of 4 runs) | the live transcript transcribed every 8–25 s piece, silence included; the sample's stand-in mic is silence | a piece below 1e-4 RMS is not transcribed (`sokki-engine/src/live.rs` `is_silent`), also for a muted mic in a real meeting | live: 13 errors → 0 |
| "Priya" dropped twice in every sample note (2 of 307 words) | a bad take in the shipped `call.flac` | rebuilt with `build.py` and today's Kokoro, same script | `sokki transcribe` from each of the 18 possible window starts: 0 errors; notes: 2 → 0 |
| The sample's Play waited for Gemma | by design until now | plays at once; the card says the summary follows (Robin) | `tests/summary-wait.spec.ts`, `meeting-setup.spec.ts` |
| A waiting summary said only "follows once the language model is ready", 30 min | memory pressure, and a CLI summary waited for the Mac's memory too | card names the reason (download, or "5.6 GB needed, 2.1 GB free"), "Try now", "Write with Claude Code"; notice after 10 min (seen firing) | `tests/summary-wait.spec.ts` |
| Gemma's draft file stopped at 68 of 98 MB; no summary ever | a dropped connection ended the download for good, without a log line | 5 retries (5 s – 2 min), resuming | — |
| Test harness: 3 of ~20 runs lost the window | macOS Accessibility drops the transparent off-screen test window; Sokki's main thread sampled idle in its event loop both times | the script says HARNESS (exit 3) instead of DEAD END and is run again | 2 × `sample` |

Proof batch after the fixes (3 Dec, 22:46–23:34, fresh install each time,
3 s reading per screen, Parakeet Ultra downloaded):

| Run | Setup | First dictation | Sample live | Sample note |
|---|---|---|---|---|
| 1 | 24.5 s | 87.3 s | 0 / 264 | 0 / 307 |
| 2 | 24.4 s | 87.5 s | 0 / 264 | 0 / 307 |
| 3 | 24.4 s | 86.6 s | 0 / 264 | 0 / 307 |
| 4 (with Gemma) | 23.7 s | 86.5 s | 0 / 264 | 0 / 307 |

"Sokki" in the first dictation, macOS voices (synthetic): 4 of 9 right
(Daniel, Karen, Flo, Eddy DE); "sake" (Samantha, Eddy US), "Saki" (Moira,
Fred), "Zocke" (Anna). Real voices on this Mac: "Sokki" 27 of 27 in 15
meeting notes, 5 of 5 in the kept dictations, no "sake"/"Saki". The swap
by sound leaves real words alone ("sake" is one), so no rule was added
(AGENTS.md: rules only for a real case).

Sample meetings and languages: setup asks no language; the spoken
languages come from macOS (changeable in All set and under Models).

## Round 3: Gemma until the first summary (4 Dec, morning)

Task: time from opening Sokki to the sample meeting's first summary with
Gemma, on a quiet Mac (memory pressure ≤ 1 at the start).

| Run (4 Dec) | Speech model on disk | Gemma's download | Gemma on disk | Summary |
|---|---|---|---|---|
| 10:45, before the link fix | 123 s | failed 6 times, 5 s in each ("timeout: receive response"), retries got it through | ~34 min | waited for memory (pressure 2) the rest of the 30 min |
| 11:23, link fixed | 183 s | first try, no failure (embedding model too: 25 s) | ~25 min (98 MB draft file took 15 min) | not reached: Accessibility lost the test window, setup never finished |
| 12:00, link fixed | 157 s | first try, no failure | ~20 min (17 min at about 5 MB/s) | waited for memory (pressure 2, 38 % free) the rest of the 30 min |

- **Bug found and fixed:** downloads of Gemma and the search model go
  through sokki.org's counting link with a 5 s limit meant for sokki.org;
  the same agent followed the redirect to Hugging Face and cut the 5 GB
  body off after 5 s. sokki.org now only answers with the redirect
  (`llm.rs download_file`, `max_redirects(0)`); since then 0 failures in
  3 downloads.
- **First summary:** on this busy Mac it never came within 30 min after
  Gemma was on disk, because `memguard::memory_to_spare` held it (pressure 2).
  The card says so ("5.6 GB needed, … free") and offers "Try now" (by hand,
  not held by memory) and "Write with Claude Code". On an idle 16 GB Mac
  expect it about a minute after Gemma is on disk (summary step median
  44 s, `summary-mixups-2026-12.md`); still not measured on an idle Mac.
- Today's line was slower than yesterday's (speech model 123–183 s against
  87–99 s), so the first dictation took 133–158 s: still under 3 minutes.

## Round 4: every word, every run (4 Dec, afternoon)

The note still lost "add" or made up words ("and we can pepper") in 4 of 15
runs. Debug lines (turn spans and word counts, no text) showed the cause:
Sokki's speaker detection gave 0.48–1.28 s of Priya's sentence at 34–36 s
to Maya, and that sliver, transcribed alone, came out empty or invented.

- Tried first: a pipeline rule giving a sliver up to 0.8 s between two
  turns of one speaker to that speaker. It fixed 2 of 4 cases, but the
  slivers ran up to 1.28 s, and the rule also takes a real 0.8 s "Ja."
  from its speaker (`pipeline::tests::short_turns_are_transcribed_together…`).
  Reverted.
- The cause is the two synthetic female voices (af_heart, bf_emma)
  sounding alike to the detection. Five voices for Priya, the same
  detection offline (`meeting-e2e` example `diarize_once`), 3 runs each,
  seconds given to the wrong person: bf_emma 2.64, bf_alice 22.24,
  bf_isabella 0, af_nicole 0, af_sky 0. Priya now speaks with bf_isabella
  (Kokoro's British pipeline).
- The new `call.flac`: 0 s to the wrong person in 3 detections, 0 word
  errors from each of the 18 window starts (`sokki transcribe`).
- In the app, 8 fresh-install runs in a row (Sokki Test First): live 0 /
  264 and note 0 / 307 word errors in all 8 (one harness rerun).

Real calls can show the same slivers when two voices sound alike: see
KNOWN_ISSUES FR6.


## Weekly check (Robin, 3 Dec: "1x pro Woche … das Onboarding frisch halten")

Task: a fresh install of `meetings` in Sokki Test First, every model
downloaded, 3 s reading per screen (`THINK=3 scripts/test-first-run.sh`);
pass: first dictation < 3 min, setup ("on Try it") < 30 s, no DEAD END,
sample live and note 0 word errors. Screens: `tests/setup.spec.ts` and
friends. Promises: `scripts/check-website-facts.ts` and the week's
`settings.rs` changes against `website/`.

| Date | Build | Notes by | Setup | First dictation | Sample live | Sample note | First summary |
|---|---|---|---|---|---|---|---|
| 9 Dec | meetings 47357d8 (0.2.140+) | Claude Code (preselected: signed in on this Mac) | 30.0 s | 86.9 s | 0 / 264 | 0 / 307 | 267 s (Claude Code, 11.7 s) |
| 9 Dec | same | Gemma, picked (`NOTES=gemma`) | 37.6 s (one more click) | 93.5 s | 0 / 264 | 0 / 307 | 620 s: Gemma on disk ~8 min after it started (it waits 56 s for the speech model), then 1 min waiting for memory (pressure 1), summary 14.4 s |
| 14 Dec | meetings 59bbab6 (0.2.156+) | Claude Code (preselected) | 30.4 s | **238.7 s (fails < 3 min)** | 0 / 264 | 0 / 307 | 416 s (Claude Code, 6.2 s) |
| 14 Dec | same | Gemma, picked (`NOTES=gemma`), memory pressure 2, so without `WAIT_SUMMARY` | 31.0 s | **203.5 s (fails)** | 0 / 264 | 0 / 307 | not waited for |

- First time the whole Gemma path reached its summary in one run (on
  4 Dec it never came within 30 min: memory pressure 2).
- Setup is at the 30 s limit (24.4 s on 3 Dec): two screens more,
  "Help make Sokki better?" (4 Dec) and "Ask your AI about your meetings".
- New since 8 Dec: the permissions screen lists four rows under "Three
  permissions, then you're set"; the fourth, Screen recording, is marked
  Optional and isn't counted. Asked Robin.
- Harness: `NOTES=later` pressed "Set up notes later", which setup lost on
  3 Dec, so it ended in a DEAD END; replaced by `NOTES=gemma`, which picks
  Gemma where a signed-in Claude Code or Codex is preselected. Without it,
  `WAIT_SUMMARY=1` on this Mac measures Claude Code, not Gemma.
- Website: 13 of 13 claims match the defaults; the week's changed default
  (chat notice off, 7 Dec) and the Intel build are on the site.
- Playwright (setup, summary-wait, meeting-setup, main-window): 73 passed.

14 Dec:

- First dictation over 3 min on both paths. Since 10 Dec setup recommends
  Cohere Transcribe 2 (2.3 GB) on Apple Silicon with 16 GB or more
  (`docs/research/machine-model-choice-2026-12.md`, Robin's call) instead
  of Parakeet (740 MB); its download took 172 s and 200 s here, before
  that the dictation waits on Try it. Asked Robin (KNOWN_ISSUES FR10).
- "Alles bereit" says "Sokki ist jetzt in der Menüleiste" and draws a
  menu bar menu, but on the Mac `show_tray_icon` is off by default: there
  is no menu bar icon to find (text since 4 Dec, FR11). Asked Robin.
- Still open: "Three permissions" over four rows (asked 9 Dec).
- Harness: 3 of 5 runs lost to FR5 (no window for Accessibility) or the
  lid closing mid-download (clamshell sleep 08:07); not Sokki.
- Website: 13 of 13 claims match; the week's changed defaults (Windows
  tray icon, Windows "Keep what I write" off, 500 ms clipboard on
  Windows, own meeting clips 30 days) contradict nothing on the site.
- Playwright (setup, summary-wait, meeting-setup, main-window): 79 passed.

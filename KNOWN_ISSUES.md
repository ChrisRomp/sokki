# Known issues

Every problem seen so far, with an example and an idea how to fix it.
Status: open unless marked.

## Speech recognition (Parakeet)

| # | Problem | Example (truth → transcript) | Fix idea |
|---|---|---|---|
| A1 | Domain words misheard, worst on phone-speaker audio | "Kosten pro Lead" → "Kosten pro Lied"; "Klickrate" → "Klipprate", "Glückgabe" | LLM correction pass with context and a glossary (D1) |
| A2 | Meaning changes, numbers wrong | "über unserem Ziel von fünfzehn Euro" → "über unseren 10 von 15 Euro" | LLM correction; flag low-confidence spans |
| A3 | Words merged or split | "bis Freitag darum" → "bis drei Tadladung"; "Einverstanden" → "Ein verstanden" | LLM correction |
| A4 | English loanwords in German | "Release" → "Liliase"; "live gegangen" → "lieber/liefer gegangen"; "Status Update" → "Status Optata"; "Planungsmeeting" → "Planungsmeting" | glossary of the user's terms + LLM correction |
| A5 | Dropped consonants on the remote voice | "die haben wir aber schon behoben" → "die abend wir aber schon beoben" | LLM correction |
| A6 | Parakeet has no vocabulary biasing on transcribe-cpp 0.4.2 (neither v3 nor Ultra supports `Feature::Vocabulary`) | – | **fixed with transcribe-cpp 0.6.0** (branch `claude-r/transcription-quality`): phrase boost, made-up names 18 → 28 % right, no other change (`docs/research/transcription-quality-2026-12.md` §4) |
| A8 | Café and restaurant noise (other people talking) break recognition, German worse than English | Parakeet Ultra, German: 3.3 % word errors clean → 10 % at 5 dB café → 38.5 % at 0 dB, 24 % at 5 dB restaurant; own dictations: 28 % of words change at 5 dB café | Cohere Transcribe 2: 4.3 / 9.9 / 7.1 %; on strong machines the default since 10.12.2026 (new installs; old installs are offered it). Denoisers before recognition make it worse (RNNoise, DeepFilterNet, macOS Sound Isolation). Not measured: Sokki's VAD in babble (`transcription-quality-2026-12.md`) |
| A7 | Test metric counts digit formatting as errors ("18" vs "achtzehn") | inflates WER by a few points | normalise numbers in the metric |

## Dictionary and "Keep what I write" (2026-11-24)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| V1 | The sound-and-spelling swap overwrites normal words with short dictionary words | a 4-letter word turned "mit" into "Meta" 28 times in 36 real dictations; a short first name replaced "Mac" | fixed: Vocabulary and learned words swap only from 6 letters (`swap_words`) |
| V2 | The swap let a correct word swallow its neighbour | "to Kubernetes" → "Kubernetes" | fixed in `apply_custom_words` |
| V3 | Far-off mishearings are out of the swap's reach | "Vercel" → "Fassel", "OVDA" → "Off-Dar", "Quandtmüller" (ü: the swap is ASCII only) | "heard as" pairs from the hear test and from the user's own fixes (`learn_words.rs`) |
| V4 | The hear test uses the Mac's voices, not the user's | a pair can be missing or not match the user's accent | the user's own fixes after a dictation confirm or add pairs |
| V5 | Chrome and Electron fields not tested yet with "Keep what I write" | Electron shows its fields after `AXManualAccessibility`; Chrome's switch (`AXEnhancedUserInterface`) upsets window managers and is never set | test in Slack, VS Code, Chrome on a real Mac session |
| V6 | Parakeet takes no word list (A6), but a CTC word spotter could add one | FluidAudio: Parakeet CTC 110M next to TDT finds 85 % of listed words, 99 % precision (Earnings22) | check whether transcribe-cpp can run it |
| V8 | "Typed" is judged by key count vs. text growth (at most one character per key press between reads) | macOS autocorrect replacing a typed word, or a word finished from a suggestion, counts as not typed; so does text typed in a burst faster than the reads (40–80 ms) only if it outruns the key count | conservative on purpose: such words are never learned. The phone keyboard can mark the source of each character exactly |
| V9 | A word corrected in a meeting comes out right later only for the forms seen so far | 30 Nov, made-up names, other speakers: 72 % right after one correction; a different first letter ("Plenwald" for "Brennwald", "Colipri" for "Kolibri") is out of reach | each further correction adds a heard form; later a word spotter (V6). `docs/research/fix-word-in-meeting-2026-11.md` |
| V10 | The swap overwrote real words: Soundex's boost let distant words match, and ordinary or inflected Vocabulary entries were targets | 413 wrong swaps in 50 real meetings, some already in shipped notes | fixed 2 Dec 2026: word-list guard, no ordinary targets, length ratio (7 wrong swaps left). Old notes keep their wrong words; the archive repair (Approach 3a) can fix them. `docs/research/vocabulary-auto-fix-2026-12.md` §9 |
| V7 | Measurements are small | 14 TTS sentences, 30 terms, 36 real dictations | re-measure on real dictations once the journal has pairs |

## Summary (built-in model: Gemma 4 E4B since 25.11.2026; S1–S8 seen with Qwen 3.5 9B)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| S1 | ASR errors flow into the summary and title | title "Statusupdate Optata und Liliase"; "Kosten pro Lied" | correct the transcript first (D1) |
| S2 | Wrong facts in action items | "Übersicht bis drei Tage senden" (truth: by Friday) | same, plus a fact check against the transcript |
| S3 | Wrong words | "bewirten" instead of "bewerben" | bigger model or a second pass |
| S4 | Missed facts | mixed call: "49 € per seat" missing | prompt tuning, evaluation set |
| S5 | Misattributed action items (seen once, fixed by a prompt rule) | agency confirmation credited to the wrong speaker | keep the live test |
| S6 | Ollama's MLX runner rejects structured output (HTTP 501) | JSON comes from the prompt only | retry logic exists; watch failure rate |
| S7 | Built-in model: the GGUF carries no sampling settings, so llama-server would use its own (temperature 0.8, top-k 40, min-p 0.05) | Ollama's model uses Qwen's: 1.0, top-k 20, top-p 0.95, presence penalty 1.5 | fixed 2026-11-20: llama-server starts with Qwen's values (`BuiltinModel::sampling`, Robin: "Nimm Qwens Werte"); requests still send none; since 25.11.2026 Gemma 4's card values (1.0, top-p 0.95, top-k 64) and min-p 0 |
| S8 | Speaker names in the summary vary from run to run: the same sample meeting (`resources/sample-meeting/`), where two of three people are named in the call, gave "Daniel" and "Priya" in one run and only "Speaker 1/2/3" in the next (2026-11-24) | the summary model at its own default temperature | renaming speakers in the app fixes one meeting; none yet in the prompt |
| S9 | Gemma 4 E4B pads the decisions list with points that were only discussed (25.11. test, 4 real meetings) | "was discussed", "is promising" listed as decisions | a prompt rule once a real note shows it in Sokki |
| S10 | Gemma 4 E4B once wrote a placeholder instead of a name | "[the person being referred to]" | a prompt rule, or drop such items |
| S11 | Gemma 4 E4B still gives details to the wrong side (twice in one meeting) | who handles leads; whose call funnel it is | correct the transcript first (D1) |
| S12 | Not yet tested with Gemma: a meeting long enough to be summarised in parts, a second meeting set, and summaries with the MTP draft model (tested in dictation only, where quality was the same) | – | the next long real meeting |
| S13 | The summary model loads during a meeting only with memory to spare: at least a quarter of the Mac's memory must stay free after its 5.6 GB, so an 8 GB Mac never, a 16 GB Mac only with 9.6 GB free; otherwise it loads for the summary as before (summary step 11.9–14.9 s instead of 8.4–9.5 s in the sample meeting) | 26.11.: loading this model raises macOS's memory warning whether during a recording (4 of 7 test meetings, free memory at least 34 %) or for the summary (2 of 2 measured); during a recording the warning can stay while the model waits, with half of memory free; so it is stopped only at critical pressure, below 15 % free, or at a warning below 25 % free | – |
| S14 | Reading the transcript, not loading the model, is most of a long summary's wait: 3.6 s for 1,000 words, 11.8 s for 3,000, 30.8 s for 6,000, 52 s for 9,000 (M1 Pro, 26.11.). Doing it during the meeting would need the prompt to start with the transcript as it was heard (speaker names and the speaker list come only after the stop) and GPU work during the call | – | summarise parts of a long meeting while it records, after a test meeting under that load shows no gaps in the call audio |
| S15 | Measured 2026-12-10: the "TL;DR" line at the top of every summary adds no mix-ups (Gemma with/without it 1.71/1.64 R16 errors per summary in the same blind packets, 14 each) and makes the notes read better (3.1 against 2.9 of 5) | **closed** | `docs/research/summary-quality-2026-12.md` |

## Dictation cleanup (Gemma 4 E4B, 2026-11-24)

Test set: 15 of Robin's dictations with his own ideal corrections (texts private, not in this repo); numbers in `reports/Dictation formatting with Qwen.md` (local).

| # | Problem | Example | Fix idea |
|---|---|---|---|
| C1 | Meaning errors remain: 13–14 per 15 dictations by two blind raters (changed, dropped or added content) | a dropped "not", a dropped priority clause, dropped closing requests | a check that every content word of the transcript survives; a bigger model once it fits |
| C2 | A list heading was written twice where two live pieces meet (1 of 15) | heading final, its list still open, the next step began with the heading again | fixed: a block equal to the previous block's first line is dropped (`cleanup::Live::step`) |
| C3 | When the final transcript does not start with what was cleaned live, everything was cleaned again at the stop | a 480-word dictation (26.11.): one early change, all of it again at the stop, the 20 s limit hit, raw pasted 23 s after the stop | fixed 26.11.: the cleanup goes back to the step before the first changed word and goes on from there, live and at the stop (`Live::roll_back`) |
| C4 | Live cleanup needs live text: with the overlay off, the decoded chunks are not handed on, so the whole dictation is cleaned at the stop | – | hand decoded chunks to the cleanup without the preview |
| C5 | Memory next to meetings: the cleanup model (4.5–5 GB) next to the summary model (then the 9B) would be ~11 GB for Sokki | – | fixed 25.11.: it stops 2 min after the last dictation, stops when a meeting starts or is processed or a local summary model opens, and does not start then (those dictations are pasted uncleaned) |
| C9 | On by default since 26.11.2026 (Robin), also turned on once for existing installs: the cleanup changes every dictated text and adds about 2 s before the paste, and its meaning errors (C1) are real. Without the model (8 GB Macs, or not downloaded yet) nothing changes: the transcript is pasted as before | – | watch for complaints about changed meaning; the switch is in Settings › Dictation |
| C6 | A failed or slow cleanup shows Post Process's notice ("Pasted Without Post-Processing") | – | its own notice text |
| C7 | Not measured on the phone; Android does not clean dictations yet | – | out of scope for the Mac build |
| C8 | Transcribing a History entry again gives the transcript uncleaned (the retry runs no cleanup) | – | run the cleanup in the retry job too |
| C10 | Short dictations get no live cleanup: a live piece needs 30 words of settled sentences (60 until 26.11.), so in 34 of Robin's dictations 16 showed cleaned text while he spoke (8 with 60 words); the others are cleaned once at the stop (median 1.7 s up to 30 words, 2.1 s up to 60) | – | smaller pieces clean more live but go back more often when the live text changes (31 times instead of 5 in the replay; 20-word pieces: 21 of 34 dictations, 37 times) |
| C11 | The live panel showed about three lines, so cleaned paragraphs scrolled out of view while the newest raw words showed | – | fixed 26.11.: with the cleanup on, the panel is six lines tall (400 × 184) and the raw words follow the cleaned text on the same line. Still, the raw words after it are a median 40 words (p90 77) because the sentence being spoken is never cleaned, so the end of the cleaned text is in view in about 58 % of panel updates (`docs/research/live-pieces-and-summary-preload-2026-11.md`) |
| C12 | The open last paragraph shown live is cleaned again at the stop and may change: it stayed the same in 1 of 8 dictations, while finished paragraphs shown live stayed the same in 19 of 20 (26.11., 60-word pieces, `docs/research/live-vs-final-2026-11.md`) | – | by design: the open paragraph is cleaned again with the next piece, now in place in the panel |
| C13 | Instant paste (26.11.): the draft's raw end is edited only where Sokki can read and select the focused field through Accessibility; elsewhere (no access, a terminal, a field Accessibility doesn't show) the dictation is pasted once, cleaned, after the wait as before. The edit is skipped when a key was pressed after the paste (sending it, typing on), the cursor moved or another app is in front: then the raw end stays in the field, and the cleaned text is only in the history. Undo: the first Cmd+Z brings the draft back. Between paste and edit the panel shrinks to its pill (Robin's pick of four, 26.11.). In Chrome the screen-reader mode (M1) is switched on at the first dictation with the cleanup | replay of 34 dictations (test mode): first paste a median 0.40 s after the stop (one paste before: 2.41 s), edit 2.28 s, none failed (`docs/research/instant-paste-2026-11.md`); real fields: lab night run in TextEdit and Chrome (textarea, rich editor), Slack, Claude and Notes only from real use (`Instant paste:` lines in the log) | measure skips in Slack, Claude and Notes from the log after a few days of use |
| C14 | The X during "Verarbeite …" dropped a finished two-minute dictation (2.12.2026; WAV kept, no history row) | – | fixed 2.12.: after the stop the X skips the processing and pastes the transcript; only the X while recording discards (`actions::skip_processing`) |
| C15 | Cleanup at the stop could wait up to 20 s when many words were left (2.12.: 304 words in 5 steps of 4–5 s) | – | fixed 2.12.: hard deadline 3 s after the transcript (`STOP_DEADLINE`); then what is cleaned plus the raw rest goes in, so the last part of a long dictation may stay raw |
| C16 | "Mit Claude aufräumen" (3.12.): the dictation's text goes to Anthropic; each dictation makes ~5–15 requests on the person's plan (terms: "ordinary, individual usage", `cli-llm-provider-2026-11.md`). Sonnet's last step took 2.4–3.8 s in the app (API time varies), so the 3 s deadline sometimes leaves the last paragraph raw. No notice yet when Claude fails and Gemma takes over (log only) | – | a last step of 90+ words now goes out in parallel parts (3.12.); below that one request is as fast. Open: a notice when Claude falls back; parts that finished before the 3 s deadline don't count yet (a 317-word rest: four of five parts done at 2.5 s, the fifth at 3.07 s, nothing cleaned went in) |
| C17 | Instant paste in fields Sokki can't read (T3 Code, 3.12.): the end is swapped with Shift+Left and paste, without reading the field. Skipped after any key or mouse click since the paste, another app in front, or a line break in the part to replace (then the raw end stays; the history has the cleaned text). Not checked in a real field yet: night test `scripts/night/test-blind-paste.sh` | – | run the night test; watch the log for "edited the end" / "left the draft" |
| C18 | The cleanup sometimes puts a numbered list on one line ("1. … 2. … 3. …") instead of one item per line (13.12. night run 7: 3 of 4 dictations of the same test WAV; run 5: all 4 had 7 lines) | `docs/research/terminal-dictation-2026-12.md`, runs 5–7 | Not followed up yet. Check whether the line breaks are lost in the model output or in the paste path, then measure on the dictation test set |
| D-SLOW | The second transcription in the app ran 5× real time instead of 35–50× (2.12., 20:17–20:31: decoder 13–45 ms per step instead of 1–2 ms) | 147 s of audio: 28 s | fixed 3.12.: the cause was the decoder's 8 CPU threads meeting at a barrier every step while the cores were busy; on the GPU the session now uses 1 thread, and a dictation keeps its chunks instead of a second run. 2 minutes: 0.4 s idle and with all cores busy (was 2–6 s and 16–33 s) (`docs/research/dictation-2s-2026-12.md`) |
| D-ACC | A dictation's text now comes from ~15 s chunks instead of one run over the whole recording: 0.2–1.0 points more words differ from two reference models (34 real dictations, 3.12.). The price of ≤ 2 s; files and "Transcribe again" still run whole | – | if a real case shows a word lost at a chunk cut, look at the cut (pause) and the chunk lengths (`ChunkSizes::DICTATION`) |

## Speakers

| # | Problem | Fix idea |
|---|---|---|
| P1 | "Who is the user": on an online call the mic voice (most speech on the mic track); on a single mic nobody is named. Two people in the room on one mic are not told apart from the user | enroll the user's own voice once; voice profile wins |
| P2 | Similar voices merge (synthetic `three_remote`: 3 → 2) | real-recording tests; `num_speakers` hint |
| P3 | Sortformer handles at most 4 speakers per track | fallback to sherpa clustering for larger meetings |
| P4 | Voice profiles tested only on synthetic voices; phone vs. clean voice similarity only 0.78 | test with real recordings |
| P5 | Fixed 2026-12-03: renaming a real name ("Anna" → "Bernd") changed the transcript and task owners but not the summary's prose (Robin, 3.12.) | the summary follows in the background (`summary_names`): word by word when unambiguous, else a model pass checked to change names only, else a new summary if not edited by hand; `docs/research/speaker-rename-summary-2026-12.md` |
| P6 | Names from the call app: Meet (captions) and Zoom (active-speaker tile) are read, but not yet confirmed in a real call with two people: Meet and Zoom refuse automated test guests, and Sokki Test has no Accessibility. Teams isn't read. Check the log after a real call: "Call speakers: N span(s) of M name(s)" | first real two-person Meet and Zoom call; then Teams (Live Captions panel) |
| P7 | Names said in the meeting ("Danke, Lena") aren't used yet | let the summary model propose, as a suggestion only |
| P8 | Slack huddle members aren't proposed yet: branch `slack-huddle` isn't merged | after the merge, write the huddle's members to `invitees.json` |
| P9 | A name given from a guess (the last invitee left) is applied without asking; if the guest list is wrong (someone uninvited spoke), the name is wrong until the user renames it | wait for a real case before adding a check |
| P11 | Fixed 2026-11-26: one voice split across speaker windows (one in-person meeting of two: 5 speakers, the colleague twice at cosine 0.93; 9 such pairs in 8 of 38 meetings) | speakers of one track at cosine ≥ 0.75 are joined after the windows (`stitch::merge_same_voice`); different people scored at most 0.59. Pairs at 0.67–0.72 stay apart, unverified |
| P12 | Not a problem (Robin, 2026-11-26): sound the Mac plays in a meeting in the room (a video ad, 8 s) shows as speakers on the system track | kept as it is: "In General, these should be speakers." |
| P13 | Fixed 2026-11-26: with any speech on the system track the mic speaker with the most speech was "the user", even when the voice profile recognised another one as the user (would give two speakers named after the user) | the voice recognised as the user is the user |
| P14 | Fixed 2026-11-30: the call's echo on the mic became an extra speaker (one 112-min Meet call: 270 lines, 87 % of its time during call speech, −20 dB) after the mic restarted at minute 26 and ran ~40 ms ahead of the call track, which AEC3 can't cancel (6 dB instead of 17 dB removed) | the system track is fed to the echo canceller 150 ms ahead (`aec::LEAD`); `docs/research/speaker-echo-2026-11.md` |
| P15 | A microphone restart (stall, device change, sleep) leaves a gap in `mic.flac` with no silence, so the mic runs ahead of the call track for the rest of the meeting (~120 ms on 30.11.). The echo lead covers up to 150 ms; several restarts can drift more, and the transcript's times on the mic shift too | fill the gap by the monotonic clock once it's clear whether the call track lost the same span (a suspended app loses both) |
| P16 | Fixed 2026-11-30: naming a speaker after someone who already spoke left two speakers with one name (two chips) | they are joined (`speakers::join_same_names`) |
| P17 | A short extra speaker on the call track that is no echo ("Speaker 3" on 30.11.: 6 lines, 26 words, 16 s) is just over the ghost limits (20 words, 8 s) | by hand: "Kein Sprecher" in the speaker card (built 30.11.); no new limit without a second case |
| P18 | "Kein Sprecher" doesn't rewrite the summary: what that speaker said may still be in it (rewriting would post the notes again) | rewrite without sending once the summary can be redone silently |
| P19 | The Sprecher page learns a voice on consent without the "sounds more like someone else" check that the chip card runs (`name_voice` enrolls directly) | run `sample_pollutes` there too |
| P20 | A voice sample learned from an echo passes the check: the echo is a mix of the call's voices, ≤ 0.55 to each, under the 0.6 limit | no rule yet; "Kein Sprecher" removes the sample |
| P21 | "Rückgängig" after a naming restores the whole `voice-profiles.json`, so a change to another person's profile made in between is lost too; one step deep, only on the chip card | undo only the sample the naming added |
| P22 | Decided 2026-12-03 (Robin: "Keine Korrektur verschicken"): a summary fixed after the notes were mailed is not sent again. Instead the automatic mail now waits 15 minutes after the note (`mail_at`), so a rename in that time is in the mail | `docs/research/notes-mail-delay-2026-12.md` |
| P23 | After a rename the summary keeps the old name where the model pass is refused and the summary was edited by hand: there it is replaced word by word, so in a merge it can read "Bernd und Bernd" | wait for a real case |
| P24 | A placeholder merged into someone who spoke ("Speaker 2" → an existing speaker) is replaced word by word only ("B und B" possible); the title and the file name keep an old name; Linux (`crates/sokki`) renames without the summary step | model pass for placeholder merges once a real case shows it |
| P10 | Grouping voices across meetings compares every speaker with every other: fine for hundreds of speakers, slow for many thousands | cache groups, or compare only against group centroids |

## Echo and dedup

| # | Problem | Fix idea |
|---|---|---|
| E1 | Acoustic echo filter tuned on one synthetic scenario; double-talk (both sides talking at once) untested | real laptop-call test without headphones |
| E2 | Text dedup tested only on synthetic text | real tests |

## Transcript during the call (2026-11-20)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| L1 | Speakers found during the call are joined from windows, not the model's own streaming state; a voice silent in an overlap is matched by its embedding (cosine ≥ 0.6, unproven threshold) | three real calls: 99.2–100 % same speaker as today; per track the stitcher makes more short-lived speakers than today (call1402 mic: 4 vs 2), which ghost absorption folds back | the model's own streaming (a stream API in transcribe.cpp, or FluidAudio's streaming Sortformer on the Mac) |
| L2 | Fixed 2026-11-23: echo was cancelled twice (during the call and again after the stop) | 12 s per 41 min after the stop | the run takes the call's echo-free mic when it was lined up and filtered alike (`live::take_mic`) |
| L3 | Short back-channel turns inside a piece are sometimes left out | 41-min call: 9 of 229 lines ("Yeah.", "Mm-hmm.", "Um") missing | none yet; turn by turn they cost a transcriber call each |
| L4 | A piece across a change of speaker is not used: its turns are transcribed again after the stop. Calls with quick exchanges gain little | 41-min call: 51 of 231 turns; 13-min call: 46 of 73, so the simulated call was ready 39.1 s after the stop instead of 40.8 s. Shorter pieces reuse more but recognise worse (call1402's passages: 8–25 s 7.2 %, 4–12 s 10.3 %, 2–8 s 9.6 %; turn by turn 7.4 %) | fixed 2026-11-23 for all but the last minutes: those turns are transcribed during the call once their speakers are final (`pipeline::pending_slices`, `live::TextCache`). Shorter speaker windows (2 min) to shrink the rest were measured and rejected: 7.7 % word errors on call1402, one speaker lost on a 13-min call |
| L5 | Fixed 2026-11-23: system audio starting late (the tap waits for sound) was left unaligned when more than 5 s late, the echo filter ran against a reference 12 s off, and the live transcript was thrown away | in-person meeting 2026-11-23: system 12.1 s after the mic, 43 min transcribed again after the stop | now padded however late (`track_pads`), echo removed from the system's first sample, live tracks checked one by one. Still open: a system track that starts but stays under the silence threshold drops the live mic transcript |

## App

| # | Problem | Fix idea |
|---|---|---|
| X28 | Models page, German: the column heads "Genauigkeit", "Geschwindigkeit" and "Größe" run into each other at the window's default width (seen in the canvas shot S-Modelle, 10.12.2026) | give the heads their columns' widths, or shorter words |
| X1 | The real recording flow in the app (mic + system tap → processing with the dictation engine → note) has not run yet | first real meeting |
| X2 | Diarization models download during the first meeting's processing, no progress shown; offline → no speakers (warning) | download on first start with progress |
| X3 | Quitting the app while a meeting is processing may crash at exit (ggml-metal assert) | probably gone with X25's fix (4.12.): ggml's destructors no longer run at quit; not reproduced on its own |
| X4 | Same icon as the upstream app; both use ⌥Space for dictation | own icon; quit the upstream app |
| X5 | Meeting detection: several bundle IDs unverified; voice messages / browser voice search can trigger a prompt; uses a private API | real tests, cooldown |
| X6 | Apple Intelligence is a stub (Command Line Tools only) | install Xcode if wanted |
| X7 | Processing starts only after the meeting ends (21-min call: ready ~3 min after stopping) | live transcription measured and rejected, see F3 |
| X8 | **Fixed 2026-11-19:** keyboard and mouse froze Mac-wide (13:3x, forced restart; 15:02, 5 min). Onboarding ran `tccutil reset` before asking for a permission. A second copy (started from a shell, or a test copy with a fresh data folder) reads "not granted" and resets while the running Sokki holds an active keyboard event tap; revoking that grant hangs all input (Apple FB24619068, developer.apple.com/forums/thread/844416) | reset removed (onboarding only asks; a stale grant after a signature change is fixed by the user in System Settings). Still open: a listen-only tap when no shortcut needs blocking |
| X9 | **Partly fixed 2026-11-19:** an in-person meeting recorded in front of the laptop was cut off when the Mac went to idle sleep. Every recording now keeps the device awake: macOS a `PreventUserIdleSystemSleep` assertion (`src-tauri/src/meeting/keep_awake.rs`; the display may still turn off), Linux/Omarchy a logind sleep inhibitor (`crates/sokki/src/keep_awake.rs`; screen may still lock and turn off), Android keeps the screen on while recording (`MainActivity.kt`, `SokkiScreen`; with the screen off a background app records only silence). Still open: closing the lid sleeps a laptop and ends the capture (Mac: with no external display; only the admin-level `pmset disablesleep` prevents it; Linux: logind's `LidSwitchIgnoreInhibited=yes`); on Android, pressing the power button cuts the recording; Windows holds nothing | warn when the lid closes during a recording; Android: record in a foreground service; Windows: `PowerSetRequest` |
| X10 | **Fixed 2026-11-23:** Android: a recording made during a phone call or internet call is silent, but the app showed a normal recording with a running clock (emulator, Android 15: `dumpsys audio` shows Sokki's capture `silenced` from call accept to hang-up). Android gives no app but the call app the microphone during a call | while Android silences the recording, a line under the clock says so (`SokkiRecorder.silenced()` in `MainActivity.kt`, `isClientSilenced`). The part itself stays silent: Android offers no way around it. So calls can't be recorded on the phone (Robin, 2026-11-24); on the Mac Sokki asks to record an iPhone call taken there (Robin, 2026-11-25; MEETINGS.md "Other people's voices") |
| X11 | Android: the first recording sent after Sokki starts takes 15–45 s to reach the Mac, once it hung until "Check again" (emulator, 2026-11-23, with the tile and with the button); a ping right after answers in 150 ms | connect to the Mac when a recording starts, so the link is up when it stops |
| X12 | **Fixed 2026-11-24:** Android: Sokki couldn't be installed next to HeliBoard, nor a debug `org.sokki.app` next to the old `dev.verbatim.mobile` (emulator, 2026-11-24: `INSTALL_FAILED_CONFLICTING_PROVIDER`). The keyboard's two file providers had HeliBoard's fixed names (`helium314.keyboard.clipprovider` and `helium314.keyboard.provider`, debug `helium314.keyboard.debug.*`), which HeliBoard itself uses | both names follow the app ID: `org.sokki.app.clipprovider` and `org.sokki.app.gesturedata` (`mobile/keyboard/src/main/AndroidManifest.xml`, read back from `context.packageName` in `ClipboardHistoryEntry.kt` and `gesturedata/Share.kt`) |
| X13 | Call audio went silent mid-call: in the 2026-11-24 09:30 call the system track turned to exact zeros at 10:02:20, during a coreaudiod IO overload (other jobs were running sessions' model tests), and stayed silent for the last 13 min although the other side was talking. The tap kept delivering callbacks, just zeros. The afternoon meetings 14:19–15:20 (all system tracks silent) were mostly a session's own test calls with no far side, so they prove nothing either way. Sokki ran without restart from 2026-11-23 16:12 until the 0.2.12 install on 2026-11-24 15:42 | detect stuck zeros while an output runs and rebuild the tap, warn if that fails (board card "Anrufton darf nicht still wegbleiben", `src-tauri/swift/system_audio_tap.swift`); check the next real call after the restart |
| X14 | Not a bug, for the record: 7 desktop meetings ended with an empty note and the title "Meeting <date> <time>" (17.11. 15:32/15:42, 19.11. 21:02/21:08, 24.11. 14:42/14:43/14:51). None had speech: 0 words from Parakeet on each track, also 25 dB louder; mic never above -40 dB for a second, system track zeros. The note said "Keine Sprache erkannt" | **fixed** (2026-11-25): a meeting without a word on any track gets no note; its audio goes to the Trash and the record bar says "No speech, nothing saved." (`sokki_engine::NoSpeech`). At start, older meetings whose note is only "Keine Sprache erkannt" go to the Trash with their audio (`meeting/store.rs` `trash_no_speech`). **Widened 2026-11-29:** fewer than 5 words in the whole meeting counts as no speech too (`sokki_engine::MIN_WORDS`): a ⌥M start while typing (27.11. 06:31, before the 0.2.31 fix) heard 2 words in 41 s and kept a note titled "Treffen ohne Inhalt". A meeting with no track at all ("Nothing was recorded", the microphone never delivered) goes to the Trash at the stop. At start, older meetings of both kinds go to the Trash too. Kept: a meeting named by hand, and one whose transcription failed (`PARTS_NOT_TRANSCRIBED`: the audio had speech) |
| X15 | A timing test fails under load: `live::tests::turns_transcribed_during_the_call_give_the_same_note_with_fewer_calls_after` (sokki-engine) failed once on 2026-11-27 while release tests ran (66 s run), and passed twice alone (8.6 s). It needs its worker to keep up in real time | give it more slack, or run it only without other heavy jobs |
| X16 | **Fixed 2026-11-27:** meetings started while typing. The meeting shortcut Option+M fired on typing "mö"/"mü" on the US layout (Option+U is the umlaut dead key, Option goes down before M). 4 starts on 26–27 Nov. The swallowed M is still missing from the typed word (Option was down, so it would have been "µ" anyway) | the meeting shortcut fires on release, only with no other key in the chord (`register_on_clean_release`, `docs/research/meeting-shortcut-typing-2026-11.md`) |
| X17 | **Fixed 2026-11-27:** the "record this call?" window came only for the first call after Sokki started; every later call (Slack huddle, Google Meet, Zoom) got nothing. Log: `Meeting prompt could not be shown: a webview with label meeting_prompt already exists`, from 2026-11-24 on, 12 calls missed. The app's close handler (`lib.rs`, meant for the main window) turned the prompt's close into a hide, so the hidden window kept its label | the prompt window is destroyed, not closed, and a leftover one is gone before the next is built (`meeting/prompt.rs`). Test: `scripts/test-meeting-prompt.sh` (4 prompts in a row, hidden window): 1/4 before, 4/4 after. Still open: the close handler still hides every other window too (`meeting_indicator` relies on it) |
| X18 | **Fixed 2026-11-27:** a recording started by hand during a detected call ran on after the call. Only one started from the prompt was offered a stop. Real cases on 2026-11-27, both started by hand because of X17: a Slack huddle ended 10:24:59 and was stopped by hand 49 s later, a Google Meet ended 11:38:32 and was stopped by hand 83 s later | a recording started while call detection sees a call belongs to that call (`meeting/detect.rs`, `recording_started`). When the call ends, the existing "call ended" window (Keep recording / Stop) comes, and without an answer the recording stops 20 s later; the watcher already waited 20 s (`end_after`) for the app to take the mic back. Test: `scripts/test-call-end.sh`. Still open: a recording started before the call keeps running (it may be an in-person meeting); the 20 s + 20 s are not yet tuned on real reconnects |
| X19 | **Fixed 2026-11-27:** "record this call?" asked while the user only typed. Call detection counted a browser as a call as soon as its audio helper held the mic: 11 Chrome mic sessions on 27 Nov (20–60 s each, 6 from newly started Chrome processes, likely test browsers), each while the user typed in Slack, WhatsApp or T3 Code. A tab listening for dictation or a test page holding the mic is no call | a browser counts as a call only once it also plays audio (the other side), or its tab is a known call service (`Detector::observe_playing`, `crates/meeting-detect`). Left open: a browser that holds the mic while another of its tabs plays music still counts; Chrome's audio helper is shared by all tabs |
| X20 | **Fixed 2026-11-30:** a recording that belongs to a call stopped only ~41 s after the call ended (20 s `end_after` without any sign, then the "call ended" window for 20 s), so it looked as if nothing happened. Real cases on 2026-11-30 (0.2.60): a Google Meet ended (call track exact zeros, Chrome let go of the mic within ~1 s) and was stopped by hand 14 s later; a Slack huddle 4 s later. Both times `Ended` came 7 s and 17 s after the hand stop. Sokki's own capture did not keep the call app's mic busy (detection is per process; both apps let go while Sokki still recorded) | the watcher polls every 0.5 s during a call and reports `Released` on the first poll without the mic and `Resumed` if it comes back within 20 s. On `Released` the "call ended" card (a row like the reminder) comes at once ("Sokki stops in 4 s", counting down with a draining bar) and the recording stops after 4 s unless "Keep recording" is clicked; `Resumed` withdraws the window (a reconnect), and a call that takes the mic back after Sokki stopped is asked about again. Every end that doesn't stop logs why (`no stop: …`). Tests: `scripts/test-call-end.sh` (hand, prompt, keep, resume), `tests/call-ended.spec.ts`. Still open: not tuned on real reconnects (none in the logs so far) |
| X21 | **Fixed 2026-11-30:** boxes that go away by themselves went away under the mouse. Robin: the dictionary pill ("Typo?", "Add to vocabulary") still disappeared while hovered. Causes: a new pill after a click ("saved", "kept" with Undo) started with the hover forgotten, and the pointer tracker only reports changes, so the mouse already on it never counted; its bar never stood still while another app was in front (the page gets no mouse moves); notices on the dictation pill, the meeting pill's "No speech" note, the reminder rows and the main window's toasts, "No speech" footer and "Fixed" bar didn't pause at all | one clock for all (`hover_timer.rs`, `src/lib/hoverTimer.ts`): the time stands still under the mouse and goes on from there, at least 1 s (`docs/design/disappearing.md`). Tests: `tests/hover-freezes.spec.ts`, `scripts/night/test-hover-freezes.sh` (real mouse, night). Still open: the main window's toasts pause only while the window is key (WKWebView tracks the mouse only in the key window); a toast under the mouse in a window that isn't in front still times out |
| X22 | The quote of a cited summary point used German marks („…“) in every language (seen 30.11. in the English demo video) | fixed 30.11.: `meetings.details.citeQuoted` per language; `tests/demo-video.spec.ts` checks English, `summary-cites.spec.ts` German |
| X23 | Settings → "Keep recordings for" said "Older audio is deleted. Text stays.", but it sets two cleanups that differ: meetings lose only `mic.wav`/`system.wav` (`process::apply_retention`; notes, summary, transcript and screen video stay), while dictations older than the period are deleted whole, text too (`history.rs` `cleanup_by_time`, every unsaved dictation; the Mac app has no Save button for one). The text says so since 1.12. ("Older meetings lose their audio; the text stays. Older dictations are deleted.") | if dictation text should stay: delete only the WAV and keep the row, like meetings |
| X24 | **Fixed 2026-12-03:** a Rust panic in `src/settings.rs` on almost every quit and update restart (crash reports nearly daily since 29.11.). Quitting empties Tauri's resource table; a background thread (config watcher) reading settings a moment later hit `expect("Failed to initialize store")`. The reported place never matched the tagged source because the report carried the version of the next start | `get_settings` returns the last good settings when the store is gone; crash events now carry the crashed build's `version`, `build` (commit) and `test_build`. tauri-plugin-store 2.4.5 also fixes a deadlock when a store with a pending save is dropped (the unit test hung on 2.4.2) |
| X25 | The same quits (e.g. 3.12. 16:13:58, 0.2.111, update restart via the Quit AppleEvent) also end in a native SIGABRT: `exit()` runs C++ static destructors on the main thread while the `auto-meeting` thread still runs C++ code, which then calls `std::terminate`. Reported as `kind: native, EXC_CRASH`. Like X3 | **fixed** 4.12.: after saving, the app leaves with `_exit` (`src-tauri/src/quit.rs`), so no C++ destructors run. Reproduced outside the app (`scripts/test-exit-race.sh`, speaker model in a loop while the process exits): `exit()` 5 of 50 SIGABRT with one thread, 27 of 50 crashes with four; `_exit()` 0 of 100. In the test app 30 quits with the listener on: 0 crash reports, a running recording kept (`scripts/test-quit.sh`). `docs/research/quit-crash-2026-12.md` |
| X26 | Intel Macs (since 4.12.): speed never measured on a real Intel Mac. The Intel build was tested only under Rosetta on the M1 Pro, which proves it works, not how fast: a dictation of 35 words transcribed in 13.7 s there, speaker detection took 46 s and 268 s for 30 s of audio (Sortformer on the CPU; Rosetta translates AVX2 slowly). Estimates from sources: Parakeet ~8–10× real time on an 8-core i9 (`docs/research/intel-mac-2026-12.md`) | measure on a GitHub `macos-15-intel` runner (made-up recording, `SOKKI_TEST_MIC`) and from the first Intel user's log; if speaker detection is too slow there, switch it off by default on Intel |
| X27 | Intel Macs: no built-in language model (no llama-server for x86_64; Gemma too slow on the CPU, Metal on AMD GPUs broken in llama.cpp). Summaries run only through Claude Code, Codex, or GitHub Copilot, dictation cleanup only through Claude Code or GitHub Copilot. Without one, meetings get no summary (setup says so) and dictations are pasted uncleaned; a failed or rate-limited CLI means the summary waits, nothing takes over. Search by meaning (EmbeddingGemma) is off too, plain word search stays | by design (Robin, 4.12.2026: "Gemma … macht für die keinen Sinn"); revisit only if an Intel user asks for offline summaries |
| X28 | **Fixed 2026-12-10:** on a busy Mac a dictation pasted the old clipboard instead of the text, worst after long dictations (a user's report). Sokki put the text on the clipboard, pressed ⌘V and put the old clipboard back after a fixed 60 ms; a busy app handled the ⌘V later and read the old one (Handy #502). | macOS always waits until the app reads the text (`paste_tx`, was a debug switch); if none reads it within 8 s the text stays on the clipboard and a "Text Is on the Clipboard" notice says ⌘V; the dictation is in History either way (`docs/research/dictation-under-load-2026-12.md`). Windows still has it behind the debug switch, Linux has a longer delay only |
| X29 | Fixed 2026-12-11: the privacy page (website/privacy, "Slack") said Slack's token stays in the Mac's Keychain; the app keeps it in `slack_auth.json` (mode 0600) in its data folder (`src-tauri/src/meeting/slack.rs`) | the page now says so (Robin's OK, 11.12.); moving the token to the Keychain stays possible |

- Builds log "stripping debug info with `rust-objcopy` failed: signal: 6"
  (35 build-slot logs since 29.11., release builds of 1.–3.12. among them):
  the toolchain's `rust-objcopy` aborts on a missing library, so those
  binaries kept their debug info, and each abort leaves a macOS crash report.
  Not fixed.

## Found in the first real call (2026-11-17)

| # | Problem | Status |
|---|---|---|
| R1 | System track 3x too short and unintelligible: with a Bluetooth headset in call mode the tap delivers 16 kHz but reports 48 kHz | **fixed**: the writer measures the real rate and resamples to 16 kHz (`meeting/rate.rs`) |
| R2 | Reinstalling/quitting the app during a recording lost it (`.partial` files, record "Interrupted") | **fixed**: recordings are finalized at quit and processed at the next launch. The 14:02 recording still needs manual recovery from its `.partial` files |
| R3 | `--toggle-meeting` stopped a recording that meeting detection had started (the CLI can't tell start from stop) | open: add `--start-meeting`/`--stop-meeting`; never toggle blindly in tests |
| R4 | Test audio played through the speakers during the user's call | process: never play audio without asking first |
| R6 | Dictation failed ("Failed to create SileroVad … init_backends_with: status 8") after a meeting was processed: Sortformer registered GPU backends in the app process | **fixed**: CPU-only registration before loading the diarizer (2.5 s per audio minute) |
| R7 | Ghost speakers: 2–7 words as "Speaker 4/5/6" in a 3-person call | **fixed**: tiny clusters are merged into the nearest speaker |
| R8 | ASR garbage on muffled call audio ("anoň Yeah", "Stavbe se Besser"); jargon misheard ("Kelasur" → "Colazur", "Claude Code" → "Cloud Code") | partly: LLM correction with glossary; garbage in other languages still open |
| R9 | Every install asked for all permissions again (ad-hoc signature changes per build) | **fixed**: builds are signed with the self-signed certificate "Sokki Dev" (`scripts/build-and-install.sh`); verified that permissions survive a reinstall |
| R10 | LLM correction on a real call made wrong, meaning-changing edits: "Nuxa" → "Nardum" (glossary name), "Whatever Tool" → "Claude Code", "schweiß" → "schreiben", syllables dropped; fixed only 1 of 6 "Cloud Code" | **fixed** by stricter rules (names used ≥3× are protected, glossary terms must sound alike, no shortening, confirmed glossary fixes applied everywhere); synthetic eval with glossary now 2 right / 0 wrong / 0 harmful. Watch on the next real calls |
| R11 | Garbage in other languages from muffled call audio ("anoň", "Stavbe se") and from short turns of an in-person meeting ("Hankel is new firma", "うん。" for "Ja.") | **mostly fixed** 2026-12-10: the cause was short turns transcribed on their own (310 turns of 3.6 s in an 18.7-min two-person meeting). Turns now take their words from the live pieces whoever speaks in them, and the rest goes in 25 s windows across turns (`PipelineConfig::pieces_any_speaker`, `window_s`). English-only words in that German meeting 8.9 % → 5.0 %, non-Latin words 4–11 → 0; made-up `de_room` WER 28.6 → 14.3 % (Parakeet Ultra), 7.5 → 2.3 % (Cohere 2); `de_en_mixed` no longer breaks (3.8 → 2.5 %; it did with Parakeet v3, 31.2 %). Checked on 9 of the maintainer's meetings (11.12.): non-Latin words 4–44 → 0 per room meeting, English-only words down in every German one, blind judges prefer the new transcript (Cohere 2 in the room: 41 vs 17 spots, meaning lost 7 vs 21). Left: on call 1402 (German/English) the pieces, cut at pauses, are 0.5–0.8 points worse than turn-aligned windows (8.9 vs 8.1 % Parakeet, 7.3 vs 6.6 % Cohere clean); windows over the whole file after the stop would cost +11 s (Parakeet) / +27 s (Cohere) per 19 min. Next: transcribe the turn-aligned windows during the call instead of pause-cut pieces. A window holding German and English can still pull an English phrase into German ("I guess" → "vergessen", once). `docs/research/transcription-quality-2026-12.md` |
| R18 | A listener's hummed "yes" comes out as "M-A-N." or "M R N" (Parakeet Ultra and Cohere 2, made-up `de_room`); "Mm-hmm"/"Mhm" are removed as fillers since 2026-12-10, this spelling is not (it could be a real abbreviation) | open; needs a real case to choose a rule |
| R19 | Cohere 2 writes nothing for very faint speech (passages peaking at −37 dB) where Parakeet Ultra writes a garbled sentence, and once writes 48 words of half-sense from a quiet mic track (−43 dB mean) where Ultra writes 10 (`real-v2`, 13.12.: 3 of 404 clips; 35 vs 28 empty clips). Which is right there is unknown without listening | open; watch it in `real-check.sh` before Cohere 2 becomes the default on more Macs. `docs/research/transcription-quality-2026-12.md` |
| R20 | Cohere 2 can loop on a piece: it repeated one word up to its 512-token cap on a 25 s live piece of one 42-minute meeting (27 Nov; 1 of 40 meetings in `real-v2`) and returned an error | handled: the live transcript leaves the piece out and its turns are transcribed after the stop (no text lost, no loop in the note, 0.4 s after the stop when replayed); the decode time during the call is wasted. Nothing to do unless it shows up more often. `docs/research/transcription-quality-2026-12.md` |
| R13 | **Memory runaway, 51 GB**: propagating a confirmed glossary fix searched from the line start again after each replacement; when the fix contains the misheard words ("Account" → "OVDA-Account") it looped forever, growing the line and the corrections list | **fixed** (search continues after the replacement, regression test). Safety net: memory guard (`meeting/memguard.rs`) stops the app above 6 GB while a meeting processes and marks the meeting failed without retrying it |
| R14 | A meeting waiting for another one to finish showed "diarizing" for half an hour | **fixed**: shows "waiting" |
| R15 | Ghost "Speaker 4" with seven back-channel lines ("Yeah", "Yep"), over the 8 s ghost limit | **fixed**: clusters with ≤ 20 words and < 4 % share are merged too |
| R16 | Summaries mix up topics and owners on longer calls (Gemma 4 E4B, the built-in model): an idea, example or side remark written up as a decision or task (the most common kind), a task for the wrong person, a detail moved to another customer, a finished task listed as open. Measured 2026-12-02 on 7 real 21–45-min calls, blind LLM judges: Gemma 2.9 R16 errors per summary, score 2.2 of 5 | **partly fixed** 2026-12-02: one line per speaker turn in the built-in model's prompt halves them (1.4 per summary, score 2.8, same time; not for Claude, whose notes got worse with it). Still far behind the person's own Claude Code (`claude_cli`, Sonnet: 0 errors in 22 summaries, 4.9 of 5, ~20 s). Measured and rejected: thinking mode (> 5 min), 6–8-minute parts (more invented links), a second pass that checks each item (Gemma keeps its errors; +14–38 s), facts first (+16 s, more left out), the agreed words copied first (fewer errors, but worse notes, also for Claude). Gemma also leaves out ~2.4 important decisions or tasks per summary. Next levers: a larger on-device model, or the user checking the tasks. 10 Dec re-measure (`summary-quality-2026-12.md`): Gemma today 2.0 per summary, 2.7 of 5; commitment rules −6 %, 3 drafts + vote −22 % at ~90 s, readability prompt, QAT and Q5 no better. `docs/research/summary-mixups-2026-12.md` |
| R17 | The correction pass cost a whole model round before the summary; in a 41-min meeting on a loaded Mac (2026-11-20) it made 2 corrections, then the summary timed out | **removed** 2026-11-20: no correction pass; the glossary goes into the summary prompt, so names in the summary are spelled right. The transcript stays as recognised |
| R12 | Without a glossary the correction rarely helps (correction removed, see R17) | the glossary is the lever; keep it filled (`meetings.glossary`) |
| R5 | A meeting with only silence on the mic (user listening) — check that diarization/echo do not invent a "user" | to verify with the current recording |

## Measurements (2026-11-17, two real calls, 34 hand-labelled misheard words)

| # | What | Result |
|---|---|---|
| F1 | LLM correction: free "fix any error" vs dictionary-only with checks | free: 16 fixed, 6 correct words broken, 63 stray changes; dictionary-only: 17–18 fixed, 0 broken |
| F2 | Correction models (dictionary-only) | qwen3.5:9b 18 (134 s for both calls); gemma4:12b 16; gemma4:e4b 14 (91 s, 10 GB); qwen3:14b 12; gemma3:12b slow (69 min); qwen3.5:4b 8 + 2 wrong; ministral-3:3b 8; qwen3:4b-instruct 5; qwen3:4b (thinking-only) unusable |
| F3 | Live transcription (chunks cut at pauses, before speaker detection) | mixed DE/EN fixture WER 3.8 % → 10 % (10 s chunks), 16 % (15 s); would save only ~30 s; not built |
| F4 | Other speech models (pipeline unchanged) | Fixtures: Whisper Large v3 Turbo phone-on-speaker WER 12.9 % vs Parakeet 17.6–18.8 %, others equal. Real 22-min call (2026-11-18, six passages, 768 words, hand reference, `testdata/real/wer_passages.py`): Primeline 6.4 %, **Ultra 6.9 % (67 s)**, Whisper Turbo + dictionary prompt 8.5 % (269 s), Whisper Turbo auto 9.1 % (266 s), German forced 9.6 % (253 s, translates English phrases into German), Parakeet v3 10.5 %, Whisper Large v3 12.2 % (335 s). Whisper hears some words better (Fuß fassen, Show-Up, WingTsun) but adds hallucinations („Bis zum nächsten Mal“, „Vielen Dank“, „Codric City“). Keep Ultra. |
| F6 | Summary at the model's default temperature (2026-11-18, 14:02 call, qwen3.5:9b, Ultra and Primeline transcripts, two runs each) | Worse than at 0.2: fewer topics, more invented links (a 3 pm call moved to the wrong customer, a person attached to the wrong company, a prototype attached to the wrong topic, invented names). Qwen's own recommendation for non-thinking mode is 0.7, Ollama's model default 1.0. Kept at the default as decided; revisit if summaries disappoint. |
| F5 | Correction speed | sound pre-filter (45 % of lines sent, 22/23 dictionary errors kept): ~3× faster; batches of 16 + compact answers: faster but 13–14 instead of 18; temperature 0 ~14, 0.2 18, 0.7 9, model default (qwen3.5: 1.0) 15 and 13 (plus „Nixon“ → „Nuxa“ on the Ultra transcript, correct per Robin, not in the labels) and one unparsable answer (raw control character; now tolerated); one runaway answer at 0 (3072 tokens, 133 s) → output cap 400. Since 2026-11-18 no temperature is sent (Robin: always the model's default) |
| F6 | Speaker detection GPU vs CPU | identical turns (same speaker on 100 % of speech), 19 s vs 41 s per 21-min track; both tracks in parallel: no gain (36 vs 37 s) |
| F7 | Ollama memory (MLX runner) | grows to 13–16 GB during correction + summary; freed 1 min after (keep_alive) |
| F8 | Built-in llama.cpp vs Ollama (2026-11-20, M1 Pro 32 GB, the 41-min 14:20 call, ~8,800 prompt tokens, one request, both cold, two runs each, GPU otherwise idle) | built-in 92.6 s and 70.6 s (load 1.3 s; 7.4 s with a cold disk cache), peak 6.2 GB RSS, 0 GB right after; Ollama 86.6 s and 81.3 s, peak 5.8–6.5 GB RSS (`ollama ps`: 8.1 GB), 3.2–4.6 GB still held 2 s after. Built-in: prompt 138 tok/s, output 12 tok/s at that context; the JSON schema costs nothing. Another app on the GPU at the same time doubled the time |

## Meeting with screen (2026-11-23)

- The call window has not run on a Mac yet. The screen capture itself ran
  for real on 7.12.2026 (the Swift capture and render, built into a small
  test program in a shell that may record the screen): started in 0.24 s,
  12 frames in 6 s, 1670×1080 HEVC, picture not black. Inside Sokki Test it
  still runs on a sample file, since no session may grant Sokki Test
  Screen Recording.
- What is recorded (10.12.2026, Robin's pick 2): on macOS 14+ every start
  with the screen (window, pill, call and calendar rows) shows macOS's own
  picker: a window, an app or a display, as Google Meet and Loom ask. Not
  yet seen on a real Mac: the picker itself, whether it comes up in front
  while Sokki isn't the active app, and whether content chosen there really
  records without the Screen Recording permission on 14.2, 15 and 26 (Apple
  says so; Chrome uses the picker only from macOS 26.4 on "due to OS issues
  in earlier versions"). If the picker fails, Sokki records the main display
  as before (with the permission). Night run.
  `docs/research/screen-picker-2026-12.md`.
- A single Chrome tab can't be chosen (macOS offers windows, apps and
  displays); the Chrome window records whichever tab is in front.
- A chosen window that is closed: macOS stops sending frames but doesn't end
  the stream (measured 10.12.2026); the video stands still until the meeting
  ends, and the pill still shows the window. A minimized window pauses the
  video and resumes.
- A change made in macOS's menu-bar item for screen sharing (other window,
  or "stop sharing") is followed by the recording, but the pill doesn't show
  it: it keeps the first choice and the blue screen button.
- A whole display chosen in the picker shows Sokki's own pill in the video,
  except on macOS 15.2+ with Screen Recording allowed (then Sokki leaves its
  windows out, as before). On macOS 14–15.1 the pill names no app ("Fenster",
  "App"); macOS tells the app's name only from 15.2.
- macOS 13 and older: no picker; the main display (the one with the menu
  bar), as before.
- The screen added to a running meeting from the pill (7.12.2026): each
  stretch with the screen in becomes its own video; there is no one video
  of the whole meeting with gaps. Without Screen Recording allowed the
  pill says "Im Sokki-Fenster erlauben" and Sokki's window comes forward
  with the Screen Recording dialog, once per meeting (8.12.2026, below).
- After Screen Recording is allowed, macOS asks to quit and reopen Sokki;
  nothing says so in Sokki after the reopen. Since 3.12.2026 setup no
  longer asks for it, and no meeting does either: a "Meeting with screen"
  without the permission records at once without the screen, and once it
  ends the bar offers "Allow now", so the reopen never ends a recording.
  Not seen on a real Mac yet: whether macOS's prompt from "Allow now"
  appears over Sokki's window or only in System Settings.
- Since 7.12.2026 the window's "Meeting with screen" without the
  permission asks first and starts by itself once it is allowed (also
  after macOS's "Quit & Reopen"); untested on a real Mac, since no session
  may grant it. Whether the running Sokki sees the grant without the
  reopen is unknown. The call row and calendar reminder still record
  without the screen and offer "Allow now" afterwards.
- 7.12.2026: the app's own Mac had no Screen Recording grant for
  `org.sokki.app` (only the old `dev.handymeetings.app` had one), so every
  "Meeting with screen" recorded without the screen, and the only sign was
  the "Allow now" offer in the idle bar after the meeting. Since the fix
  (`docs/research/screen-recording-start-2026-12.md`) a screen that isn't
  recorded is logged ("Screen video: not recorded …"), shown as the notice
  "Screen Not Recorded", and, with error reports on, reported at once.
  The grant itself still has to be given once, after a meeting.
- 8.12.2026, still the cause on 0.2.132: the system TCC database (read
  only) has no Screen Recording row at all for `org.sokki.app`, and
  `~/Movies/Sokki/.screen_asked` doesn't exist, so on Robin's Mac Sokki
  had never once asked macOS. The window's "Meeting with screen" asks
  (0.2.130), but Robin used the pill's screen button mid-meeting, which by
  design asked nothing and only said "Bildschirm erst nach dem Meeting"
  for 4 s (the "komische Meldung"). Not a signing or bundle-id problem:
  the installed app is Developer ID signed as `org.sokki.app`
  (`codesign -dv`). Since this fix Sokki asks by itself (Robin's pick B):
  setup has an optional Screen Recording row with Meetings, and Sokki's
  window comes forward with a dialog once at a launch (only if it never
  offered it, setup's row included) and once per meeting that wants its
  screen (pill, call row, calendar row); once allowed, the screen joins
  that meeting by itself (`video::ask_for_permission`). "Später" asks
  nothing more. Still open: whether the running Sokki may record right
  after the grant or only after macOS's "Quit & Reopen" (no session may
  grant it); the dialog during a meeting says to pick "Später" so the
  meeting goes on. The after-meeting "Allow now" bar is gone.
- 8.12.2026, 0.2.134 on Robin's Mac: after "Erlauben" Sokki wasn't in
  System Settings › Screen & System Audio Recording, so there was no
  switch. Sokki did ask (`tccd`: request from `org.sokki.app`, "DB Action:
  None", alert shown). macOS's alert helper (`universalAccessAuthWarn`,
  running since 22.11.) then filed the row under `dev.handymeetings.app`,
  the bundle id `/Applications/Sokki.app` had before the rename; it had
  cached that bundle. The list can't name a row for an app that no longer
  exists, so it showed nothing. Affects Macs where the same path held a
  build with another bundle id while that helper ran (the renamed builds
  from before 25.11.). Fixed on Robin's Mac by ending the helper (launchd
  starts it fresh; a restart does the same). Since then the dialog says,
  4 s after "Erlauben", what to do if Sokki isn't in the list ("+" or drag
  it in) and opens System Settings with Sokki.app shown in the Finder.
  Night test: `scripts/night/test-screen-register.sh` (a fresh bundle id
  asks for real; PASS when macOS's database has its row). Passed
  8.12.2026 on Robin's Mac after the helper restart.
- Before that fix the screen capture started before the meeting and waited
  without end while macOS showed one of its own prompts, so a "Meeting with
  screen" could fail to start at all. Now the meeting starts first and the
  capture gets 15 s; not yet seen on a Mac where it actually hangs.
- "Allow now" a second time: macOS shows its prompt only once per app, so
  Sokki opens System Settings › Screen Recording instead. Untested on a real
  Mac (no session may answer the prompt).
- Setup asks for System sound by opening the tap for a moment; macOS has
  no way to read the answer, so the row says "Asked", not "Allowed".
- Setup without Meetings turns off "Notice meetings"; picking Meetings
  leaves it as it was.

## Notice in the meeting chat (2026-11-24)

- Teams has not been tried: it isn't installed on the test Mac. Its
  meeting window and chat field are found by the same generic rules
  (a "leave" button, a field named like "Type a message").
- Meet only when its tab is the active tab of a window: Chromium shows
  background tabs to Accessibility not at all. Sokki retries for 2 min.
- Zoom posts to whoever the chat's "To:" is set to; usually Everyone.
- "stop" is seen only while the chat panel stays open (Sokki leaves it
  open after posting). Closed, Sokki stops watching and says so in the log.
- Someone without the chat (phone dial-in, mobile with the chat hidden)
  sees neither the line nor a way to type "stop"; they can still tell
  the user.
- A screen video moved to the Trash on "stop" may still be rendering.
- Accessibility sees only windows on the current desktop (Space). Zoom or
  Teams on another desktop: Sokki brings the app here, at most once a
  minute, and gives the front back after posting. A browser is never
  brought here (its window in front need not be the call's), so Meet on
  another desktop fails after 2 min with the banner.
- Chrome rejects both accessibility switches (AXManualAccessibility
  -25205, AXEnhancedUserInterface -25208) yet shows Meet's page anyway
  once another assistive app has woken it; on a Mac with none, untested.

- Sokki brings the call app to the front for about a second to post.
  It first waits for a 1.5 s pause in typing (at most 15 s); keys typed
  in that second still land in the meeting chat.

Tested 2026-11-24 in own test calls, Sokki in English: Zoom (posted in
0.8 s; "stop" → stopped, deleted, "Stopped and deleted.") and Meet in
Chrome (posted in 2.1 s; "stop" → same).

## Notes to everyone (2026-11-24)

- Sending needs Gmail connected or Apple Mail with an account; Outlook and
  other mail apps don't work yet. Google approved Gmail (`gmail.send`) on
  2026-12-01, so the Gmail option shows for everyone.
- With Gmail, "stop" replies land in the person's inbox, but Sokki can't
  read them (`gmail.send` only; reading needs a restricted scope with a
  paid security audit): the person adds the sender under "No mail to".
- Attendees come from the Mac calendar, or from a Google account connected
  directly (2026-11-30, `meeting/gcal_account.rs`; only with
  `meetings.gmail_testing` until Google reviews the calendar scope,
  `CALENDAR_VERIFIED`). A calendar that is in
  neither has no attendees for Sokki, and the button says "No calendar
  event".
- Everyone invited gets the mail, also people who never joined; only a
  "declined" answer keeps someone out.
- Two events at the same time with links for the same app (two Meet
  invitations, a browser call): the one that overlaps the recording most
  wins, which can be the wrong one.
- "Stop" replies are read from Mail's inbox only when Sokki sends next;
  an objection arriving in a mailbox Mail doesn't show is missed.
- A blocked Mail (a dialog open, offline account) makes sending wait up to
  90 s before it fails.
- On by default (2026-11-25): installs from before turn it on once, also
  for someone who had turned it on and off again in 0.2.13 (that wasn't
  recorded).
- Gmail connected before 2026-11-25 also granted `gmail.metadata` (for the
  dropped mail before a meeting); Sokki no longer uses it. Disconnect and
  connect again to grant only sending.
- Copy buttons (2026-12-03, `copy_link.rs`): only in the HTML mail, so not
  when Apple Mail sends (text only). Classic Outlook for Windows cuts links
  after 8,192 characters (2,084 before build 16116): a transcript longer
  than ~15 minutes then opens sokki.org/copy with "This link is
  incomplete"; the attached file still works. A transcript whose link
  passes 60,000 characters (none of 58 real meetings, longest 47,000 at
  2 hours) or would clip the mail gets no button. Clicking through Gmail's
  or Outlook's link protection passes the whole link, text included,
  through Google's or Microsoft's redirect: the same company that already
  holds the mail.

## Fix it in place (2026-12-14, docs/design/fix-in-place.md)

- Tested end to end only with a made-up Gmail (`SOKKI_TEST_GMAIL=expired`,
  `scripts/night/test-gmail-reconnect.sh`, window open and closed); a real
  expired Google token has not been re-signed through the row yet.
- Slack's "signed out" (notice, row "Slack verbinden", the huddle notes
  posted again after the sign-in) has no end-to-end test: Sokki has no
  made-up Slack. Huddles waiting for Slack's sign-in are remembered only
  until Sokki quits.
- The row top right on Windows is the same window as the call question
  (`meeting/prompt.rs`), not measured on a Windows PC for this row.
- One click can't flip a macOS permission: the button opens the exact pane
  (Microphone, Screen & System Audio Recording, Calendars, Automation), the
  switch stays the person's; the notice stays until the next try works.
- Linux has no pane to open for the microphone; the text keeps the path.
- Workflows' approved mails (`mail::send_prepared`) show an expired Gmail
  as the click's error, without the button.
- The send button's hint "Sokki darf den Kalender nicht lesen." on a
  meeting has no button of its own; Settings › Meetings › Mail has it.
- Translations other than English and German keep the old texts that
  name the settings path for the microphone and models.

## Notes into the Slack huddle's thread (2026-11-24)

- Tried against a real huddle on 2026-11-24 (alone in a private test
  channel): the profile gives `in_a_huddle` and the call id, but its
  `huddle_state_channel_id` stays empty, and `calls.info` answers
  `internal_error` for a huddle. The channel therefore comes from the
  Slack Mac app's log (`Created huddle_<channel> child window`). If Slack
  changes that line, Sokki finds no channel and says so; Slack in a
  browser has no such log. Fix idea then: the huddle window's title
  ("Huddle in #name") through Accessibility, resolved with
  `conversations.list`.
- Unverified: that `room.participant_history` lists everyone (one person
  so far).
- Slack deletes the message of a huddle once it ends if nobody wrote in
  its thread (seen alone in a test channel; with two or more people not
  yet tried). A post into that thread is accepted but lands in the
  channel as a normal message, so Sokki checks first that the message
  still exists and otherwise posts nothing ("no thread to post into").
  Fix idea: post the chat notice ("Ich schreibe lokal mit Sokki mit …")
  into the thread while the huddle runs; that keeps the thread and tells
  everyone.
- **Fixed 2026-11-27:** no huddle was ever posted from a release. Releases
  were built without the Slack app's client id, so Settings › Meetings
  showed no "Connect Slack" row, nobody could connect, and
  `slack::recording_started` returned at once (no `Slack:` line in the
  log; the huddle at 10:08 on 27.11. was detected and recorded). Now the id
  is built in. Robin still has to connect once.
- **Fixed 2026-11-29:** a huddle's channel was not found ("channel not
  found (profile, Slack's log)" every 15 s, nothing posted). Slack had
  started a new `webapp-console.log` two seconds after its `Created
  huddle_…` line, so that line was only in `webapp-console1.log`. Sokki
  now reads the end of both, and also takes the channel from `Marking
  huddle as STARTING [<team>, <channel>]`.
- The Slack app isn't publicly distributed: the "Connect Slack" row shows
  in every release, but only members of the app's own workspace can
  connect; anyone else presumably gets an error from Slack at sign-in (not
  tried) and Sokki waits out its 5 minutes. Fix: public distribution (api.slack.com, needs
  Robin's login), see `crates/sokki-slack/SLACK_APP.md`.
- Only a huddle Sokki detected as a Slack call is posted; a recording
  started by hand during a huddle has no channel. Fix idea: ask the
  profile on a manual start too.
- The huddle's message must be among the newest 15 messages before Sokki
  started recording, else up to three more pages, a minute apart (the
  limit for apps outside the Marketplace).
- The sign-in comes back to `http://localhost:47821`. Slack asks for HTTPS
  redirects before an app may be installed in other workspaces; whether
  localhost counts with PKCE is not documented. Fix idea if not: a
  `sokki://` link (custom schemes are always "desktop" redirects).
- Workspaces where admins approve apps: the first sign-in waits for an
  admin.
- The summary's Markdown becomes Slack mrkdwn (headings bold, `- [ ]` as
  ☐); tables and images aren't converted.
- Other languages than German and English: the post's file name uses the
  English "Transcript".
- Notes mail after a huddle: Sokki reads who is in the huddle once a
  minute while it records, so someone who joined in the last minute can be
  missing. Everyone who was in the huddle gets the mail, also someone who
  joined for ten seconds. Slack shows an address only if the workspace
  lets apps see it (Slack's default) and only for people in the same
  workspace; guests from other companies in a Slack Connect channel may
  have none and are left out ("no address").

## Phone app (Android, 2026-11-26)

| # | Problem | Fix idea |
|---|---|---|
| P1 | **Gone 2026-11-26: the phone no longer writes meeting transcripts** (Robin: too battery intensive; without a Mac a recording waits for one). It was: a transcript written on the phone (no Mac) only runs while Sokki is on screen. Leave the app or lock the phone and Android freezes it (`isFrozen=true`), and the transcript waits until Sokki is opened again. Pixel 7: a 3-minute clip stood at 0 words for 6 minutes in the background, then finished 59 s after Sokki came back. A 30-minute meeting takes 12.6 minutes with the screen on (`docs/research/android-phone-transcript-2026-11.md`) | run the transcript in a foreground service with a "Writing the transcript" notification, in Rust or Kotlin, not in the WebView |
| P2 | "Note ready" can come up to 15 minutes after the Mac finishes when Sokki is closed: Android runs a background job at most every 15 minutes (`NoteCheck.kt`). With Sokki open the note arrives within 4 s | the Mac pushes to the phone (Firebase Cloud Messaging, or a relay the phone keeps open), if 15 minutes turns out too slow in real use |
| P3 | After the phone restarts, "Note ready" for notes still in progress waits until Sokki is opened once: the job isn't kept across a restart (that needs the boot permission) | `setPersisted(true)` plus `RECEIVE_BOOT_COMPLETED`, once a real case shows it's needed |
| P4 | **Fixed 2026-11-29:** a meeting sent live from the phone had its summary model loaded only at the stop. It now preloads as for a recording here (`preload::spawn_while`): 3-minute test meeting, summary step 14.4 s instead of 23.2 s | – |
| P5 | A freshly paired phone's first link requests sometimes get no answer for a minute or more although the Mac answered (emulator, 26 Nov 2026; root cause in the link layer not found). Live pieces then start ~20 s late and catch up | the 12 s limit per live request and the retries cover it (`mobile/src-tauri/src/link.rs`); look into iroh if it shows on real phones |
| P6 | When the Mac restarts during a phone live meeting, the part it had received stays behind in its meeting folder (no meeting in the list; the phone sends the whole recording after the stop) | delete orphaned `*-phone` folders without a record at start, once it happens for real |

## Keyboard (Android)

Measured on Robin's writing (47k words, `mobile/keyboard/tools/robin_eval.py`, 2026-11-23).

| # | Problem | Fix idea |
|---|---|---|
| K1 | Autocorrect only runs in fields that ask for it or are multi-line (HeliBoard/AOSP rule): a single-line field without the autocorrect flag changes no word on space | decide whether to autocorrect plain single-line text fields too |
| K2 | After "das"/"die" used as a pronoun, an English verb gets a capital: "lass uns das Push", "kann ich das Skip", "war das Fine" | a small German part-of-speech tagger |
| K3 | A third of lower-case nouns stay lower case: words German writes both ways (die kosten, die suche), English nouns with no article before (sales call) | same tagger; capitals after articles measured and rejected (half wrong in chat) |
| K4 | One-slip typos with two plausible fixes are left alone (fot: for/got, wiel: weil/viel): 18% of his typos | correct the previous word once the next is typed (77.5% instead of 74.6%) |
| K5 | His own names and terms get changed, about one per 4,000 words (tool, product and people's names, e.g. a name like Jovan → Johan) | learn a word after an undone autocorrection |
| K6 | **Fixed 2026-11-24:** a word typed right after "." or "," stuck to it (like "done.we", "klar,dass"): 15 times in Robin's journal 19.–24.11. (2,700 words), plus "z.B." which must stay. HeliBoard adds no space after typed punctuation | the space goes in when the next word ends (`Spacing.kt`); replayed on the journal: 15 fixed, nothing else changed. After a dictation the next typed word gets a space (`InputLogic.sokkiAfterDictation`) |
| K7 | **Fixed 2026-11-25, check on real dictations:** Android dictation: a pause inside a sentence ended a piece, and Parakeet ended it with a period, so the next piece started lower case (like "…the meeting is. ready by noon", 14 times in 6 days of Robin's journal) | the keyboard now streams the whole dictation into Nemotron Streaming (`keyboard_voice.rs`): no pieces, one punctuation pass. Test clips with pauses between sentences come out right; a real pause inside a sentence is not tested yet |
| K8 | Android dictation keeps English fillers ("um", a few times a day); the Mac removes them | the Mac's filler filter on the phone too |
| K9 | Robin's Pixel runs the old debug app `dev.verbatim.mobile`; its journal (since 19.11.) and keyboard settings stay with that app when `org.sokki.app` is installed | copy `files/typing_log` over by adb before switching, or "Send to Mac" from the old app's developer page once it has one |
| K10 | Android: keys typed while a dictation is still finishing (strip shows the dots) can land at the start of the field: the keyboard ignores cursor updates while Sokki types, so it works from an old cursor position (emulator, 2026-11-24: "Bus." landed before the dictated sentence). Since 2026-11-25 finishing takes 0.2 s instead of ~3 s (Robin's Pixel), so the window is small, but still there | let the keyboard catch up before the first key after a dictation, or end the dictation on that key |
| K11 | **Gone 2026-11-26 with Nemotron (the phone reads with Parakeet again):** Android dictation: Nemotron Streaming left out the period at the very end of a dictation ("… bis später und liebe Grüße" for "… liebe Grüße.", 1 of 1 German test clips on the Pixel, 2026-11-25); the keyboard then underlines the last word, as it does for any word the cursor touches | wait for a real dictation that shows it; then end the text with a period when the model gives none |
| K12 | **Worked around 2026-11-26 (keyboard link over the relay only; direct only in debug builds with `debug_direct`):** Android dictation through the Mac: on the emulator and on Robin's Pixel, the first dictation on a link younger than a few seconds stalled ~16 s (the link had just moved from n0's relay to a direct path) and the phone took over after 2.5 s. The same on the Mac's loopback and relay-only on the emulator worked. Not seen on a real phone yet | check on Robin's Pixel over Wi-Fi (logcat `SokkiVoice: Mac: dictating (direct|relay, …)`); if it shows there, hold dictation on the relay until the direct path has settled |
| K13 | Android dictation through the Mac (with the cleanup on since 26.11.: cleaned paragraphs live, done 1.1–3 s after the stop): the text stays underlined until the stop (the Mac's live text may still change), then the whole text is typed at once. Done 0.3–1.5 s after the stop (Mac reads it all again; 15–65 s clips, 2026-11-26) | type the words the Mac's live text has kept unchanged for a while, as the Mac's cleanup does with settled sentences |
| K14 | Android dictation on the phone (no Mac, Parakeet in pieces, 2026-11-26): done 2.4 s after the stop at the median, up to 4.5 s (Pixel 7, test clips; Nemotron was 0.3 s), and the live text ~1 s behind the speech. The cost of 12 % instead of 17 % different words on Robin's voice | read the last piece while the person still speaks (only its last second is new at the stop); a read of the growing piece that runs at the stop could be cut short |

## Typing on the Mac: autocorrect (2026-11-25)

`crates/sokki-autocorrect`, the phone keyboard's model (`crates/sokki-typos`). Off by default.

| # | Problem | Fix idea |
|---|---|---|
| M1 | Chrome and other Chromium browsers show page text fields only in their screen-reader mode (`AXEnhancedUserInterface`), so Sokki switches it on for the browser in front while autocorrect is on (`mac.rs`, `CHROMIUM`). That mode makes the browser animate window moves done by window managers (Rectangle, Magnet …) and costs it some CPU; not measured yet. Electron apps (Slack, Claude) get `AXManualAccessibility` instead. Measured 25.11. with the lab (`scripts/autocorrect-lab.sh`): fields appear about 2 s after the switch, so Sokki sets it about once a second for the app in front | measure the browser's CPU with the mode on; if a user with a window manager complains, offer a per-browser opt-out |
| M5 | Chrome takes the typed fix only in its active window. Tested 26.11. with a test window in front: input, textarea and rich editor (contenteditable) each fixed every word exactly, typing with 150 and 400 ms pauses (18 of 18 fixes). If the window isn't active, the fix doesn't arrive: Sokki leaves the word as typed and selects nothing (`the fix didn't arrive` in the log). A word typed within ~2 s of Chrome's start is missed while its screen-reader mode wakes (M1) | Robin tries it in Chrome, Slack and Claude after the release |
| M2 | Cmd-Z after a fix: unknown whether apps undo a word replaced through Accessibility (a 2008 report says TextEdit doesn't). Backspace right after a fix works | try it in Chrome, Slack, Claude |
| M3 | Third-party apps built on Apple's text fields (not Chromium/Electron) get macOS's autocorrect and Sokki's: two correctors on one word | exclude them once a real case shows up |
| M4 | The same open cases as the phone (K2–K5): two plausible fixes are left alone, the user's own names can get changed until undone once | as K4, K5 |
| M6 | A German noun + s that is a real genitive stays as typed, also where the plural was meant ("die Transkripts" for Transkripte); the English "transcripts" is one slip away too (`docs/research/mac-autocorrect-2026-11.md`, "The user's own words as fixes") | an -s form after "die" competes with the -e plural, once more real cases show up; needs the sentence's language to outweigh the English word |
| M7 | The key count (`sokki-keys`, `note_key_down`) is about 2–3 % short of the characters typed, in every app (journal 26–27 Nov: 1 of 33 in T3 Code, 1 of 50 in the Claude app, 1 of 60 in WhatsApp). Cause not found: the hook re-posts nothing and counts every key-down not posted by Sokki. Autocorrect and the journal each allow one character more than keys pressed, so a word stays typed; two missed keys in one word still lose it | find which key-downs the tap doesn't see (a tap disabled by timeout, a key while the callback waits on its lock); count them in the log |
| M8 | A typo web text makes so often that the frequency table counts it as a word stays when it is not a swap of neighbouring letters (a missing or extra letter). The swap case ("nciht", "teh") is fixed on the Mac since 30.11.2026 (`web_typo`, `docs/research/web-typos-2026-11.md`); the phone keyboard (`Typos.kt`) and the Python twin still leave "nciht" | the same check in `Typos.kt` and `typo_model.py`, measured on the phone's QWERTZ; other slip kinds once a real case shows up |
| M9 | A fix made at a dot inside an address ("lea.marx@…" → "Lea") shows for a moment and is taken back with the next letter (`Outcome::Address`, `docs/research/autocorrect-addresses-2026-11.md`); an address typed with a space after the first dot ("peec. ai") or ending in a dot is still a sentence end to Sokki | waiting at every dot would avoid the flicker but lose the fix of the last word of a message sent with Enter |
| M10 | Autocorrect knows the fix but doesn't apply it: 256 of 881 fixes on Robin's Mac (30 Nov – 3 Dec), 229 of 1,132 (5–10 Dec, 234 of them in T3 Code, chacne → chance among them), `edit not seen typed` in `autocorrect_fixes.jsonl`. **Fixed 2026-12-10 (cause found in simulation):** T3 Code's rich editor shows a typed key in the text a few ms before the cursor moves past it, so the read didn't fit the keys and the word's typed run broke. Sokki now takes the cursor as after characters added exactly at the last cursor (`on_key`, `inserted_exactly_at`); a fix is still typed only once the cursor shows where it should. Simulation (`a_cursor_that_shows_after_the_text_still_fixes`): 305 → 1,390 of 1,440 typos fixed, 0 wrong (`docs/research/autocorrect-baseline-2026-12.md`) | after the release: the share of `missed` in T3 Code in `autocorrect_fixes.jsonl` (was 23 %); misses left are pastes and other reads |
| M11 | **Fixed 2026-12-03:** the journal took a message's first typed letter for text that was there before (prefill): Sokki reads a field when a key is pressed, so its first read of a new message already held that letter. 178 of 2,145 entries (26 Nov – 3 Dec), so their first word never counted as typed for word learning and the word check | a first read holding at most 3 characters, no more than the keys just pressed, counts as typed (`sokki-journal` `Field::open`, test `the_first_key_before_the_first_read_is_typed`). Entries written before the fix keep it; `scripts/typing-truth/build.py` reads them that way too |

## Usage data, "Help improve Sokki" (2026-11-24)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| U1 | Setup is counted only from people who turn the switch on (setup step 5); quitters and people who say no are never counted | – | compare with sokki.org's `zip_downloads` in PostHog; no tracking without consent |
| U2 | The frontend's call per setup screen is checked by the type check only; the Rust side by `scripts/test-usage.sh` (`SOKKI_TEST_SETUP` replays setup, as the test app never shows the setup window) | – | test it once in a fresh test app when a window on screen is fine |
| U3 | Notes sent by mail or Slack, Ask and History search are not counted yet (mail and Slack aren't in `meetings` yet) | – | `usage::count` with a new `Count` where they land |
| U4 | Deleting at PostHog needs a personal API key (`POSTHOG_PERSONAL_KEY`); until Robin sets it, ids wait in `posthog_forget` | – | Robin creates the key; the hourly cron then deletes |
| U5 | The counter read ~700,000 rows a day for one sharing install: every upload summed all earlier ones (`SUM(bytes) FROM donations`); 5M a day is the free limit | 874 rows × 227 uploads | fixed 2026-11-25: running total in `cache` (`storedBytes`), one row per upload |
| U6 | Workers KV's free plan allows 1,000 writes, deletes and lists a day, and 1 GB. On 24.11. one `/forget` used up the deletes and stopped halfway | 874 clips of one install | fixed 2026-11-25: deletes in stages within a daily budget, uploads "try later" above one (`kv_ops`). fixed 2026-11-25: audio in R2 (EU, 10 GB free, deletes free); older files move over from KV hourly |

## First run (2026-12-03, `docs/research/first-impression-2026-12.md`)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| FR11 | Setup's last screen "Alles bereit" / "All set" says Sokki is in the menu bar now and draws a menu bar menu, but on the Mac the menu bar icon is off by default (`default_show_tray_icon`): there is nothing to find | `tests/setup.spec.ts` all-set-de, 14 Dec | text and picture without the menu bar, or the icon on by default (Robin decides) |
| FR10 | First dictation after opening takes 200–240 s on a 16 GB+ Apple Silicon Mac (pass: < 3 min): setup recommends Cohere Transcribe 2 there (2.3 GB, since 10 Dec), and Try it waits for its download | `scripts/test-first-run.sh`, 14 Dec: model on disk 172 s / 200 s after Download | Try it with Parakeet (740 MB) while Cohere downloads, or accept the wait (Robin decides) |
| FR9 | The speed words on the model cards come from the catalog's Ryzen 7 4750U laptop (Vulkan iGPU, or its CPU) on every computer: on an M1 Pro, Cohere Transcribe 2 reads "Mittel, Wörter erscheinen nach kurzer Wartezeit" (catalog 9.4×, ~3 s for 30 s) though it does 31× there (0.5 s after a 15 s dictation, `docs/research/transcription-quality-2026-12.md`) | `tests/setup.spec.ts` "speech model by machine", 10 Dec | an Apple Silicon factor once base M1/M2 chips are measured too (only the M1 Pro is) |
| FR8 | Setup's speech model cards: the column heads run into each other where the word for speed or size is long ("GESCHWINDIGKEIT" over "EN"; also ca "VELOCITAT", da "HASTIGHED"/"STØRRELSE", it "DIMENSIONE", id "KECEPATAN", pt "VELOCIDADE"), and "Geschwindigkeit" ran into the speed bars on the selected card | `tests/setup.spec.ts` screenshots, 10 Dec | German fixed 10 Dec: its own short head "Tempo" (`modelTable.speedCode`), the selected card's label column fits its word; the other languages need short heads too |
| FR7 | Downloads of the notes model and the search model were cut off 5 s in by the sokki.org counting link's timeout | 6 of 6 tries on 4 Dec | fixed 4 Dec (`llm.rs download_file`): sokki.org only gives the redirect |
| FR1 | A real meeting in the first ~8 min after opening (Gemma, 5.1 GB, still downloading) gets its note without summary; the summary is added once Gemma is on disk. The sample call already waits for Gemma (its Play button shows the download) | Start meeting right after setup | The card now says "follows once the notes model has downloaded"; with Claude Code/Codex picked there is no wait |
| FR2 | A waiting summary waits for free memory without end; on a busy Mac it didn't come in 30 min, and a CLI's summary waited for the Mac's memory too | memory pressure level 2 the whole time | Fixed 3 Dec: only a model on this Mac waits for memory; the card says what it waits for ("5.6 GB needed, 2.1 GB free") with "Try now" and "Write with Claude Code"; after 10 min a notice |
| FR3 | "Sokki" transcribed as "sake"/"Saki"/"Zocke" by 5 of 9 synthetic macOS voices, though "Sokki" is in the default vocabulary | `say` voices; real voices 32 of 32 right (meeting notes, dictations) | none until a real voice misses it: "sake" is a real word the swap must leave alone |
| FR6 | When two voices sound alike, speaker detection can give 0.5–1.3 s of one person's sentence to the other; that sliver, transcribed alone, loses its word or makes some up | the sample meeting with Priya as bf_emma: 4 of 15 notes (fixed for the sample with another voice, 4 Dec) | transcribe a short turn together with its neighbours and give each word to the turn it falls in; a sliver rule was tried and reverted (it also takes a real short "Ja.") |
| FR5 | Test harness only: macOS Accessibility sometimes lists no window for the transparent, off-screen test window | 3 of ~20 runs, Sokki idle in its event loop | `scripts/test-first-run.sh` says HARNESS (exit 3); run again |
| FR4 | The search model (334 MB) downloads at the same time as the speech model | both start when setup reaches Try it | start it after the speech model too |

## Windows (2026-12-10, branch `claude-r/windows-port`, `docs/windows.md`)

| ID | Problem | Seen | Next step |
|---|---|---|---|
| W1 | Fixed 10 Dec: the tray tooltip and icon failed to change ("Unspecified error") at every start and recording, because the icon was hidden (`show_tray_icon` off, the Mac's default). Windows now shows it by default, and a hidden icon's updates are skipped quietly | GitHub Windows runner (Windows Server 2025), 3 of 3 starts | `e2e.ps1` fails on any logged error |
| W2 | Fixed 10 Dec: `sokki.exe --transcribe-file` / `--list-devices` / `--list-models` printed nothing in a terminal (a GUI-subsystem app has no console). They now attach to the console they were typed into (`main.rs` `attach_parent_console`); the prompt comes back first, CLI.md says how to wait | runner | `e2e.ps1` phase E reads the console window |
| W3 | Fixed 10 Dec: the sidebar cut "Notizen" to "N…" beside the chip "Ctrl+Shift+N" (Linux too); the sidebar is 24 px wider where shortcuts are spelt out (`docs/design/shortcuts.md`) | `tests/windows.spec.ts` screenshot | |
| W4 | Meetings came to Windows on 10 Dec (recording with loopback, call detection, processing, summaries, Google Calendar and Gmail), and so did autocorrect and "Keep what I write" (UI Automation). Classic Outlook's calendar and mail stand in for the Mac calendar and Apple Mail since 10 Dec (`meeting-mail/src/outlook.rs`, docs/research/windows-outlook-2026-12.md). Screen recording ("Meeting with screen") too since 10 Dec (GDI and Media Foundation, `video/windows.rs`). Still macOS-only: the call app's speaker names and chat notice (Accessibility). The new Outlook and Outlook on the web have no way in without Microsoft Graph. The spelling check when fixing a word uses Windows' own checker since 10 Dec. The settings hide the Mac-only rows on Windows | runner, `e2e-meetings.ps1` (M7 with a made-up Outlook, no real Outlook tested; M8 the screen) | Graph for the new Outlook (needs our own Microsoft tenant, and in most companies an admin's consent); UI Automation for Teams/Zoom names |
| W5 | Fixed 10 Dec: the installer carries llama.cpp's own Windows CPU build of `llama-server` (b12572, the Mac's version, SHA-256 checked); summaries run on the built-in Gemma 4 E4B. Dictation cleanup is on by default on Windows too, as on the Mac (`dictation_cleanup_enabled`, no Windows exception in the code; until 12 Dec this line said it was off): once Gemma is downloaded, ~5–10 tokens/s writing on office CPUs may add 10–15 s per dictation (not measured on office hardware, W7) | runner, `e2e-meetings.ps1` M2 | measure on office hardware; then decide whether Windows gets the switch off by default; a Vulkan build for PCs with a graphics card |
| W6 | The installer was named after the crate version (`Sokki_0.10.1_x64-setup.exe`) and the build used upstream's Azure signing command; the runner now builds with Sokki's brand config, and `scripts/windows/build-release.sh VERSION` builds a release's installer with its version, signs it for the updater on the Mac and adds `windows-x86_64` to `latest.json` | runner; test release 0.2.999 built, tested and signed end to end on 10 Dec | since 0.2.153 the installer is built in the public repo on the release tag (`.github/workflows/windows-release.yml`), without the end-to-end test (it stays in the probe repo); it reaches the release about an hour after the Mac files; no Authenticode signature yet (SmartScreen warns) |
| W7 | Speed never measured on office hardware; the runner (2 vCPU AMD EPYC) did Parakeet Ultra at ~2.6–4× real time | runner, 10 Dec | a used ESPRIMO P558 or similar |
| W8 | Fixed 10 Dec: starting Sokki took the keyboard focus with its hidden window, so what was typed or pasted right after went nowhere. The main window is now created without focus on Windows; showing it focuses it | runner (`e2e.ps1` saw "Sokki" in front 0.6 s after the start) | `e2e.ps1` fails if "Sokki" comes to the front |
| W9 | Workflows, the `sokki` command and the MCP server for AI apps were not on Windows (a Unix socket, `/bin/sh`) | `e2e-meetings.ps1` M6 | fixed 10 Dec: AF_UNIX socket (`uds_windows`), `sokki.exe` in the app and on the user's PATH, hooks in Git Bash, paused during a meeting by suspending their threads. Left: Sokki doesn't reopen the Claude app after connecting it (the Mac does); the PATH entry stays after uninstalling |
| W10 | Dictation on the 2-vCPU runner: text arrives 8–9 s after the stop (7 s English clip, 17 s German), live text keeps up | runner, 10 Dec | measure on office hardware; the planned speed check suggests a faster model |
| W11 | Fixed 10 Dec: Notepad pasted the old clipboard, restored 60 ms after Ctrl+V; Windows now waits 500 ms, as Linux does (new installs) | runner, `e2e.ps1` (English run) | check on office hardware that 500 ms is enough |
| W12 | Texts written for the Mac say "Mac"; on Windows every language shows "PC" instead, swapped once when the translations load (`src/i18n/windows.ts`, German case endings too). A text that should say "Windows" needs its own key | `tests/windows.spec.ts`, `e2e-meetings.ps1` M5 fails on "Mac" in the window | |
| W13 | Fixed 11 Dec: Gmail and Google Calendar on Windows need Sokki's Google sign-in compiled in (`SOKKI_GOOGLE_CLIENT_ID/SECRET`, read by `build.rs`); the runner's builds now get them as repository secrets of the probe repo (`scripts/windows/windows-app.yml`) and, for releases, of feynnon/sokki (`.github/workflows/windows-release.yml`) | runner builds | |
| W14 | Notifications show only for the installed app: Windows ties them to the app id on the installer's Start-menu shortcut, so a `sokki.exe` started from a build folder shows none | by design of Windows | none needed |
| W15 | Loopback records everything the PC plays, Sokki's own sounds too (a dictation's chime during a meeting); the Mac's tap leaves Sokki out | not seen yet | exclude Sokki's process (Windows 10 2004+ process loopback) if a real note shows it |
| W16 | Fixed 10 Dec: `sokki --start-meeting` lost the call side. The second process hands the flag over as a window message, and inside it COM can't call Windows' audio service: the loopback failed with E_UNEXPECTED three tries out of three. The capture now opens and closes on a thread of its own (`sokki-recorder/src/loopback.rs`); on the runner it then started in 448 ms | runner, `e2e-meetings.ps1` M3 (runs 48639773554, 48650814561) | |
| W17 | Fixed 10 Dec: a key typed while autocorrect swapped a word could land inside the word or get lost. The keyboard hook now holds the keys typed meanwhile and sends them on after the fix, as on the Mac (`sokki-keys/src/hold.rs`); Shift is held with them, Ctrl, Alt and the Windows key end the hold at once. On the runner a hold lasted 44–66 ms in Notepad | runner, `e2e.ps1` F (run 48663325484) | |
| W18 | The first fix in Chrome once didn't land: the fix was typed (UI Automation showed the word selected), but within 250 ms the field still held the typo, so Sokki left the word as typed and sent the held keys on (held 301 ms). Nothing was lost. The next fix in the same Chrome took 68 ms; Edge and Notepad never missed | runner, 1 of 2 runs (48663325484; 48639773554 fixed it) | watch the journal on a real PC; if it repeats, find out whether Chrome drops keys typed while it first builds its accessibility tree |
| W20 | Fixed 10 Dec: the `sokki` command went onto the PATH as `\\?\C:\…`, a form cmd and PowerShell can't run from; Sokki now writes the plain path (`commands/workflows.rs` `plain_path`) | runner, `e2e-meetings.ps1` M6 | |
| W21 | Not checked on a real PC yet: that what the PC plays lands in the note. On GitHub's Windows runner the virtual sound card (VB-CABLE) passes sound on (its recording end hears it), but WASAPI loopback of its output is exact silence, also with Python's `soundcard` and no Sokki (probe run 48745539753, 11 Dec). Sokki's loopback starts there, notices the zeros and rebuilds the tap, as it should | runner, `e2e-meetings.ps1` M3 (says NOT CHECKABLE HERE when the check without Sokki is silent too) | a real Windows PC playing a call through its speakers |

## Omarchy / Linux (2026-12-11, branch `claude-r/omarchy-ready`, `docs/omarchy.md`)

| # | Problem | Seen | Fix / next step |
|---|---|---|---|
| OM1 | `sokki-bin` is in no package repository: Omarchy's Install menu can't offer it before it is installed, and every install and update builds it with makepkg from the GitHub release. `omarchy update` does update it (post-update hook, since 12 Dec) | AUR RPC: 0 results; aur.archlinux.org/register: "New account registration is temporarily closed" (12 Dec 2026, a wave of bot sign-ups) | best: `pkgbuilds/sokki-bin` in Omarchy's own repository (omacom/omarchy-pkgs takes outside package PRs; recipe ready in `packaging/omarchy/sokki-bin`, needs Robin's OK for the PR); else the AUR once it opens again (key `~/.config/aur/aur_ed25519`, secret `AUR_SSH_KEY`, the release's `aur` job) |
| OM2 | Fixed 11 Dec: sokki.org/omarchy, the install link in install.sh and the package, was a 404 | `curl -I` | the website Worker serves install.sh there (live with the Worker's next deploy); until then the raw GitHub URL |
| OM3 | Fixed 11 Dec: after an update the old service kept running until `systemctl --user restart sokki`, and its worker (`/proc/self/exe` "(deleted)") couldn't start the next meeting's processing | – | the service restarts onto the new binary once idle (exit 75); helpers start `paths::own_exe()` |
| OM4 | Fixed 11 Dec: `sokki version` said 0.3.0 (the crate), not the release | – | `SOKKI_VERSION` from the tag in `linux-release.yml`; the Mac and Windows bundles of the CLI still say 0.3.0 until their builds set it too |
| OM5 | Fixed 11 Dec: a recording where nobody spoke became a failed meeting with a "Meeting note failed" notification | board card "linux", VM 19 Nov | as on the Mac: no note, the meeting leaves the list, "No speech, nothing saved" |
| OM6 | Fixed 11 Dec: the "Record this call?" notification stayed after a key, the bar or the CLI answered it | board card "linux"; VM 11 Dec (the shell plugin's card, on shells without a quiet panel) | dismissed by title when the question ends: the service's own card on `CloseAsk`, the plugin's in `transition()` (`omarchy-notification-dismiss`); VM: gone after Super+Ctrl+M, Enter |
| OM7 | Omarchy 4.6 was checked only by function until 14 Dec: on 4.6.1 the test VM showed no picture (Hyprland 0.57 on the VM's virgl GPU gets GLES 3.0; grim, wf-recorder and the QEMU window stayed empty). Since 14 Dec the VM draws on the CPU instead, and the bar panel, the question card, the launcher, the menu rows, the note and dictation were seen and filmed (install, Omarchy menu, a call with "Record this call?", naming a speaker, dictation into Omawrite). What's still unseen is Sokki on a real GPU, with Omarchy's animations on (the VM turns them off when it renders in software) | VM 12 and 14 Dec, `packaging/omarchy/vm-test/README.md` | software rendering in the VM: `GBM_ALWAYS_SOFTWARE=1` and `LIBGL_ALWAYS_SOFTWARE=1` in the guest's `~/.config/uwsm/env`, then a reboot. A real Omarchy machine is still needed (OM8) |
| OM8 | x86_64 never ran on a real Omarchy desktop (the VM is aarch64); the container builds and tests it | – | a real x86 laptop with a GPU (board card "linux": the most important test) |
| OM9 | A pending Linux update restarts the service only at a 5-minute tick after everything went idle; a call declined with "Not now" keeps the old binary until the call ends (a new service would ask again) | design | – |
| OM10 | ASR: "Omarchy" still comes out as "Omati" now and then, despite the glossary (`glossary = ["Omarchy", "Hyprland"]`, which fixed 5 of 7 on 19 Nov) | VM 11 Dec, `demo_en` (1 of 2 calls) | a stronger correction for glossary words (the Mac's autocorrect) |
| OM11 | Dictation without cleanup keeps the recogniser's punctuation: "Note for the team The launch moves to Monday" (no colon or period after "team") | VM 11 Dec, made-up TTS dictation | dictation cleanup on Linux (the Mac's Müsli) needs a language model; none runs in a 4 GB VM |
| OM12 | The Omarchy shell runs a changed plugin's new code only after a restart (`omarchy-restart-shell` or a new login): its watcher and `omarchy-shell shell reloadPlugins` rebuild the plugin, but from the code it compiled at its start (`Qt.clearComponentCache` doesn't drop it). Seen on 4.0 and on 4.6.1, although 4.6.1's code says "Rebuilds every plugin from fresh code". Until then an updated Sokki's bar plugin ran the old version, e.g. notifications without Sokki's name | VM 11 and 12 Dec: a trace line in the plugin's `Component.onCompleted` came back old after an edit and after `reloadPlugins`, new after a shell restart | worked around 12 Dec: `sokki update` and the `omarchy update` hook run `sokki-omarchy-setup --after-update`, which restarts the shell when the plugin changed (an update the user just asked for; never at the service's own restart). A plugin updated by pacman alone runs its new code from the next login. Worth an Omarchy issue (Robin's OK) |
| OM13 | Sokki speaks English and German on Omarchy; Omarchy itself ships 50 languages. The bar plugin has `i18n/en.json` and `de.json` (39 strings), the service's notifications follow `LANG` between the two, the menu rows are English | `packaging/omarchy/plugin/i18n`, `crates/sokki/src/config.rs` | the plugin strings in the languages the Mac app ships (`src/i18n/locales`), then the service's |
| OM14 | Sokki isn't in Omarchy's Install menu before it is installed: the Install > AI > Desktop > Sokki row comes from Sokki's own setup, and a fresh Omarchy only learns of Sokki from the website | menu extension rows are per user (docs/menu.md) | OM1 (omarchy-pkgs), then an Omarchy PR for the Install and dictation rows |
| OM15 | Fixed 12 Dec: `omarchy update` asked for the password a second time at Sokki's step, and install.sh asked twice on a fresh install: `makepkg -si` runs `sudo -k pacman`, which ignores the password sudo already has | VM 12 Dec (Omarchy 4.6.1, makepkg 7.1.0) | Sokki only builds with `makepkg` (`-d` only when `pacman -T` finds a dependency missing) and installs with its own `sudo pacman -U` (which also brings the dependencies); `packaging/docker/update-test.sh` step 6 |
| OM16 | Dictation typed with `wtype` stutters under heavy load: one take typed "tttttthe" instead of "the". The likely cause is the compositor's key repeat firing when a key-up arrives late; this is not checked yet. A second take with less load was clean | VM 14 Dec (screen recorder and software rendering at full CPU, made-up TTS dictation) | find the cause (the repeat delay against wtype's key timing); if it is key repeat, use paste mode (`output.rs` "paste") or a per-key delay on Omarchy |
| OM17 | Fixed 14 Dec: with `--no-llm` the installer still said "Downloading the speech models and the summary model" | VM 14 Dec, install video | the summary model is named only when Ollama is installed. With `--no-llm` and an Ollama that was already there, `sokki models install` still pulls the summary model; nobody has needed otherwise yet |
| OM18 | Every `sokki` command on the aarch64 VM prints onnxruntime's "cpuid_info warning: Unknown CPU vendor". It is harmless, but users see it in the terminal, even in the output of Omarchy's Superwhisper installer (which stops Sokki first) | VM 11–15 Dec | quiet onnxruntime's log level at start; check whether real ARM machines (e.g. Asahi) print it too |
| OM19 | Sokki gives a new Omarchy user no guidance: it is invisible in the bar while idle, the empty panel says only "Record now" and "No notes yet" (nothing on dictation, the notes folder or settings), and the installer's last line names only Super + Ctrl + M. Superwhisper, Omarchy's default dictation, has its own settings window, a tray panel and a history | VM 15 Dec, next to Superwhisper 1.4.1 (`docs/research/omarchy-ready-2026-12.md`) | plan "Proven, Better, New" (copy what works in Superwhisper first) on the canvas "Sokki auf Omarchy", page offen-superwhisper; Robin approves. The four designs A–D were dropped 15 Dec |
| OM20 | No way to open the notes folder from the bar or the menu: the panel opens single notes (`sokki open ID`), the folder only from a file manager | VM 15 Dec | part of OM19 (plan, Proven 3: a tray panel like Superwhisper's, with the folder) |
| OM21 | Sokki's settings on Omarchy are only `sokki.toml` in Neovim; on its first open LazyVim fills the screen with its own install messages (not Sokki's, but users see them first) | VM 15 Dec, Setup › Config › Sokki | part of OM19 (plan, Proven 4: a settings window with tabs) |
| OM22 | Fixed 15 Dec: in `sokki` help, the `sokki transcribe` line started two spaces short on every platform (a `"\` continuation ate its indent) | VM 15 Dec | `PLATFORM_HELP` starts without the continuation; unit test `help_commands_line_up` |
| OM23 | `sokki` help on Linux lists "add-person (macOS)" and puts the coach and prompt commands above everyday ones (30 lines) | VM 15 Dec | part of OM19: shorter help with the everyday commands first |
| OM24 | Fixed 15 Dec: switching dictation to Sokki (`sokki-omarchy-setup --dictation`, also run by the installer) printed the previous engine's status, from Superwhisper a long JSON line | VM 15 Dec, switching back from Superwhisper | `omarchy-dictation-use`'s output is silenced, errors still show; test `packaging/docker/setup-test.sh` step 6 |
| OM25 | Fixed 15 Dec: the notification "Sokki Dictation Ready" showed the hint as its headline and no title: `omarchy-notification-send -g` takes a glyph, and without one it took the title | VM 15 Dec | the installer passes the microphone glyph, as Omarchy's own installers do; test `packaging/docker/setup-test.sh` step 7 |
| OM26 | Dictation on Omarchy is slow: 10.6 s from stop until the text was typed (VM, 4 GB, 14 Dec). Superwhisper, Omarchy's default, pastes its text 1.0–1.2 s after stop (its cloud, 15 Dec) | VM 14 and 15 Dec, made-up TTS dictations, not the same recording | measure both on the same recording, offline and cloud; then the plan's first step (paste instead of typing) |

## Planned

- **D1** LLM correction pass over the transcript (context window + glossary), measured against truth. Built, then removed on 2026-11-20 (R17).
- **D2** Live pipeline during the recording: utterance-wise ASR and correction, so the note is ready right after the call.

## Meetings that start by themselves (2026-11-26, `meeting/auto.rs`, on by default once Sokki knows your voice: `settings.rs` `auto_start_enabled`)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| AM1 | The microphone stays open while auto start is on | macOS shows the orange dot all the time | none planned; it's the price of listening, said in the setting's doc |
| AM2 | The user's own voice in a video (their own recording, a talk they gave) could start a meeting | not seen yet; the test only had strangers' voices | compare system output with the mic, if a real case shows up |
| AM3 | The user's own voice may be known from one stored sample only | Robin's Mac: one sample; untested how well 3 s pieces from the built-in mic match it | read "best similarity" in sokki.log; add the user's voice from each meeting if it misses |
| AM4 | Music counts as speech for the voice detector | synthesised music: 28–30 s of 30 s "speech" | harmless while the known-voice check holds; noted in the research doc |
| AM5 | First real start was a recording the user didn't want | 2026-11-26 12:01 UTC: own voice + one unknown person in the room, similarity 0.64; the user turned auto start off after 11.8 s | open: reason not known yet; auto start is off on that Mac |
| AM6 | Own voice scores low against one stored sample | real voice on the built-in mic 0.64–0.70 (test voices 0.91), unknown speech up to 0.47, bar 0.5 | open: more samples of the user's voice would widen the gap |
| AM7 | The pill's timer starts at 0:00 when an auto meeting shows, though the recording already holds the minute before | by design of listening in (2026-11-26) | open: the pill could start at the kept length |
| AM8 | The listener's microphone stalled and auto start was deaf for 10.5 h, checking one frozen 30 s window every ~19 s (19 % of a core while awake) | 2026-11-29 21:32 → 2026-11-30 08:00, 149 identical checks (`docs/research/auto-meeting-2026-11.md`) | fixed on `claude-r/auto-start-stuck-buffer`: reopen after a failure or 10 s without audio, never check a window twice without new audio; not released yet |

## Search index and the `sokki` command line (2026-11-26, `crates/sokki-index`, CLI.md)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| IX1 | The summary's tasks and decisions have no time or quote from the model: their evidence is the turn code finds with the most words in common (`evidence_origin: "match"`), a pointer, not proof | "Angebot der Druckerei prüfen" → the turn "Dann prüfe ich bis Freitag das neue Angebot der Druckerei" (made-up set); an item without two shared words of four letters or more gets none | ask the summary model for `evidence_ts` and a quote and keep only quotes code finds (research: Gemma's extraction is incomplete, never invented); needs a summary eval first |
| IX2 | Keyword search misses another ending and any English question about a German meeting | `memory-search-de`: "reklamieren" doesn't find "reklamiert"; "termination notice" finds nothing (0 of 3) | stemming, or the vector eval (`memory-layer-2026-11.md`) |
| IX3 | Trigram false matches are not measured: the made-up set has 46 turns and few distractors | "rat" also matches "Beratung", "Rathaus" | measure on a real archive in the private eval (50–100 questions) |
| IX4 | Notes written before 26.11.2026 have no `segments.jsonl`: their turns have the note's mm:ss times, the next turn's start as end, and no channel (mic/system) | `sokki index status` counts `turns_with_exact_times` | reprocessing a meeting writes the file (only while its audio is kept) |
| IX5 | A person is a name: "Anna" in one meeting and "Anna Beispiel" in another are two people, and a speaker named only in the transcript (not in a voice profile) counts like one named by hand | `sokki people` lists both | person ids from voice profiles and calendar e-mails |
| IX6 | The dictation's app is the app in front when the history entry is saved, not where the text was pasted; older dictations have none | the test app's dictation (nothing pasted) got "Problem Reporter", a crash dialog that was in front (26.11.) | take the app at the paste, from `paste_tx` |
| IX7 | No Settings screen for `agent_access` | – | dropped 27.11.: Robin wants direct access, so the setting is gone; nothing to design |
| IX8 | On the Mac the API's `models` state always says ready, and `install_models` is refused: the app's Models page manages downloads | `sokki status --json` | report the selected speech model's state |
| IX9 | `sokki ask` on the Mac talks to `meetings.llm_base_url` (Ollama) only, as the old script did: with the built-in model selected it fails unless Ollama runs | `llm_provider: builtin` | start the built-in model for one question through `sokki_engine::llm::open` |
| IX10 | The Linux build of `crates/sokki` after the split into macOS and Linux parts | – | fixed 27.11.: `cargo check --all-targets` and `cargo test` in the Arch box (`packaging/docker`, aarch64) without a warning; Omarchy VM: see OM7 |
| IX11 | No item changes over time (`valid_from`/`invalid_at`): a task closed in a later meeting stays open in the index until the note's checkbox is ticked | – | as in the research, once a real case needs it |
| IX12 | Hooks needed `agent_access` on to read through `sokki` | – | fixed 27.11.: no gate, a hook reads everything through `sokki` (its `scope` still decides what it gets on stdin) |
| IX13 | Quitting by signal (SIGTERM, as the test scripts do) skips `RunEvent::Exit`, so `sokki.sock` stays as a file; clients then say "not running", and the next start replaces it (tested 26.11.) | – | none needed; a quit from the menu removes it |
| IX14 | Own notes were in the index twice: the typed lines from `notes.md` and again from the note's "Meine Notizen" section | – | fixed 27.11.: with a `notes.md`, the note's section adds only Sokki's additions |
| IX15 | `source_people` is keyed by `sources.id` (`m:<id>`), every view by the plain meeting id, so a join on `meetings.id` found no speakers | an agent counted 0 speakers in every meeting (29.11.) | fixed 29.11.: view `meeting_people`, keyed by `meeting_id` |
| IX16 | Mic or call side (`channel`) and `speaker_id` only for meetings since the sidecar (26.11.) | Robin's Mac 29.11.: 6 of 43 meetings, 2,197 of 2,693 turns without a channel; older `speakers.json` hold a track for 11 of 104 speakers (224 turns) | none planned: grows with every new meeting |
| IX17 | Dictations in the index lack language and mostly the cleaned text | Robin's Mac 29.11.: language 0 of 39, cleaned 1 of 39 (Müsli on); target app 0 of 39, but none was dictated since it exists | open: check whether the model reports a language and whether Müsli's output reaches `post_processed_text` |
| IX18 | `invitees.json` was written empty when no event was found (22 of 31 on Robin's Mac, 29.11.), and an empty file stopped Sokki from ever looking the event up again | the Sprecher page proposed no guests for those meetings | fixed 29.11.: an empty list counts as unknown; the event is looked up again and kept as `event.json` |
| IX19 | Older meetings are named by voice with today's profiles at the processing threshold (0.6); 7 of the 30 matches on Robin's Mac scored 0.61–0.66, close to it | dry run 29.11.: 57 "Speaker N", 30 matched a known voice in 23 meetings; 2 meetings had two placeholders matching the same person (one voice split in two, as processing would name them) | open: check the named meetings once; a wrong name is changed in the speaker card, and every file as it was before is in `backups/speaker-names-*` |
| IX20 | Due dates only for the kinds of phrase real tasks used (weekday after bis/am/by/on, heute/today, morgen/tomorrow, diese Woche/this week, written dates) | Robin's 58 tasks, 29.11.: 11 got a date, all right, no false one; "nächste Woche", "Ende des Monats" are not read (no real case yet) | add a phrase once a real task has it |
| IX21 | The search page's Verlauf (thread) shows first mention, mentions, decisions and tasks, but not who proposed or objected: that needs a model to read the turns | design C showed "Vorschlag" and "Einwand"; the built page has neither (30.11.) | a cited-only answer from the local model (the later "Fragen"), roles only where it quotes the turn |
| IX22 | The search page lists the best 50 passages; the count says how many there are, with no way to see the rest | "120 Stellen, die besten 50 hier" | narrow with the filters; paging once a real search needs it |
| IX23 | A search before the app's first index sync (a fresh install) finds nothing until the sync is done | – | the page could say "Sokki liest deine Meetings noch ein" while the index is empty |
| IX24 | The test `sqlite_cli` (macOS `sqlite3` reading while another connection writes) fails about 1 run in 4 | 30.11.: 1 of 6 runs failed on the commit before the coach as well (line 88, a read during the writes) | make the reader retry on SQLITE_BUSY, or loosen the check |
| IX25 | Asking about meetings: found by words alone, the answering line is missing for about a third of answerable questions | ask eval 30.11.: R@10 65 % with keywords; search by meaning (EmbeddingGemma, 6ae4cefe) 90 % (`docs/research/ask-meetings-eval-2026-11.md`); before its model is downloaded or loaded, the search is still by words | an LLM-written context sentence per window (+9 points with Claude; Gemma measured next) |
| IX26 | Short recordings (1–2 min scraps, mic tests) get summaries with invented decisions and tasks, and they show up in search and answers | ask eval 30.11.: 4 of 4 scraps on one day had made-up points | no summary under a minimum of speech; mark tests as such |
| IX27 | One name in many spellings across meetings (a product name in 6, a competitor in 7), so searching for it misses meetings | ask eval 30.11. | the Wörterbuch's words as hints for transcription; search the known spellings together |

## MCP server (2026-12-05, `sokki mcp`, `docs/research/mcp-server-2026-12.md`)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| MC1 | Not tried: a question typed into the Claude app or the ChatGPT app, and Cursor (not installed) | both apps start `sokki mcp` after connecting (5.12., real settings); Claude Code and Codex call it | ask one question in each app; Cursor on a Mac that has it |
| MC2 | Claude Desktop reads its settings at start and has rewritten them in reported cases, dropping `mcpServers` ([claude-code#32345](https://github.com/anthropics/claude-code/issues/32345), [#37286](https://github.com/anthropics/claude-code/issues/37286); mostly Windows) | connected while Claude is open: `sokki mcp status` may later say not connected. Not seen on 5.12. (app 18.35363.2 rewrote the file at its restart and kept the entry; one run) | quit Claude before connecting if it happens once; the setup screen shows the state as it is in the file |
| MC3 | Not tried with macOS refusing the program that started `sokki mcp` the notes folder (tested with file permissions only) | macOS may ask "… would like to access files in your Documents folder" in the AI program's name; refused, answers come from the index as the app last wrote it | try with a fresh program; if the question confuses, let the server read only the index |
| MC4 | Setup offers the AI programs only with Meetings, and only when one found isn't connected; Dictation alone finds the switches in Settings › AI programs | someone who dictates only is never asked | offer it there too if someone misses it |
| MC10 | The Claude app gets Sokki only after it is quit and opened again; setup says "next session" and has no button for it | connected in setup while Claude runs: Claude doesn't see Sokki until reopened. Settings shows "Reopen Claude", for changes made since Sokki started | offer the same button in setup if people miss it |
| MC11 | "Reopen Claude" was not tried on a real Claude app from Sokki (test mode leaves it alone) | quit and reopen worked by hand on 5.12.; Claude may ask before quitting, then Sokki shows a notice after 15 s | try the button once with the installed release |
| MC5 | One run with a real model and a planted instruction is no proof against prompt injection; the server can't change anything, but the client may have tools that can | Claude Sonnet 5.5 flagged the planted sentence and ignored it (1 run) | keep the server read only; say it in the setup screen |
| MC6 | A session that runs while you connect doesn't get Sokki (and keeps it after disconnect) | Claude Code and Codex, SDK, app server and terminal (5.12.); the terminal's `/mcp reconnect sokki` says "not found" | the setup screen says "from the next session"; nothing in Sokki can push it into a running one |
| MC7 | Fixed 5.12.: `connect claude-code` wrote only one account's settings | a Mac with `~/.claude-…` for a second account: that account had no Sokki | – |
| MC8 | A further Claude account kept anywhere else than `~/.claude` or `~/.claude-*` is found only from a terminal that sets its `CLAUDE_CONFIG_DIR` | – | add it once a real case shows up |
| MC9 | Codex asks for resources although the server declares tools only, and logs a warning | Codex app server and ChatGPT app logs, 5.12.; calls work | answer with empty lists, if it ever shows to the person |

## Hooks (2026-11-26, HOOKS.md)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| H1 | Fixed: `own_notes.saved` fires on the Mac, 30 s after the last save (`meeting/own_notes.rs::save`) | – | – |
| H15 | Linux has no `calendar.upcoming` | the daemon reads no calendar | fire it once Linux reads one (the engine side is shared) |
| H2 | Linux has no `meeting.deleted` and no `own_notes.saved` | the Linux service can't delete a meeting and has no own notes | fire both once it has them |
| H3 | Linux dictation ids are times, not history ids | `d:1764194412000` | once Linux keeps a dictation history |
| H4 | `sokki hooks` on the Mac needed the repository's build of `crates/sokki` | – | fixed 27.11.: the app bundles the Rust CLI (`resources/bin/sokki`, `scripts/build-sokki-cli.sh`), `install.sh` links it; `scripts/sokki` runs it |
| H5 | A hook paused for a meeting (SIGSTOP) can lose a network call | a hook halfway through an HTTP request when a recording starts may get a timeout from the server after the meeting | the retry runs it again; if a real case shows up, let a hook opt out of pausing |
| H6 | Gone 27.11.2026: hooks need no approval any more (Robin: free code execution), so nothing is pinned | – | – |
| H7 | `meeting.note_ready` can fire more than once per meeting | after a reprocess; once more when a summary that waited for the model lands | by design (the note changed); hooks dedupe, as the Reminders example does |
| H8 | Not tried for real: whether Reminders shows its window when the example hook starts it | tested only in test mode, which leaves Reminders alone | try it once on a Mac nobody is using; it quits Reminders again if it started it |
| H9 | Hooks have no Settings page yet | the list and the log are CLI-only; the notice names the command | four designs on the canvas first (Robin's rule) |
| H10 | A schedule runs only while Sokki runs | Friday 17:00 with the app closed runs at the next start, once | by design (anacron-like), documented |
| H13 | `dictation.started` and `dictation.done` don't share an id | `d:start:1764400000000`, then `d:42`: the history entry exists only once the text is saved | give `dictation.done` the start's id in `meta` once a hook needs to pair them |
| H14 | Fixed 29.11.: a thrown-away recording fires `meeting.deleted` | tested with a short auto-started meeting (`HOOKS=… scripts/test-auto-meeting.sh`): `meeting.started`, then `meeting.deleted` 130 s later, no `meeting.recorded`; the "stop" in the chat takes the same path (`discard_meeting`) | – |
| H12 | Not tried with a hook that really asks for a grant: what macOS shows when a disclaimed hook first uses the microphone, Accessibility or Apple Events (Reminders) | the 27.11. test checked only, without prompting, that a hook no longer inherits its parent's microphone grant and answers for itself | try it once on a Mac nobody is using |
| H11 | A hook running when Sokki quits keeps running, and runs again at the next start | the run counts as cut off (`recover`), so a slow hook can do its step twice | stop the hook's process group at quit, if a real case shows up |

## Supply chain (2026-11-29)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| SC1 | GitHub Actions are referenced by version tag, not commit SHA | 8 `uses:` lines in `website.yml` and `linux-release.yml` (`actions/checkout@v4`, …); a hijacked tag runs new code (tj-actions, CVE-2025-30066) | pin each to a full commit SHA, let Dependabot bump them (`docs/research/supporter-tiers-2026-11.md`) |

## Calendar (2026-11-30)

- Until 0.2.60 Sokki opened a new EventKit connection on every calendar
  read. Two seconds after launch macOS refused more ("too many connections
  to calaccessd"), and from then on every read was empty: no meeting
  reminder, no guests, until Sokki quit. It was seen only in the system
  log. Fixed with one shared store; sokki.log now says "Calendar
  unreadable: …" and the reminder logs why it is idle.
- Google Calendar read directly (open to everyone since Google approved
  the scope on 2026-12-15): a Workspace admin can block Sokki. Google then shows its own "Access
  blocked" page and never answers Sokki, so the sign-in ends after 5
  minutes as "cancelled".
- Google Calendar reads only the primary calendar of each account, every
  5 minutes. An event added less than 5 minutes before its start can miss
  its reminder.
- Google Calendar: a failed read waits the full 5 minutes before the next
  try. Seen 2026-12-09 in a test app: the first read after launch timed
  out ("Google Calendar unreadable: Gmail: timeout: global"; the error
  text also says "Gmail"), so for 5 minutes Sokki knew no events and a
  reminder due then would have been missed. A relaunch read at once.
- A meeting's `invitees.json` lists the user twice when they are both the
  event's organizer and one of its attendees (seen 2026-12-09 with a
  Google Calendar event: the owner's address appeared twice, `is_me`
  both times).
- The test apps (`scripts/test-dictation.sh`) write meeting notes into the
  real notes folder (`~/Documents/Sokki`), since `notes_dir` defaults to
  it. A test meeting leaves a note there that has to be removed by hand.
- **Fixed 2026-12-01:** reminders and meeting guests came from other
  people's calendars. A colleague's Google calendar the user had added
  syncs to the Mac with the account, and EventKit marks the colleague as
  "me" in its events, so declined/attendee checks can't tell. Real case: two
  reminders at once for two colleagues' meetings the user wasn't invited
  to; earlier recordings were matched to a colleague's meeting at the same
  time. Sokki now reads each calendar's owner and leaves out calendars
  owned by someone else (`meeting_mail::calendar::own_events`,
  `meetings.own_calendars` to pick by hand). Still open: the owner comes
  from EventKit keys Apple doesn't document (`sharedOwnerAddress`,
  `ownerIdentityEmail`, `selfIdentityEmail`); if a macOS drops them, every
  calendar counts again. sokki.log says how many were left out.
- **Fixed 2026-12-15:** a meeting started from a reminder was titled
  "Google Meet, 09:57" and had no guests until its summary. The recording
  began 3 min before the event, and the event lookup matched by time
  overlap only, so it found nothing. The reminder now hands its event to
  the recording (`reminder.rs` `carry_event`: `event.json`, the title as a
  provisional one). Test: `scripts/test-meeting-reminder.sh key_join`.
- With the dictation key on the right ⌥ (`option_right`), pressing ⌥M with
  that ⌥ also starts a dictation for a moment (seen 2026-12-15: 0.3 s, no
  sound, skipped). Nothing is pasted, but the dictation pill may flash.
  Not fixed; the meeting key could swallow the dictation key's press.
- **Fixed 2026-12-16:** a reminder without a call link said "Telefonat ·
  03.12.2026" when the event's notes held a German date ("Verschoben vom
  03.12.2026", since 0.2.159). Phone numbers in events
  (`meeting_mail::reminder::phone_number`) now skip every date or time
  whole and stop before a date no number can be ("03.12.2026",
  "2026-12-03", "03.12.", "14:00").
- Phone numbers in events, still open (no real case yet):
  - A local number without an area code ("555-0100") or without "+"
    ("49 151 …") isn't found.
  - An order or ticket number that starts with 0 and has 7–15 digits
    counts as a phone number.
  - A number whose first block reads as a date or time isn't found: eight
    digits ("01122019 …"), a time range alone or with a block of one or two
    digits after it ("0221-1234", "0221-1234 56"),
    day-month-year ("06-12-34 56 78", "06.12.34 56 78"), and the same
    blocks of eight digits or times followed by more ("01122019 4567").
  - A dotted number that ends in a day-and-month block plus a full stop
    is cut there ("089 1234 12.11." gives "089 1234"; "089 12.11." is
    lost). On purpose: so "0171 2345678 / 03.12." gives the number without
    the date.
  - Opening hours right before a number run into it ("Mo-Fr 0900-1700 030
    1234567" is lost: 18 digits), and so does a number that starts with a
    dotted time ("12.30 4567890").
  - A number with a long extension or PIN past 15 digits is lost, also in
    a `tel:` link ("tel:+49 30 1234567 12345678").
  - A number followed, with only a space or slash between, by a dotted
    time or a short date takes it in ("0171 2345678 09.30"), or past 15
    digits is lost ("… 3.12.26").
  - A short block that starts with 0 runs into the number after it
    ("Raum 0.12 030 1234567" gives "0.12 030 1234567"); older than this
    fix.
  - "TEL:" in capitals isn't read as a link (the number after it is still
    found).
  - Two numbers in one field run into one and are lost past 15 digits
    ("0171 2345678 / 030 1234567"); older than this fix.
- A reminder closed with X comes back after Sokki restarts (the closed set
  is only in memory). Seen 2026-12-01 after an update restart.
- A test app with a new bundle id can put a Keychain password dialog on the
  screen: with the installed app's settings copied, opening Settings in the
  test app reads a real Keychain item whose access list doesn't name it
  (Sokki keeps only the Google tokens there). Seen 2026-12-05 11:10
  with `TEST_ID=org.sokki.test.focus scripts/test-meeting-reminder.sh`, case
  `settings`; the dialog stayed up after the app quit. Test mode should not
  read the real items. Not fixed; run that script only as "Sokki Test" or
  "Sokki Test Reminder" until then.

## Popups and focus (2026-12-05, `docs/research/floating-window-focus-2026-12.md`)

- **Fixed 2026-12-05:** a click on a meeting row or a pill (also its X)
  made Sokki the active app, and its main window came forward once the row
  was gone (Robin: "wenn ein Meeting aufpoppt, ich das x klicke … dann ist
  sokki danach offen"). Every floating window is now a non-activating panel
  (`floating.rs`). Needs a private AppKit call (`_setPreventsActivation:`);
  sokki.log warns if a macOS update drops it.
- Not yet seen with a real click: the night run clicks the X and the stop
  button (`scripts/night/test-popup-focus.sh`) and checks that a click on
  the recording pill's body still opens Sokki (`test-pill-click.sh`). The
  gear's way into Settings uses the same call and has no test of its own.
- Seen only with the screen locked: right after a start the dictation pill's
  tag didn't arrive within 30 s (the log warns "the tag didn't stick"). It is
  set again at every show. A warning like that with the screen in use would
  be a real failure.
- **Fixed 2026-12-05:** every update and release install left the main window
  on screen. It now comes back as it was. The first update to that version
  still opens it once.

## Language model through the person's CLI (`claude_cli`, `codex_cli`, 2026-11-30)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| L1 | Anthropic's terms are a grey zone for a third-party app starting the person's own Claude Code on a Pro/Max login | Consumer Terms ban "automated or non-human means" unless explicitly permitted; Claude Code's legal page bars developers from routing requests "through Free, Pro, Max … plan credentials on behalf of their users", but doesn't stop an end user running the unmodified binary with their own subscription | keep it an explicit opt-in per person, no Sokki login screen, never touch `~/.claude` tokens; ask Anthropic before advertising it (docs/research/cli-llm-provider-2026-11.md) |
| L2 | **Mostly fixed 2026-12-02:** the usage-limit text was undocumented and every job ran into a full subscription again | now: Claude's `rate_limit_event` (`status: rejected`, `resetsAt`) and the texts both CLIs print today (source-read, `docs/research/cli-subscription-limits-2026-12.md`); the CLI rests until the reset (`cli_llm::limited_until`), jobs go straight to Gemma, one notice with the reset time. First real limit captured 11 Dec 2026 (weekly, `rate_limit_event` `rejected` + "You've hit your weekly limit · resets 7am (Europe/Berlin)"; read right, `docs/research/claude-two-subscriptions-2026-12.md`). Still open: the rest is in memory, so after a restart the first job asks once more; a zone in parentheses ("resets 6pm (Asia/Bangkok)") is read as the Mac's own zone; "try again later" (Codex Free, promo texts) names no time, so the CLI rests 30 min (`LIMIT_WAIT`); a weekly limit can end `claude -p` with exit 1 and no stdout (claude-code #103820), then only stderr's words classify it | capture the first real limit's output (log line "usage limit: resting until") and add it as a test |
| L6 | **Decided 2026-12-02 (Robin: "passt wie von dir vorgeschlagen"):** with two subscriptions signed in, a full one falls back to Gemma, not to the other CLI | Claude's limit hit while Codex is signed in | none: the other CLI would send the transcript to a second vendor the person never picked for it |
| L3 | A signed-out `codex exec` retries five times before failing (~10 s) | 401 "Missing bearer" ×5 | Sokki checks `codex login status` first (the status check) but the job itself doesn't; add the check before each job if it shows up in real use |
| L4 | Per-task choice (summaries vs. answers vs. analyses) isn't built: one provider writes everything that uses `llm::run_job` | design C was dropped for now | build when "ask" or analytics ship and someone wants them apart |
| L5 | Dictation cleanup can't use a CLI | 3–6 s per short dictation (Haiku, Codex low) against < 1 s on the Mac | stays on the Mac by design |
| L7 | Free ChatGPT (Codex, GPT-6 Luna) writes notes of 3.7 of 5, below the 4.5 goal; Claude Sonnet 5.5 through Claude Code reaches 4.9, but Claude Code needs Claude Pro or more (Free has none) | 7 real calls, blind judges, 3 Dec 2026: Luna 0.79 R16 errors per note (mostly the wrong owner), 1.4 left out; Sonnet 0 and 0.1 | Re-measured 10 Dec 2026 (`summary-quality-2026-12.md`): Luna 3.75 of 5 on 8 real calls, 0.9 mix-ups; more reasoning (4.5 vs 4.0 made-up) and a readability prompt (same score, reads better, leaves more out) don't close the gap; gpt-6.1-terra/6.2-sol refuse a ChatGPT sign-in; `docs/research/notes-paths-2026-12.md` |
| L8 | Codex Free's usage limit isn't published; when it's used up Gemma writes, but on Macs too small for Gemma the summary then fails | reports range from weekly to monthly limits | capture the first real limit text; on small Macs say plainly that notes wait for the reset |
| L9 | The scores in the app (`notePaths.tsx` `NOTE_SCORES`) are fixed numbers from one measurement; a new model version (Codex's default moves) can make them wrong | GPT-6 Luna is Codex's default on 3 Dec 2026 | re-measure on each model change; the label names the model Codex used when measured |
| L10 | "Dein Abo" on GPT-5.6 Terra and GPT-6 Luna means "signed in to ChatGPT": `codex login status` doesn't say which plan, so a Free account sees "Dein Abo" on Terra, which needs Plus | Codex signed in with ChatGPT Free | read the plan once Codex reports it; until then a Terra job on Free fails and Gemma writes |
| L12 | **Built 2026-12-11:** several Claude subscriptions on one Mac. Sokki asks `~/.claude` first, then T3 Code's Claude instances, `CLAUDE_CONFIG_DIR` and `meetings.cli_claude_config_dirs`; a login at its limit hands the job on, Gemma only when all are. Open: the order is fixed (default first, no way to change it); a login that signs out between two looks at Models › Sprachmodell (and app starts) costs one extra `claude` start per job; Codex's second accounts (`CODEX_HOME`) aren't looked for | 11 Dec 2026: Sokki, started from an agent session on the second subscription, inherited `CLAUDE_CONFIG_DIR` and wrote only with that full one, while `~/.claude` had 73 % of its week left | order setting (design C) and Codex accounts once someone needs them; start Sokki with a clean environment (`env -u CLAUDE_CONFIG_DIR open -a Sokki`), other variables leak the same way (`docs/research/claude-two-subscriptions-2026-12.md`) |
| L11 | An edited summary prompt applies to meetings read in one pass; long meetings that Gemma reads in parts keep Sokki's prompts for the parts and the merge | a 70-minute meeting with Gemma | give the merge step the person's prompt too once someone edits theirs and misses it |

## Word judge (2026-11-30, `word_judge.rs`, `docs/research/llm-word-judge-2026-11.md`)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| WJ1 | Haiku harms real words: 7 of 198 (3.5 %) on Robin's typing, German chat short forms and rare words | made-up kind: "ieine" (irgendeine) → "eine" | the judge uses the person's model setting; with Claude Code, Sonnet or Opus (0.5 %). Warn when `cli_model` is Haiku, or give the judge its own model, if Haiku users show up |
| WJ2 | The built-in Gemma can't judge: on 141 of Robin's labelled words it harmed 15 of 58 real words and added 7 of 83 typos as words (1 Dec 2026), so the judge stays off with a model on the Mac and without a CLI or cloud model nothing is learned | "iwas" → "etwas" (made-up kind: a chat short form made standard) | a better local model or prompt, measured with `scripts/word-judge/gemma.sh`; then `JUDGE_ON_DEVICE` on |
| WJ3 | The phone sends its words only when the keyboard opens, the paired Mac is reachable and the dictation model is downloaded (`SokkiVoice.prepare` returns before the link without it) | a phone without the speech model never asks | open the link for the judge without the speech model |
| WJ4 | An Undo on the Mac reaches the phone only partly: typo fixes are replaced with the Mac's list on the next call, but a personal word stays on the phone (`Typos.learn` only adds) | | send removed words in `WordRules` and forget them on the phone |
| WJ5 | A word typed once is judged and learned at once; nothing asks. A wrong rule shows on the pill right after the check (5 s, Undo) and in the Wörterbuch's list; the pill doesn't show while a dictation runs, and a check that learned several shows only a count | a nickname spelled on purpose became the common name (1 of 198 with Sonnet and Opus) | watch `word_judge.jsonl` undos after a week |
| WJ7 | The phone shows nothing when the Mac's rules arrive; a wrong rule shows only in the Mac's Wörterbuch list | | a line in the keyboard's suggestion strip ("gelernt: morgen ↶") after a sync that brought new rules |
| WJ6 | Not tested with real typing yet (needs a keyboard): the queue after `Outcome::Typed`, the pause, a fix written out afterwards in a real app; the phone keyboard and the link on a real phone | | night run against a test app; Robin's phone |

## Coach (2026-11-30, MEETINGS.md "Coach")

| # | Problem | Example | Fix idea |
|---|---|---|---|
| CO2 | The coach's pages are not on Linux: `sokki daemon` refuses `coach profile` | `sokki coach profile` → "the coach is not on Linux yet" | write the pages with `sokki_engine::profile` from `crates/sokki` |
| CO8 | With a CLI model the profile reads only the newest meetings that fit 128k tokens: on the user's Mac 13 of 20 (first real run, 2 Dec 2026, 0.2.100; 23 quotes, 0 made up). Sonnet and Opus take more, but `llm.rs` sets 128,000 for every CLI | the meta line says "Aus 13 Meetings" | raise the CLI's `context_tokens` for models that have more, or read in parts |
| CO9 | The built-in Gemma's 16k context holds only 1–3 meetings, so its profile reads far fewer than 20 (logged as "left out for the context") | the profile's meta line says "Aus 2 Meetings" | read in parts and merge, or say on the page that a cloud/CLI model reads more |
| CO10 | Vocabulary counts lowercased word forms, not lemmas ("mache", "macht" are two types), so types and Chao1 are higher than the research's lemma numbers; misrecognitions and names other than the speakers' count as rare | – | compare a person only with the others in the same meetings (what the page does); a lemmatizer if the numbers need to match the research |
| CO11 | Only "Du" has a profile; profiles of people from the meetings (design A, board 2 "Jonas") are not built | – | the same job with a person prompt; privacy line "Nur für dich … X sieht es nicht" |
| CO12 | The profile's HTML is free: a model can lay it out badly (too wide, low contrast, a library that doesn't load offline). It can't reach the app, but it can look poor | – | the prompt's "So sieht es aus wie Sokki" section; tighten it if real profiles look off |
| CO13 | The profile's page may run scripts, and since 3 Dec 2026 nothing it holds may leave the Mac (release manager). A Content-Security-Policy in front of the model's HTML allows scripts, styles and fonts only from cdn.jsdelivr.net, cdnjs, unpkg and Google Fonts, and no requests, images, frames or forms anywhere else; the app's `frame-src 'none'` stops the frame from navigating; no popups. Left: (1) WebKit makes a DNS lookup for `<link rel="preconnect">` to any host even under the CSP (seen in Playwright WebKit: "Failed to preconnect … hostname could not be found"). Since 3 Dec such hints (`preconnect`, `dns-prefetch`, `prerender`, `preload`, `prefetch`, `modulepreload`) are removed before storing and before showing, a script can't give a link such a `rel` (setter, `setAttribute`, `relList` blocked in the frame), and an observer removes any that still appear; only HTML a script parses from a string (`innerHTML` and the like) still gets one lookup per link out before it is removed: a slow channel, accepted (release manager, 3 Dec 2026). (2) The URL of a script from the three CDNs reaches the CDN (not the attacker). (3) In Chromium (Linux) a blocked navigation replaces the profile with an error page (nothing leaves; the profile is gone until the page is reopened). | – | (1) accepted; (3) none needed |
| CO14 | The pages' "read more" links and Claude/ChatGPT chips (6 Dec 2026). (1) A script in a hijacked page can trigger a link or chip without a click (the app can't see a click inside the sandboxed frame), at most one every 2 s; Rust opens only links and questions the stored page holds, so it can't send text a script read from the page, only what the model wrote. (2) Nobody checks a question's content: the prompt forbids other people's names, quotes and company names, but a model can break that, and a click sends the question to Anthropic or OpenAI under the person's own account. (3) `chatgpt.com/?q=` is not documented by OpenAI: signed in it fills the box, signed out it sends the question at once (docs/research/coach-2026-11.md, "Two pages"). (4) Without Claude Desktop the chip opens claude.ai/new?q= in the browser. | – | (2) refuse a question with a name from the person's meetings, once a real page has one |
| CO15 | The numbers behind "Gleichklang" and "Chronotyp" (`sokki_engine::talk`) are rough: the function-word lists are German and English only (other languages get no LSM worth reading); LSM needs 800 words on each side, so people met rarely are left out; hours and weekdays are the meeting's start, not the minute of the question; questions are counted by "?" in the transcript, which depends on the speech model's punctuation | a 30-min meeting from 09:45 counts its questions at 9 | per-language lists, the turn's own time, if Robin asks for more precision |

## Notes space (2026-12-02, MEETINGS.md "The notes space")

| # | Problem | Example | Fix idea |
|---|---|---|---|
| NS1 | Renaming or moving a note doesn't update the `[[links]]` to it in other notes (Obsidian does, when asked) | `[[Planung]]` stays after "Planung" → "Plan"; a click then makes a new empty "Planung" | rewrite links on rename, from the index (stage 2 of the research note) |
| NS2 | No backlinks, no `[[` autocomplete, no tags filter, no images: pictures in a note show as their Markdown text | `![[foto.png]]` shows as text | stage 2 (`docs/research/replace-obsidian-2026-12.md`) |
| NS3 | Tables and embeds show as plain Markdown; only headings, emphasis, lists, checkboxes, quotes, code and links are previewed | a `| a | b |` table stays as typed | a table widget once a real note needs it |
| NS4 | Outside edits show after up to ~0.7 s (polling); an outside edit that lands while the person is typing in the same note is overwritten by the next save | Obsidian and Sokki both open on one note, typing in both | compare with the saved text before writing and ask, if it ever happens for real |
| NS5 | "Aufnahme starten" from a standalone note (0.2.60–0.10.1) is gone: notes in the space don't start meetings | – | a note-to-meeting link once Robin wants one; the meeting's own "Notizen" tab is the place for notes during a call |
| NS6 | The texts are German and English; the other 23 languages show the English texts | – | translate `notesSpace.*` |
| NS7 | Not tested on Robin's real vault yet (on purpose): only made-up folders in tests. Large vaults (thousands of notes) and iCloud Drive folders not measured | – | after the release: open it once, check `Notes space: N notes indexed in X ms` in the log |
| NS8 | Changing `notes_space_dir` from outside (`sokki config`) takes effect the next time the space opens, not while it is open | – | reopen on the settings watcher's change |


## Writing mode (beta, 2026-12-06, `writing.rs`, `docs/research/scribe-mode-2026-12.md`)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| WR1 | Gemma still answers a question on screen with a status nothing backs, despite the rule against it | made-up Slack "Gab es Probleme?", no passage → "Es lief gut." | a check that every claim in the draft has a passage (as the summary's cited quotes), or Claude Code (`writing_beta_claude`) |
| WR2 | Off by default and only through `sokki config writing_beta true`; no switch in Settings, no own pill state ("Schreibt …" shows as the cleanup's working state) | – | settings row and pill once Robin has tried it |
| WR3 | Reads only the app in front: Chrome pages (Gmail) only while visible; no drafts ahead of time, no "answer later" | – | stages 2–3 of the research note |
| WR4 | Real reading of Slack/Mail/Chrome plus the paste is not tested end to end on a real screen yet; the test app reads a made-up screen file | – | Robin's first tries, or a night run |
| WR5 | One rewrite took 6.1 s after the stop where the same case took 1.6 s before | made-up Mail selection, 2nd run | log the model's timings per draft; check whether the model reloaded |

## Night tests with a window (2026-12-04)

| # | Problem | Example | Fix idea |
|---|---|---|---|
| N1 | Night tests that need the front window can't run: the Mac locks 5 min after the display sleeps (display sleep 10 min), so an idle Mac at night is a locked Mac | 4 Dec, 00:30–03:00: the terminal dictation test found the screen locked; no window opened, AppleEvents to Terminal and iTerm2 timed out | the test holds the display awake (`caffeinate -d`) once it sees an unlocked screen; it needs Robin to leave the Mac unlocked when he stops working |
| N2 | The lock check of the night tests read a locked screen as unlocked: `ioreg -n Root` doesn't show `CGSSessionScreenIsLocked` on macOS 26 | 4 Dec: locked screen, check said unlocked | fixed: `scripts/night/screen_locked.swift` (CGSessionCopyCurrentDictionary) in all night tests |
| N3 | An agent may not send AppleEvents to Terminal at night: macOS can't show the "control Terminal" prompt on a locked screen and recorded "denied" for T3 Code → Terminal | 4 Dec 02:32, TCC: T3 Code → com.apple.Terminal = denied | the terminal test opens `.command` files instead (no AppleEvents); other scripts that `tell application "Terminal"` need Robin's OK in Privacy & Security → Automation |
| N4 | Dictating into Terminal.app (and Claude Code in it) put the raw text and the cleaned text into the line: the instant paste ran there, because Terminal's scrollback reads as a text field | 12 Dec night test: 197 + 168 chars in one line, nothing ran | fixed 12 Dec: terminals and code editors are checked before the readable check (`instant_paste::terminal_or_code`). verified 16 Dec (night run 9): Terminal.app gets the cleaned text once, complete, nothing runs; Claude Code takes the same path ("not here", nothing sent), its input box is read in the next run |
| N5 | The terminal night test couldn't drive iTerm2: iTerm2 opened, but the test's `.command` file didn't run | 12 Dec, run 5 | find what iTerm2 shows on first open (a dialog?) on a backstage display; until then iTerm2 is unmeasured |

# Transcription quality: better models, noise, vocabulary (2026-12-10)

**Task (Robin, 10 Dec 2026):** transcription is Sokki's core (dictation and meeting transcripts).
"If we do nothing well but this, it's still a good app. If there's any chance we can make this
quite a bit better: Awesome." Find out how to make it noticeably better: (1) better local models
for German + English on Apple Silicon, (2) finetuning or lighter ways (vocabulary biasing),
(3) noise: is Parakeet bad in loud cafés, and do denoisers help, (4) a light way to check new
models now and then. Builds on F4 in `KNOWN_ISSUES.md` (Whisper vs Parakeet on a real call,
18 Nov), `live-vs-final-2026-11.md`, `phone-dictation-latency-2026-11.md`,
`fix-word-in-meeting-2026-11.md`.

Measured on Robin's M1 Pro (Metal), transcribe-cpp **0.6.0** (Sokki ships 0.4.2), Q8_0 GGUFs from
https://huggingface.co/handy-computer, one clip at a time, no VAD, auto language (Sokki's default).
Set `asr-noise` (`docs/evals.md`), fixed sample `asr-noise-v1`.

## Short version

- **Robin heard right: in café noise Parakeet Ultra falls apart, on German more than English.**
  German FLEURS: 3.3 % word errors clean, 10.0 % at 5 dB café, 38.5 % at 0 dB, 24.4 % at 5 dB
  restaurant. On Robin's own dictations 28 % of the words change at 5 dB café.
- **Cohere Transcribe 2 (2.1B, Apache-2.0, released 7 Dec 2026) is far better in noise and a
  little better clean:** German 2.0 % clean, 4.3 % at 5 dB café, 9.9 % at 0 dB, 7.1 % restaurant;
  the real call 13.5 vs 14.1 % clean and 22.4 vs 29.2 % at 5 dB café; own dictations change half
  as much in noise. Cost: 31× instead of 68× real time (a 30 s dictation 0.5 s instead of 0.25 s,
  3 min 5.7 s instead of 2.7 s, an hour of meeting ~2 min instead of ~1 min), 2.3 GB instead of
  0.7 GB, no vocabulary list. Needs transcribe-cpp 0.6.0.
- **Denoisers before recognition make it worse**, every one, with Parakeet and with Cohere:
  RNNoise, DeepFilterNet (full and limited to 12 dB) and macOS Sound Isolation. Matches the
  literature. Not built.
- **Vocabulary boost for Parakeet** (transcribe-cpp 0.5.0+, Sokki passes its word list already
  when a model supports it): made-up names written right 18 % → 28 %, names in the real call
  15 → 18 found, no change to word errors anywhere else. Comes with the upgrade.
- **Finetuning:** not worth it now. German Parakeet finetunes (primeline, orukeet) don't beat Ultra;
  Cohere 2 gains more than any published finetune; vocabulary is better served by the boost.
- **Other models:** GigaAM multilingual v2 and Qwen3-ASR 1.7B look good on FLEURS but are worse
  than Ultra on the real call and the own dictations; Cohere 2 nano is about Ultra's speed, a bit
  better in noise, a bit worse clean on German. Parakeet v3, primeline and Whisper large-v3 turbo
  are worse than Ultra.
- **Regular check:** `scripts/asr-bench/run.sh MODEL.gguf` + `score.py`, about 3–15 min per model
  (section 6).

## 1. Models: research (sources seen 10 Dec 2026)

- **Open ASR Leaderboard** v1.18.2 (9 Dec 2026), https://huggingface.co/spaces/hf-audio/open_asr_leaderboard
  (tables read from the space; its result datasets are private). English 9-set average WER:
  cohere-transcribe-2.0 4.97 (best open model), cohere-2.0-nano 5.77, Qwen3-ASR-1.7B 6.15,
  parakeet-ultra 6.56, parakeet-tdt-0.6b-v3 7.04, whisper-large-v3-turbo 8.75. German column
  (Common Voice + FLEURS): cohere-2.0 2.03, Voxtral-Small-24B 2.58, thewhisper-large-v3-turbo
  3.02, cohere-2.0-nano 3.42, parakeet-ultra 3.78, Qwen3-1.7B 3.88, parakeet-v3 4.12.
- **parakeet-ultra** (Sokki's default): Moondream's post-training of parakeet-tdt-0.6b-v3, CC-BY-4.0,
  https://huggingface.co/moondream/parakeet-ultra (FLEURS de 4.13 → 3.61, 0 dB 14.45 → 12.08 on
  MUSAN noise, not babble).
- **cohere-transcribe-2.0 / -nano**: https://huggingface.co/CohereLabs/cohere-transcribe-2.0,
  https://cohere.com/blog/transcribe-2. 2.1B / 456M, FastConformer encoder + small decoder,
  14 languages, Apache-2.0, word timestamps, almost no output on silence (HushBench 0.00 %),
  no prompt or vocabulary. Cohere advises passing the language for clips under 3 s.
- **handy-computer GGUF cards** (full FLEURS test, Q8_0, transcribe.cpp, M4 Max) for German:
  cohere-2.0 3.31, gigaam-multilingual-v2 3.87, Qwen3-1.7B 4.25, cohere-nano 4.40,
  parakeet-ultra 4.58, v3 5.24, primeline 5.98 (4.92 with ß=ss), granite-speech-4.1-2b 6.25.
- In transcribe-cpp: everything above runs as GGUF; Cohere 2 needs 0.6.0
  (https://github.com/handy-computer/transcribe.cpp, PR #318), Parakeet vocabulary 0.5.0+ (PR #221).
- Watch list: thewhisper-large-v3-turbo (German 3.02, takes prompts, no GGUF yet),
  fluid-speech-pro (an Ultra finetune, a little better in noise), granite-speech-5.0-2b (keyword
  lists up to 2,000 terms).
- Not measured here, dropped on published numbers (and disk space): Voxtral Mini 3B, granite 4.1
  2B (German 6.25), granite 5.0 470M and canary-qwen (English only), Qwen3-ASR 0.6B (German 6.80),
  canary-1b-v2, Fun-ASR (own licence).

## 2. Measurements

Word error rate (WER, %), lower is better. FLEURS: human transcripts, 40 German and 20 English
sentences (dev split). Call: six passages (~6 min) of a real call (17 Nov 2026) with a hand
reference, mic and system track mixed and cut at fixed times, so the absolute number is higher
than F4's 6.9 % (which used Sokki's own turns); compare models only with each other. Own
dictations (34, German): no reference, so the number is the share of words that noise changes
against the same model's clean output. Normalising: lower case, ß → ss, numbers as words,
punctuation and fillers dropped. RTFx: seconds of audio per second of work, clean set, M1 Pro.

**German (FLEURS)**

| Model | RTFx | clean | café 10 dB | café 5 | café 0 | restaurant 5 | street 5 |
|---|---:|---:|---:|---:|---:|---:|---:|
| parakeet-ultra (today) | 68 | 3.3 | 5.3 | 10.0 | 38.5 | 24.4 | 5.8 |
| **cohere-transcribe-2.0** | 31 | **2.0** | **2.5** | **4.3** | **9.9** | **7.1** | **2.2** |
| cohere-transcribe-2.0-nano | 76 | 4.1 | 5.1 | 9.3 | 29.5 | 20.0 | 5.0 |
| gigaam-multilingual-v2 | 53 | 2.2 | 2.8 | 5.4 | 23.6 | 15.8 | 3.1 |
| Qwen3-ASR-1.7B | 15 | 3.3 | 4.2 | 11.1 | 41.7 | 26.1 | 6.1 |
| parakeet-tdt-0.6b-v3 | 68 | 4.0 | | 12.0 | 51.5 | | |
| parakeet-primeline | 77 | 3.0 | | 11.3 | 39.5 | | |
| whisper-large-v3-turbo | 14 | 4.8 | | 13.5 | 51.2 | | |

**English (FLEURS)**

| Model | clean | café 10 | café 5 | café 0 | restaurant 5 | street 5 |
|---|---:|---:|---:|---:|---:|---:|
| parakeet-ultra | 6.0 | 6.7 | 8.8 | 15.8 | 11.7 | 7.6 |
| cohere-transcribe-2.0 | 4.8 | 4.8 | 5.3 | 9.8 | 7.4 | 4.8 |
| cohere-transcribe-2.0-nano | 6.0 | 5.5 | 6.7 | 12.4 | 13.4 | 6.2 |
| gigaam-multilingual-v2 | 6.4 | 6.7 | 8.4 | 14.1 | 9.3 | 8.1 |
| Qwen3-ASR-1.7B | 5.0 | 5.7 | 6.7 | 13.1 | 8.4 | 6.2 |
| parakeet-tdt-0.6b-v3 | 6.4 | | 10.5 | 20.8 | | |
| parakeet-primeline | 6.4 | | 14.1 | 25.8 | | |
| whisper-large-v3-turbo | 6.0 | | 11.9 | 25.8 | | |

**Real call (hand reference) and own dictations (words changed by noise)**

| Model | call clean | call café 5 | call café 0 | call restaurant 5 | dict café 10 | dict café 5 | dict café 0 | dict restaurant 5 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| parakeet-ultra | 14.1 | 29.2 | 47.5 | 35.8 | 13.3 | 27.8 | 58.4 | 48.1 |
| cohere-transcribe-2.0 | **13.5** | **22.4** | **33.7** | **25.1** | **6.7** | **15.6** | **39.1** | **27.4** |
| cohere-transcribe-2.0-nano | 14.1 | 25.4 | 42.6 | 30.7 | 11.8 | 23.5 | 51.3 | 43.5 |
| gigaam-multilingual-v2 | 15.0 | 27.0 | 47.0 | 34.1 | 17.6 | 30.8 | 62.3 | 57.6 |
| Qwen3-ASR-1.7B | 19.0 | 42.7 | 52.0 | 43.4 | 19.9 | 37.3 | 67.7 | 61.3 |
| parakeet-tdt-0.6b-v3 | 23.6 | 31.6 | 52.2 | | | 36.8 | 72.9 | |
| parakeet-primeline | 14.3 | 30.6 | 47.8 | | | 30.9 | 64.2 | |
| whisper-large-v3-turbo | 15.9 | 34.1 | 52.5 | | | 38.2 | 69.1 | |

Reading it:
- GigaAM and Qwen3 shine on FLEURS but not on the real call or Robin's voice: FLEURS sentences may
  be in their training data. Only Cohere 2 is better on all three sources.
- Street noise barely hurts any model; babble (café, restaurant) does. 0 dB (noise as loud as the
  voice) is a loud café with a laptop mic at arm's length; 5–10 dB a quieter one.

**Speed per dictation (own dictations, clean, M1 Pro):** median of those under 30 s: Ultra
0.24 s, Cohere 2 nano 0.22 s, Cohere 2 0.52 s, GigaAM 0.30 s, Qwen3 1.7B 1.11 s. A 175 s
dictation: Ultra 2.7 s, nano 2.3 s, Cohere 2 5.7 s, Qwen3 12.8 s. Load: Ultra 6.1 s, Cohere 2
1.7 s. Memory: the weights sit on the GPU, about the file size (Ultra 0.74 GB, Cohere 2 2.35 GB,
nano 0.53 GB); CPU-side peak footprint 0.2 GB for each.

## 3. Noise: denoisers before recognition

Peak-normalised to −1 dBFS, 48 kHz, denoiser, back to 16 kHz; `norm` is the normalisation alone.
(Without normalising, DeepFilterNet removed some quiet FLEURS recordings entirely: English clean
48 % WER. A real microphone is louder, so the fair test normalises first.)

| Parakeet Ultra, German FLEURS / call | none (norm) | RNNoise | DeepFilterNet | DeepFilterNet ≤ 12 dB | macOS Sound Isolation |
|---|---:|---:|---:|---:|---:|
| clean | 3.5 / 14.1 | 2.8 / 15.6 | 3.3 / 13.9 | 3.1 / 13.8 | 3.2 / 14.6 |
| café 5 dB | **10.1 / 29.4** | 17.0 / 33.3 | 24.5 / 48.3 | 11.9 / 31.1 | 15.5 / 38.8 |
| café 0 dB | 38.2 / **47.3** | 58.3 / 56.8 | 62.3 / 73.0 | **36.4** / 49.1 | 47.4 / 57.2 |
| restaurant 5 dB | **24.3 / 35.9** | 42.5 / 45.7 | 54.7 / 58.1 | 27.4 / 40.0 | 34.9 / 49.2 |

Cohere 2 nano, café 5 dB German: none 9.3, DeepFilterNet ≤ 12 dB 9.8, Sound Isolation 11.6;
café 0 dB: 28.2 / 28.5 / 42.7. Own dictations show the same order.

Speed of the denoisers (CPU, whole set): RNNoise ~85× real time, DeepFilterNet ~18×, Sound
Isolation ~55×. Literature agrees: generic denoisers hurt end-to-end ASR (MetricGAN+ worse in 40
of 40 cells, https://arxiv.org/html/2512.17562v1; SAM-Audio before Whisper 10.5 → 21.7 %,
https://arxiv.org/html/2603.04710v1; DeepFilterNet worse in https://github.com/esumin/sotto/issues/46).
The one positive lead: a denoised side chain only for the voice detector (VAD), raw audio to the
model (ICAIIT 2025, https://opendata.uni-halle.de/bitstream/1981185920/121165/1/1-1-ICAIIT_2025_13%281%29.pdf).

**Not measured:** Sokki's VAD in noise. The bench gives each clip to the model whole; in the app,
Silero VAD decides what is speech first, and in babble it tends to miss quiet speech
(https://arxiv.org/abs/2610.14607). The app's real café numbers may be somewhat worse than above.

## 4. Vocabulary (biasing) and finetuning

transcribe-cpp 0.5.0+ boosts the caller's word list in Parakeet's greedy decoder (Aho-Corasick
over tokens, bonus 3.0 per token after a term's first, fixed in the library; PR #221,
https://github.com/handy-computer/transcribe.cpp/pull/221). Sokki already passes
`custom_words + meetings.glossary + vocabulary_learned` to any model that reports
`Feature::Vocabulary` (`transcription.rs`, `vocabulary_for_model`), for dictations and meetings
alike; on 0.4.2 Parakeet reports no support (A6), on 0.6.0 it does.

| Parakeet Ultra | made-up names right (`fix-word`, 72) | FLEURS de / en | call |
|---|---:|---:|---:|
| no list | 18 % | 3.3 / 6.0 | 14.1 |
| Robin's list (226 terms) + the 6 names | **28 %** | 3.3 / 6.0 | 14.1 |
| the call's names and terms (18) | | 3.3 / 6.0 | 14.1 (vocabulary terms found 15 → 18) |
| for comparison, no list: Cohere 2 / Cohere 2 nano / Qwen3-ASR 1.7B | 33 % / 22 % / 22 % | | |

So: a modest gain on names, nothing broken. The sound-and-spelling swap and the learned "heard as"
pairs (`fix-word-in-meeting-2026-11.md`: 18 → 72 % after a correction) still do most of the work.
Cohere 2 takes no list, yet writes more of the made-up names right without one (33 %) than
Ultra with the boost (28 %).

Finetuning (sources in the research notes of this task): a full Parakeet 0.6B finetune costs about
one B300 GPU-hour per ~2,000 h of audio (Swiss German 36.2 → 22.0 WER,
https://huggingface.co/Flurin17/parakeet-tdt-0.6b-v3-swiss-german); the data is the cost. German
finetunes of v3 (primeline, orukeet) are worse than Ultra on FLEURS German in the same harness, and
primeline is worse than Ultra here too. No public result shows a domain-vocabulary finetune of
Parakeet with measured term recall. Phrase boosting (NeMo TurboBias, https://arxiv.org/abs/2508.07014:
term F-score 42.5 → 70.4) is the documented path, and transcribe-cpp has it. Robin's own voice: his
dictations would be the data (a few hours), but the gain from switching to Cohere 2 is larger than
anything a small speaker finetune is reported to give. Not pursued.

## 4b. Robin's own recordings, no reference (2026-12-10, afternoon)

Task: Robin asked to see Cohere 2 on his own recordings before deciding. Sample `real-v1`
(private, `$SOKKI_EVALS/asr-noise/private/real-v1/`): 7 meetings from 25 Nov–10 Dec (4 in the room,
mic only; 3 online, mic and system track), 4 passages of 60 s each at 10/35/60/85 % of the
meeting, plus all 51 dictations on the Mac; 91 clips, 73 min, ~10,100 words. Parakeet Ultra ran
with Robin's word list (226 terms, as in 0.2.143), Cohere 2 without (it takes none).

No human reference, so: align both transcripts, cut every spot where they differ (686), and let
three blind judges (Claude, text only, A/B order random, Robin's term list as spelling help) pick
the more likely version and say whether the loser's error changes the meaning.

| | Cohere 2 right | Ultra right | of those, meaning changed: Ultra wrong / Cohere wrong | same (mostly a filler on one side) | both wrong |
|---|---:|---:|---:|---:|---:|
| dictations (51) | 102 | 61 | 52 / 15 | 226 | 4 |
| meetings in the room (16 passages) | 71 | 36 | 24 / 10 | 90 | 10 |
| online meetings (24 passages) | 45 | 22 | 5 / 6 | 17 | 2 |
| **all** | **218** | **119** | **81 / 31** | 333 | 16 |

- Cohere 2 is right in 65 % of the spots that decide, and makes 2.6× fewer meaning-changing
  errors (0.3 vs 0.8 per 100 words). The gain is in dictations and room meetings; online meetings
  are even on serious errors.
- Ultra's typical serious errors: garbled German words and English terms in German speech
  (business, tech, names of places and companies). Cohere 2's: dropped words (9 of 31), names
  that only Ultra's word list knows (4), one invented name.
- Caveat: the judges read text, not audio, and a fluent wrong sentence can look right. The
  human-referenced numbers (section 2) point the same way.
- Word list on Ultra: 25 spots differ with and without it; the list is right in 13, wrong in 3.
- An online meeting's mic track with only faint bleed: Ultra wrote 21 words of garble, Cohere 2
  nothing.
- Speed on this sample: Ultra 60×, Cohere 2 31× real time.

## 5. Recommendation

1. **Upgrade transcribe-cpp to 0.6.0 and the model catalog to `@handy-computer/models` 0.5.0**
   (branch `claude-r/transcription-quality`): turns on the vocabulary boost for Parakeet and lists
   Cohere Transcribe 2 and 2 Nano in Settings. Default unchanged.
2. **Robin decides:** make Cohere Transcribe 2 the default for the pasted text and meetings, keep
   Ultra for the live text while speaking (it re-reads every 0.5 s; Cohere 2 is too slow for that
   on long dictations). Costs a 2.3 GB download and ~0.3 s more per dictation.
3. No denoiser. Later, if café use matters: test VAD thresholds on `asr-noise`, and a denoised
   side chain for VAD only.

### In the app: Cohere 2 as the one model (Sokki Test, 10 Dec 2026)

One of Robin's dictations (121 s) played as the microphone in Sokki Test, live text on,
long-form chunking on (his settings). Sokki decodes each ~15 s chunk once its cut is certain
and keeps that text; only the last chunk is decoded at the stop. The growing chunk is
previewed for the live text, display only.

| | chunks decoded while recording | stop → text | live preview, median / p90 | chunk decode, median |
|---|---:|---:|---:|---:|
| Parakeet Ultra | 9 of 10 | 0.31 s | 0.42 / 0.60 s | 0.32 s |
| Cohere 2 for everything | 9 of 10 | 0.75 s | 0.61 / 0.83 s (max 3.6 s, other jobs on the GPU) | 0.48 s |

So a second model for the live text isn't needed: Cohere 2 alone keeps up, and the live text
of the decoded chunks is what gets pasted. From Robin's logs (9–10 Dec): after the stop a
dictation's draft was pasted at 1.9 s and cleaned at 2.9 s (the transcription part 0.3 s); a
49 min meeting's note took 20.8 s, of which transcription 2.5 s (the rest is decoded during the
call) and the summary 18.1 s. Cohere 2 adds about 0.45 s per dictation and 2–3 s per meeting.

### Decision (Robin, 10 Dec 2026)

"Super, wie du empfiehlst!" Cohere Transcribe 2 becomes the one speech model on strong machines
(Apple Silicon with 16 GB or more, or a GPU with 6 GB or more and 16 GB RAM: `machineClass` in
`src/lib/models/machine.ts`, built by the Windows session), Parakeet Ultra elsewhere. New
installs get it as the pick in setup, with the other model shown as the second choice with its
pros and cons. Existing installs keep their model and get a "Message from Sokki" offering
Cohere 2 with one button that downloads it and switches (`src-tauri/src/model_offer.rs`).
Speech models downloaded through hf-hub are now counted at sokki.org too (file name and repo
only), and the cockpit shows which speech model the Macs with "Share usage" use.

Dropped: Ultra for the live text and Cohere 2 for the pasted text (two models, 3.1 GB of GPU
memory, no gain: Cohere 2 alone keeps up). Switching existing installs automatically (Robin
wants them asked).

## 6. Checking new models now and then

1. Download the GGUF (Q8_0) into `$SOKKI_EVALS/models/asr/` (handy-computer publishes most new
   models within days; their cards list FLEURS numbers).
2. `scripts/asr-bench/run.sh <file>.gguf` (all six conditions; `CONDS="clean cafe-5"` for a quick
   look). It waits for the build slot and for meetings; ~3 min for Parakeet-sized models, ~15 min
   for 2B models. A model newer than Sokki's transcribe-cpp needs the bench's
   `crates/meeting-e2e/Cargo.toml` bumped first.
3. `uv run scripts/asr-bench/score.py` prints every model side by side.
4. Vocabulary: `CONDS=fixword ASR_BENCH_VOCAB=<list> ASR_BENCH_TAG=+vocab scripts/asr-bench/run.sh …`.
5. Before a model becomes a default: `scripts/asr-bench/real-check.sh <today's>.gguf <new>.gguf`
   on the maintainer's own dictations and meetings (`real-v2`, 406 clips, 6.3 h; ~20 min
   transcription through build-slot with `NO_JUDGE=1`, then the judges with `JUDGE_PER_CLIP=3`,
   ~1 h outside it). Rebuild the sample with newer recordings under a new name
   (`make_real_set.py --name real-v3 --until …`); `BASE_STYLE`/`CAND_STYLE`, `BASE_VOCAB`/`CAND_VOCAB` as the app runs them.
   For the meeting pipeline: `crates/meeting-e2e/examples/live_eval` on real meetings (old vs new
   config, "On Robin's own recordings" below).

Without the private part (another machine): `make_set.py` without `--private` builds the public
part; the call and dictation columns then stay empty.

## Sources

Research notes of this task (web, 10 Dec 2026): Open ASR Leaderboard v1.18.2; model cards linked
above; transcribe.cpp releases and PRs #221, #285, #286, #311, #318; DEMAND
https://zenodo.org/records/1227121; FLEURS https://huggingface.co/datasets/google/fleurs;
DeepFilterNet https://github.com/Rikorose/DeepFilterNet; RNNoise models
https://github.com/GregorR/rnnoise-models; AUSoundIsolation
https://developer.apple.com/forums/thread/829792; Silero VAD
https://github.com/snakers4/silero-vad.

## Real meeting: Parakeet Ultra vs Cohere Transcribe 2 (10.12.2026)

Task (Robin, 10.12.): "Kannst du auf der Voice file mal beide Modelle laufen lassen und die Ergebnisse vergleichen?" after he found the transcript of an in-person German meeting (two people, one laptop microphone, 18.7 min) poor.

- The note had used Parakeet Ultra Q8_0 with 242 vocabulary terms. Its transcript was put together from **live** pieces (64 pieces; only 26 s were transcribed after the stop).
- Rerun offline through `crates/meeting-e2e/examples/asr_bench`, on the same 55 clips cut at the meeting's speaker turns (924 s), with no vocabulary and no language hint.

| | Parakeet Ultra | Cohere Transcribe 2 |
|---|---|---|
| Speed (× real time, M-series) | 73× | 31× |
| Words | 1,955 | 2,033 |
| Fillers ("ähm", "mhm") | 1 | 43 |
| Differing words between the two, fillers left out | 10 % | |

- There is no reference transcript, so this has no WER. Reading 5 passages: Cohere got the words Parakeet missed, such as abbreviations, technical words and pronouns ("was du jemandem" for "was dem", "das muss man" for "es muss").
- Cohere keeps fillers. Before it becomes the meeting default, fillers need removing from the transcript.
- Both offline runs read better than the note's live-stitched transcript, which had broken sentence starts and words that don't exist. The live path is a quality problem of its own.

## Why the meeting transcript was poor, and the fix (10.12.2026, evening)

Task (Robin, 10.12.): "Ich fand das Transkript ziemlich schlecht leider!" about the in-person meeting above. Find out why the note's transcript is worse than an offline run, what a second run after the stop costs, remove Cohere's fillers, and decide whether Cohere 2 should be the meeting default on strong Macs.

### Cause: one short turn at a time, not the live pieces

- The app's log for that meeting: 310 turns, **14 from live pieces, 231 transcribed during the call turn by turn, 65 after the stop**. The live pieces were dropped for 293 of 307 turns because a piece holding two voices was never used (`pieces_any_speaker: false`), and `window_s` was off. So nearly every turn (3.6 s on average) went to the model on its own.
- A short turn on its own comes out in the wrong language. Same meeting, offline: turn by turn **8.9 % of all words are English-only** (not in the German word list; the meeting is German with a few English terms) and 4 words in Japanese script with Parakeet Ultra (11 with Cohere 2); in windows across turns **4.7–5.0 %** and none. This is R11 in `KNOWN_ISSUES.md`.
- The earlier note above ("live-stitched transcript", "the live path is a quality problem") had the cause backwards: the offline run that read better had cut the audio into 55 longer clips.

Measured with `crates/meeting-e2e/examples/live_eval` (which replays a recorded meeting through the live pieces) and `raw_transcript` (offline, `MEETING_WINDOW`), M1 Pro, Q8_0 models. Proxy for the meeting without a reference: share of English-only words (HeliBoard `main_de` / `main_en_US` lists).

| Same 18.7-min meeting (no reference) | English-only words | Non-Latin words | Transcription left after the stop |
|---|---|---|---|
| Parakeet Ultra, turn by turn (as the note) | 8.9 % | 4 | (3.8 s in the app, the rest done during the call) |
| Parakeet Ultra, pieces of any speaker + windows (new) | 5.0 % | 0 | 0.15 s |
| Parakeet Ultra, windows over the whole file after the stop | 4.7 % | 0 | 11.1 s |
| Cohere 2 clean, turn by turn | 8.5 % | 11 | |
| Cohere 2 clean, pieces of any speaker + windows (new) | 5.0 % | 0 | 0.35 s |
| Cohere 2 clean, windows over the whole file after the stop | 4.8 % | 1 | 27.1 s |

Call 1402 (22 min, German/English, one mixed track, six passages with a hand reference, `real-calls`):

| WER on the passages | Parakeet Ultra | Cohere 2 verbatim | Cohere 2 clean |
|---|---|---|---|
| Turn by turn | 8.9 % | 7.2 % | 7.0 % |
| Pieces of one speaker only, rest turn by turn (the app until now) | 8.3 % | 6.9 % | 7.0 % |
| Pieces of any speaker + windows (new) | 8.9 % | 7.4 % | 7.3 % |
| Windows of up to 25 s over the whole file | 8.1 % | 7.0 % | 6.6 % |

Synthetic fixtures (`testdata/generate.py`, macOS voices, WER against the script), turn by turn → windows of 25 s: Parakeet Ultra `de_en_mixed` 3.8 → 2.5 % (with Parakeet v3 this was 3.8 → 31.2 %, why windows were off), `phone_speaker` 18.8 → 14.1 %, `de_two` 7.1 → 10.6 % (one word: "Freitaglagung"); Cohere 2 clean 2.5 → 2.5 %, 9.4 → 7.1 %, 7.1 → 7.1 %.

New made-up fixture `de_room` (two German voices at one table, one laptop mic, room echo, short answers like "Ja.", "Stimmt."; 55 s):

| WER | Turn by turn (until now) | New |
|---|---|---|
| Parakeet Ultra | 28.6 % (short answers in Dutch and Russian: "Окей, нашли", "Gelemaal, dat won ik…") | 14.3 % |
| Cohere 2 | 7.5 % ("まあ。", "うん。" for "Ja.", "Stimmt.") | 2.3 % |

### Decision

- **Pieces of any speaker + windows for the rest** (`PipelineConfig` defaults: `pieces_any_speaker: true`, `window_s: Some(25.0)`). It removes the wrong-language lines at no cost after the stop: the live pieces already are windows of 8–25 s cut at pauses.
- Not chosen: windows over the whole file after the stop. 0.5–0.8 points better on call 1402, the same on Robin's meeting, but the note comes later: per 19 min +11 s with Parakeet, +27 s with Cohere 2 (≈ +1.5 min per hour with Cohere). Better next step: transcribe the turn-aligned windows during the call (KNOWN_ISSUES R11).
- A turn cut from a piece or window gets a capital only where it opens a line (another speaker before it) or a sentence; a capital where the same speaker went on read "was du gemacht Hast" once the note joined the two.
- A model without word times gets no windows and no pieces, so its turns are still transcribed during the call one by one (`sokki_engine::live`).

### Fillers

- **Cohere 2 has a clean style built in** (transcribe-cpp `RunOptions::transcript_style`, `TRANSCRIBE_TRANSCRIPT_STYLE_CLEAN`: "fillers, repetitions and false starts are dropped"; its default is verbatim). Sokki now asks for it whenever filler removal is on (the default) and the model supports it, for dictations and meetings. Call 1402: fillers 102 → 9, WER 7.2 → 7.0 %.
- What clean keeps is the hummed "yes" of a listener: "Mm-hmm"/"Mhm" made 25 lines of their own in the meeting (Parakeet writes them too: 33). Added to the language-independent filler list (`audio_toolkit/text.rs`). Still open: both models sometimes write it as "M-A-N." (KNOWN_ISSUES).
- Müsli (the dictation cleanup) already removes fillers; dictation also gets the clean style now.

### Cohere 2 as the meeting default on strong Macs

Yes, keep it (it is the default for new installs on strong Macs since 0.2.146, one model for dictations and meetings). With windows and the clean style it is the best measured option on every set: call 1402 7.3 % vs 8.9 % (new pipeline), `de_room` 2.3 % vs 14.3 %, café noise as above. Its cost in a meeting is during the call (32 s of model time per 19 min, against 14 s for Parakeet); after the stop 0.35 s.

Sources: the measurements above (outputs and scripts in `$SOKKI_EVALS/runs/asr-bench/meeting-windows-2026-12-10/`, private; no transcript text here); transcribe-cpp 0.6.0 `include/transcribe.h` (`transcribe_transcript_style`) and `src/arch/cohere_v2/capabilities.cpp` (word times).

## On Robin's own recordings (11.12.2026)

Task (Robin, 11.12., on the handover above): "Und das hast du auf meinen calls getestet, und auf meinen diktaten? … Unbedingt auf meinen Daten testen!!!! und wir brauchen gute testdatensätze bevor wir neue Modelle publishen!!" Until then the fix had been measured on one of his meetings (proxy only) and one call with a hand reference; the clean style not on his dictations at all.

All runs on the M1 Pro, Q8_0 models, outputs in `$SOKKI_EVALS/runs/asr-bench/robin-data-2026-12-11/` and `…/real-check/` (private). No reference transcripts: where two outputs differ, three blind judges (Claude Opus, text only, A/B order random, Robin's term list as spelling help) pick the likelier version and say whether the worse one changes the meaning; a spot counts when two of three agree (`scripts/asr-bench/blind_judge.py`).

### Clean style on all 51 dictations

Cohere 2 verbatim vs clean, every dictation on the Mac (`real-v1`, 33 min, 5,719 words):

| | verbatim | clean | Parakeet Ultra, for comparison |
|---|---:|---:|---:|
| Fillers (äh, ähm, hm, mhm …) | 171 | 12 | 14 |
| Speed (× real time) | 26 | 27 | 48 |

164 spots differ; 149 of them are fillers only. The other 15 (a false start, a repeated word, "das" → "es"): clean right in 7, verbatim right in 4, same in 4; **clean lost meaning in none**.

### The new meeting pipeline on 9 meetings

Robin's meetings of 3–11 Dec with audio (all ≥ 14 min): 5 at one laptop (mic only, or a near-silent system track), 4 online (3 of them mostly English); 14–49 min, 4.6 h. `live_eval` replays each through the live pieces: **old** = the app until 0.2.149 (pieces holding one voice, every other turn on its own), **new** = pieces of any speaker, the rest in 25 s windows.

| Meeting (minutes, kind) | English-only words, old → new (Cohere 2 / Ultra) | Non-Latin words, old → new (Cohere 2) | Left after the stop, new (Cohere 2 / Ultra) |
|---|---|---|---|
| 07.12. 08:35 (14, room) | 7.3 → 5.2 % / 8.0 → 5.3 % | 4 → 0 | 0.7 / 0.3 s |
| 07.12. 09:58 (38, room) | 6.2 → 3.9 % / 6.5 → 3.8 % | 13 → 0 | 0.5 / 0.3 s |
| 09.12. 16:10 (26, room) | 5.9 → 1.8 % / 7.0 → 2.1 % | 44 → 0 | 0.8 / 0.4 s |
| 10.12. 06:36 (49, room) | 3.0 → 2.2 % / 4.0 → 2.3 % | 12 → 0 | 0.1 / 0.1 s |
| 11.12. 13:17 (24, room, partly English) | 19.5 → 16.2 % / 19.7 → 16.1 % | 8 → 0 | 0.2 / 0.1 s |
| 07.12. 15:58 (33, online, German) | 4.7 → 4.3 % / 4.9 → 4.5 % | 0 → 0 | 0.6 / 0.3 s |
| 3 online, mostly English (17–30) | unchanged (63–70 %, English is right there) | 2 → 0, 3 → 2, 0 → 0 | 0.8–1.4 / 0.4–0.6 s |

Parakeet writes no non-Latin script in any of them. Judged (up to 20 random differing spots per meeting and model, 267 in all; 2,384 of ~64,000 words differ):

| Old vs new | old right | new right | meaning lost: old / new | same |
|---|---:|---:|---:|---:|
| Cohere 2, room | 17 | **41** | 21 / **7** | 42 |
| Cohere 2, online | 6 | 9 | 3 / 3 | 10 |
| Parakeet Ultra, room | 25 | 31 | 14 / 11 | 44 |
| Parakeet Ultra, online | 12 | 13 | 6 / 4 | 15 |

So the fix holds on Robin's meetings: a clear gain with Cohere 2 in the room, a smaller one with Parakeet, even online (separate tracks already gave long pieces there). (`live_eval`'s after-stop time for "old" is not the app's: the app transcribed those turns during the call.)

### Cohere 2 clean against Parakeet Ultra on `real-v1`

The same check as 4b, now with the clean style (Ultra with Robin's word list): `scripts/asr-bench/real-check.sh`.

| | Ultra right | Cohere 2 clean right | meaning lost: Ultra / Cohere 2 | same |
|---|---:|---:|---:|---:|
| dictations (51) | 62 | **109** | 39 / **14** | 67 |
| meetings in the room (16 passages) | 39 | **59** | 25 / **3** | 62 |
| online meetings (24 passages) | 19 | 15 | 7 / 7 | 43 |
| **all** | 120 | **183** | 71 / **24** | 172 |

Same picture as verbatim (4b): Cohere 2 makes about a third of Ultra's meaning-changing errors in dictations and room meetings; online it is even.

### Test data before a new model ships

What exists for checking a model on real speech: FLEURS + noise (public, hand reference), call 1402 (6 min, hand reference), `real-v1` (91 clips of Robin's own, no reference, judged blind), and the 9 meetings above for the meeting pipeline. Since 11.12., `real-check.sh BASE CANDIDATE` runs a candidate against today's model on `real-v1` in ~25 min; step 5 of section 6. Missing: a hand-checked reference on Robin's own voice (dictations and room meetings). Judges read text, so a fluent wrong sentence can pass; only a person listening can write that reference.

## A larger sample of Robin's own recordings: `real-v2` (13.12.2026)

Task (Robin, 13.12., on the note above): "bitte erstell einen größeren Datensatz basierend auf meinen Meetings stand heute + mehr Diktaten. Lass uns die Daten nutzen die ich habe, bitte! Ich will keine Überraschungen mit der Qualität der Transkripte."

**The sample** (`scripts/asr-bench/make_real_set.py --name real-v2 --until 2026-12-13`, private, `$SOKKI_EVALS/asr-noise/private/real-v2/`): every recording on the Mac up to 13 Dec.
- **70 dictations, 44 min:** every one with audio. History recordings (59) and the dictations shared as voice data (12 more, from 18 Nov), each counted once. That is all the dictation audio there is; phone dictations keep no audio on the Mac.
- **334 meeting passages, 5.6 h:** from all 87 meetings with audio (17 Nov–12 Dec, 26 h). 60 s at 10/35/60/85 % of meetings of 10 minutes or more, at 25/75 % of shorter ones (2–10 min). Both tracks where the system track holds sound: 118 passages in the room, 216 online.
- **`meetings.txt`:** the 40 meetings of 10 minutes or more, for replaying whole meetings through the pipeline (`live_eval`).

**Parakeet Ultra (with Robin's word list, what his Mac runs today) vs Cohere 2 clean.** `real-check.sh`, M1 Pro. Blind judges as above, up to 3 random differing spots per clip (968 spots):

| | Ultra right | Cohere 2 right | meaning lost: Ultra / Cohere 2 | same | both wrong |
|---|---:|---:|---:|---:|---:|
| dictations (70) | 22 | **60** | 18 / **4** | 36 | 5 |
| meetings in the room (118 passages) | 59 | **157** | 74 / **11** | 88 | 14 |
| online meetings (216 passages) | 110 | **194** | 76 / **21** | 201 | 13 |
| **all** | 191 | **411** | 168 / **36** | 325 | 32 |

Counts on all words (no judge):

| | words Ultra / Cohere 2 | fillers | non-Latin words | empty clips |
|---|---|---|---|---|
| dictations | 7,245 / 7,302 | 25 / 19 | 0 / 0 | 0 / 1 |
| room | 14,013 / 14,173 | 31 / 49 | 0 / 0 | 8 / 10 |
| online | 22,855 / 22,427 | 292 / 45 | 0 / 0 | 20 / 24 |

Speed on the sample: Ultra 64×, Cohere 2 36× real time.

- On the larger sample, Cohere 2 is right in 68 % of the spots that decide, and makes 4.7× fewer meaning-changing errors than Ultra. Unlike the small sample (4b, 11.12.), online meetings now go to Cohere 2 too: 24 passages there, 216 here.
- **Where Cohere 2 can surprise.** In 3 clips one model writes less than 60 % of the other's words. Twice Cohere 2 writes nothing where Ultra writes a garbled sentence of 20–23 words; both clips are very quiet, peaking at −37 dB, so faint far speech or bleed. Once Cohere 2 writes 48 words of half-sense where Ultra writes 10, on a mic track at −43 dB mean. Cohere 2 also leaves a few more clips empty (35 vs 28 in all). That is how it treats very faint sound, which makes it the model to watch for lost quiet speech.
- The judges read text only, as before; a hand-checked reference on Robin's voice is still missing.

Outputs: `$SOKKI_EVALS/runs/asr-bench/real-check/real-v2/` (private).

**The new meeting pipeline on all 40 meetings of 10 minutes or more** (`real-v2/meetings.txt`, 17 Nov–12 Dec, 23.7 h; 15 in the room, 25 online). Replayed with `live_eval` as above: old (until 0.2.149) vs new (pieces of any speaker + windows), both models. 79 runs; the 80th first stopped on a Cohere 2 loop (below) and is in the after-stop times only.

| | German meetings: English-only words, old → new | meetings better / worse (±0.2 points) | non-Latin words, old → new | left after the stop, new: mean / max |
|---|---|---|---|---|
| Cohere 2, room (15) | 6.6 → 4.3 % | 13 / 0 | 167 → 0 | 0.6 / 1.1 s |
| Parakeet Ultra, room (15) | 7.2 → 4.4 % | 13 / 0 | 4 → 0 | 0.3 / 0.6 s |
| Cohere 2, online (24) | 3.3 → 3.2 % | 1 / 0 | 80 → 2 | 0.9 / 1.4 s |
| Parakeet Ultra, online (25) | 3.9 → 3.6 % | 6 / 0 | 8 → 0 | 0.5 / 0.8 s |

Blind judges, old vs new, up to 8 random differing spots per meeting and model (582 spots):

| | old right | new right | meaning lost: old / new | same |
|---|---:|---:|---:|---:|
| Cohere 2, room | 22 | **43** | 23 / **9** | 47 |
| Parakeet Ultra, room | 26 | **48** | 17 / **10** | 32 |
| Cohere 2, online | 41 | **66** | 24 / **14** | 46 |
| Parakeet Ultra, online | 51 | **62** | 17 / 17 | 62 |
| **all** | 140 | **219** | 81 / **50** | 187 |

No meeting got worse on the language proxy. The judges prefer the new transcript in every group. The gain is smallest with Parakeet online, where the speakers sit on separate tracks and the pieces were long before.

**A Cohere 2 loop, caught.** In one 42-minute meeting (27 Nov), Cohere 2 repeated one word on a 25 s live piece until its 512-token cap, and the run returned an error. The app leaves such a piece out during the call (`sokki_engine::live`) and transcribes its turns after the stop, in a window or turn by turn. Replayed that way (`live_eval` now does the same): the turns got their text, there is no repeated word in the transcript (longest run of one word: 5), and 0.4 s were left after the stop. The cost is the wasted decode during the call. KNOWN_ISSUES R20.

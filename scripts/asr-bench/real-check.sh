#!/usr/bin/env bash
# A new speech model on the maintainer's own recordings, before it becomes a
# default: the candidate against today's model on a private sample of the
# maintainer's recordings (default `real-v2`: every dictation and passages of
# every meeting up to 13 Dec 2026, built by make_real_set.py; no reference),
# judged blind where the two differ (scripts/asr-bench/blind_judge.py).
#
#   scripts/asr-bench/real-check.sh BASE.gguf CANDIDATE.gguf
#   BASE_STYLE=verbatim CAND_STYLE=clean   transcript style (Cohere Transcribe 2)
#   BASE_VOCAB=$SOKKI_EVALS/asr-noise/private/vocab-robin.txt   word list (Parakeet)
#   SAMPLE=real-v1                 the smaller first sample (91 clips)
#   JUDGE_PER_CLIP=3               judge at most that many spots per clip
#   NO_JUDGE=1                     transcribe only (judge later, outside build-slot)
#
# Output: $SOKKI_EVALS/runs/asr-bench/real-check/<base>__<candidate>/ (private).
# Prints counts only. Heavy: run it through build-slot. Results go into
# docs/research/ (numbers only), see transcription-quality-2026-12.md §6.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
EVALS="${SOKKI_EVALS:-$HOME/sokki-evals}"
SAMPLE="${SAMPLE:-real-v2}"
MAN="$EVALS/asr-noise/private/$SAMPLE/manifest.jsonl"
[ "$SAMPLE" = real-v1 ] && MAN="$EVALS/asr-noise/private/real-v1/manifest-real.jsonl"
BIN="$ROOT/crates/meeting-e2e/target/release/examples/asr_bench"
[ -f "$MAN" ] || { echo "no private sample at $MAN (maintainer's Mac only)" >&2; exit 1; }
model() { [[ "$1" == */* ]] && echo "$1" || echo "$EVALS/models/asr/$1"; }
BASE="$(model "$1")"; CAND="$(model "$2")"
tag() { basename "$1" .gguf; }
B="$(tag "$BASE")${BASE_STYLE:+-$BASE_STYLE}${BASE_VOCAB:+-vocab}"
C="$(tag "$CAND")${CAND_STYLE:+-$CAND_STYLE}${CAND_VOCAB:+-vocab}"
OUT="$EVALS/runs/asr-bench/real-check/$SAMPLE/${B}__${C}"
mkdir -p "$OUT"
if [ ! -x "$BIN" ]; then
  export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"
  (cd "$ROOT/crates/meeting-e2e" && cargo build --release --example asr_bench)
fi
[ -s "$OUT/base.jsonl" ] || MEETING_ASR_STYLE="${BASE_STYLE:-}" ASR_BENCH_VOCAB="${BASE_VOCAB:-}" "$BIN" "$BASE" "$MAN" "$OUT/base.jsonl"
[ -s "$OUT/cand.jsonl" ] || MEETING_ASR_STYLE="${CAND_STYLE:-}" ASR_BENCH_VOCAB="${CAND_VOCAB:-}" "$BIN" "$CAND" "$MAN" "$OUT/cand.jsonl"
echo "A = $B, B = $C ($OUT)"
[ -n "${NO_JUDGE:-}" ] && exit 0
python3 "$ROOT/scripts/asr-bench/blind_judge.py" --per-clip "${JUDGE_PER_CLIP:-0}" "$OUT/base.jsonl" "$OUT/cand.jsonl" "$OUT/judged"

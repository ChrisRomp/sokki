#!/bin/bash
# A second reviewer with fresh context, before a branch that changes the app's
# core goes into `meetings`. Robin approved it on 16.12.2026 (proposal 3 of
# docs/research/claude-code-best-practice-2026-12-16.md): 113 merges in one
# week, and the merge gate only checks mechanically; nobody read the code
# with fresh eyes.
#
#   scripts/second-review.sh [BASE]          # BASE defaults to meetings
#   REVIEW=1 scripts/merge-gate.sh [BASE]    # the same, as the gate's last step
#
# Runs only when BASE...HEAD touches src-tauri/ or crates/sokki-engine/;
# otherwise it says so and passes. The reviewer is a fresh headless session
# that sees only the diff and the repo, not the author's reasoning:
#   SECOND_REVIEWER=claude (default)  Claude Code /code-review, level high
#   SECOND_REVIEWER=codex             codex review --base BASE (a second model)
# Test on 22d73cca0 (16.12.): Claude 2 min 22 s, 2 findings (one checked and
# real); Codex 3 min 25 s, none. So Claude is the default.
# Never max or ultra (Robin's release manager, 16.12.: cost). Read only: the
# reviewer reads untrusted branch content, so it may read files and run
# read-only git, no skills (no Slack, no mail), no `--output` that writes.
#
# Output: the findings, also saved to ~/.cache/sokki/second-review/. Exit 0
# when the reviewer reports no finding, 1 when it reports some (the release
# manager reads them and decides), 2 when the review itself could not run.
set -uo pipefail
REPO="$(git rev-parse --show-toplevel)"
cd "$REPO"
BASE="${1:-meetings}"
WHO="${SECOND_REVIEWER:-claude}"
# The release manager's scope (16.12.); SECOND_REVIEW_PATHS widens it, e.g.
# "src-tauri crates" for every crate.
read -ra CORE <<<"${SECOND_REVIEW_PATHS:-src-tauri crates/sokki-engine}"

if ! git rev-parse --verify --quiet "$BASE^{commit}" >/dev/null; then
  echo "second review: base '$BASE' is not a commit here, so nothing was reviewed"; exit 2
fi
if ! files=$(git diff --name-only "$BASE...HEAD" -- "${CORE[@]}"); then
  echo "second review: git diff $BASE...HEAD failed, so nothing was reviewed"; exit 2
fi
if [[ -z "$files" ]]; then
  echo "second review: skipped, $BASE...HEAD doesn't touch ${CORE[*]}"
  exit 0
fi
n=$(wc -l <<<"$files" | tr -d ' ')
branch=$(git rev-parse --abbrev-ref HEAD)
sha=$(git rev-parse --short HEAD)
out_dir="$HOME/.cache/sokki/second-review"
mkdir -p "$out_dir"
out="$out_dir/$(date +%Y%m%d-%H%M)-${branch//\//_}-$sha-$WHO.md"
echo "second review ($WHO): $branch @ $sha against $BASE, $n core files changed"

# Without this line at the end we can't tell "no findings" from a review that
# broke off, so both reviewers are asked for it.
# A hung reviewer must not block the gate: kill it after SECOND_REVIEW_TIMEOUT
# seconds (default 15 min; macOS has no `timeout`, perl's alarm does it).
watchdog() { perl -e 'alarm shift; exec @ARGV or die $!' "${SECOND_REVIEW_TIMEOUT:-900}" "$@"; }

VERDICT='You are a read-only reviewer for the release manager, not the author: report findings only, most severe first, each with file:line, the failure and a fix. No TLDR, no Next line, no handover, no offer to fix anything. End your answer with exactly one last line: "FINDINGS: <number>" (0 when nothing needs fixing before the merge).'

case "$WHO" in
  claude)
    # /code-review reads the diff BASE...HEAD; high = several reviewers, each
    # finding verified. --no-session-persistence: the review is not a thread.
    # SOKKI_NO_BRIEF: no sokki-brief (process rules, handover) in a reviewer.
    # --setting-sources project: none of Robin's user allow rules or hooks.
    # The deny list keeps secrets out of reach: the reviewer reads untrusted
    # branch text, which could ask it to quote a key into the report.
    SOKKI_NO_BRIEF=1 watchdog claude -p --no-session-persistence --permission-mode default \
      --setting-sources project \
      --allowedTools "Read" "Grep" "Glob" "Agent" \
        "Bash(git diff:*)" "Bash(git log:*)" "Bash(git show:*)" \
        "Bash(git rev-parse:*)" "Bash(git merge-base:*)" "Bash(git status:*)" \
      --disallowedTools "Skill" "Bash(*--output*)" "Bash(*--ext-diff*)" \
        "Read(~/.config/**)" "Read(~/.ssh/**)" "Read(~/.aws/**)" "Read(~/.codex/**)" \
        "Read(~/.claude/**)" "Read(~/.claude-sokki/**)" "Read(~/Library/**)" "Read(//private/**)" \
      --append-system-prompt "$VERDICT" \
      -- "/code-review high $BASE...HEAD" </dev/null >"$out" 2>"$out.err"
    rc=$?
    ;;
  codex)
    # `codex review --base` takes no prompt; it marks findings [P0]..[P3].
    # The model in ~/.codex/config.toml (gpt-5.6-sol) is refused with a
    # ChatGPT account (16.12.), so pass one that `codex debug models` lists.
    watchdog codex review -c model="${SECOND_REVIEW_CODEX_MODEL:-gpt-6-luna}" --base "$BASE" \
      </dev/null >"$out" 2>"$out.err"
    rc=$?
    # No output means no review (an auth or model error can still exit 0).
    [[ $rc -eq 0 && ! -s "$out" ]] && rc=2
    [[ $rc -eq 0 ]] && echo "FINDINGS: $(grep -cE '^[[:space:]]*[-*]?[[:space:]]*\**\[P[0-3]\]' "$out")" >>"$out"
    ;;
  *)
    echo "second review: unknown SECOND_REVIEWER=$WHO (claude or codex)"; exit 2 ;;
esac

cat "$out"
[[ -s "$out.err" ]] || rm -f "$out.err"
echo
echo "saved: $out"
if [[ $rc -ne 0 ]]; then
  where="$out"; [[ -f "$out.err" ]] && where="$out.err"
  echo "second review: unavailable, the reviewer exited with $rc (see $where)"; exit 2
fi
count=$(grep -Eo '^\**FINDINGS:\** *[0-9]+' "$out" | tail -1 | grep -Eo '[0-9]+$')
# /code-review may answer as a JSON list of findings (seen 16.12. with
# --setting-sources project): one "failure_scenario" per finding, [] for none.
if [[ -z "$count" ]]; then
  if grep -q '"failure_scenario"' "$out"; then count=$(grep -c '"failure_scenario"' "$out")
  elif grep -qE '^[[:space:]]*\[[[:space:]]*\][[:space:]]*$' "$out"; then count=0; fi
fi
if [[ -z "$count" ]]; then
  echo "second review: unavailable, no FINDINGS line (read $out)"; exit 2
fi
if [[ "$count" -eq 0 ]]; then echo "second review: no findings"; exit 0; fi
echo "second review: $count finding(s), read them before merging: $out"; exit 1

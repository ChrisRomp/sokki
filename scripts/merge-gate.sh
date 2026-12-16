#!/bin/bash
# The checks a branch passes before it goes into `meetings`. Run it in the
# branch's checkout; the release manager runs it before every merge, and a
# side session can run it before its handover.
#
#   scripts/merge-gate.sh [BASE]          # BASE defaults to meetings
#   WEBSITE_OK="Robin 4.12.: passt" scripts/merge-gate.sh
#   REVIEW=1 scripts/merge-gate.sh        # plus a second reviewer for core changes
#   REVIEW=1 REVIEW_ACK="nits only" …      # findings read and accepted
#
# Fast: no compiling (REVIEW=1 adds a review of a few minutes). Robin approved it on 2026-12-04 (proposal 4 in
# docs/research/engineering-rules-2026-12.md). Each failure names its cause.
set -uo pipefail
REPO="$(git rev-parse --show-toplevel)"
cd "$REPO"
BASE="${1:-meetings}"
WANT="${SOKKI_COMMIT_EMAIL:-18052826+feynnon@users.noreply.github.com}"
export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$HOME/.bun/bin:$PATH"
fails=()
step() { printf '%-22s' "$1"; }
ok() { echo "ok${1:+  ($1)}"; }
bad() { echo "FAIL"; printf '  %s\n' "$@"; fails+=("$CUR"); }

CUR="private names"; step "$CUR"
if out=$(scripts/name-scan.sh "$BASE...HEAD" 2>&1); then ok; else bad "$out"; fi

CUR="commit authors"; step "$CUR"
wrong=$(git log "$BASE..HEAD" --format='%h %ae %ce' | awk -v w="$WANT" '$2 != w || $3 != w')
if [[ -z "$wrong" ]]; then ok; else
  bad "Commits with a private address (the history goes public):" "$wrong" \
      "Fix: git rebase $BASE --exec 'git commit --amend --no-edit --reset-author' with user.email=$WANT"
fi

CUR="Cargo.lock files"; step "$CUR"
if out=$(scripts/check-cargo-locks.sh --all 2>&1); then ok; else bad "$out"; fi

CUR="translations"; step "$CUR"
if out=$(bun scripts/check-translations.ts 2>&1); then ok; else bad "$(echo "$out" | tail -8)"; fi

CUR="ESLint"; step "$CUR"
if [[ ! -d node_modules ]]; then ok "skipped: no node_modules here; the morning check runs it"
elif out=$(bunx eslint src 2>&1); then ok; else bad "$(echo "$out" | tail -12)"; fi

CUR="website approval"; step "$CUR"
site=$(git diff --name-only "$BASE...HEAD" -- website/ | head -5)
if [[ -z "$site" ]]; then ok "no website change"
# Read the messages first: under pipefail, `git log | grep -q` fails when grep
# stops early and git log gets SIGPIPE, so a present line went unseen (9.12.).
elif msgs=$(git log "$BASE..HEAD" --format=%B); [[ -n "${WEBSITE_OK:-}" ]] || grep -q '^Website-OK:' <<<"$msgs"; then
  ok "Website-OK: ${WEBSITE_OK:-$(grep -m1 '^Website-OK:' <<<"$msgs" | cut -c13-)}"
else
  bad "website/ changes go live with the next release (memory 'website merge = publish'):" \
      "$site" \
      "Merge only with Robin's OK: WEBSITE_OK=\"Robin <date>: <his words>\" scripts/merge-gate.sh," \
      "and put the same 'Website-OK: …' line into the merge commit message."
fi

CUR="website facts"; step "$CUR"
if out=$(bun scripts/check-website-facts.ts 2>&1); then ok "$(echo "$out" | tail -1)"; else bad "$out"; fi

CUR="platforms in docs"; step "$CUR"
if out=$(bun scripts/check-platforms.ts 2>&1); then ok "$(echo "$out" | tail -1)"; else bad "$out"; fi

CUR="fix in place"; step "$CUR"
if out=$(bun scripts/check-fix-in-place.ts 2>&1); then ok "every 'in Settings' text has its button (docs/design/fix-in-place.md)"; else bad "$out"; fi

CUR="one logo"; step "$CUR"
if out=$(bash scripts/check-logo.sh 2>&1); then ok "main logo only (docs/design/logo.md)"; else bad "$out"; fi

# Off by default: it costs a few minutes and tokens. The release manager
# turns it on for branches that touch the app's core (scripts/second-review.sh).
CUR="second review"; step "$CUR"
if [[ "${REVIEW:-0}" != 1 ]]; then ok "off (REVIEW=1 turns it on)"
else
  # The full report goes to its file; the gate shows only the verdict.
  out=$(scripts/second-review.sh "$BASE" 2>&1); rc=$?
  if [[ $rc -eq 0 ]]; then ok "$(echo "$out" | tail -1)"
  elif [[ $rc -eq 1 && -n "${REVIEW_ACK:-}" ]]; then
    report=$(echo "$out" | tail -1 | grep -o '/[^ ]*\.md$')
    [[ -n "$report" ]] && printf '\nACCEPTED %s: %s\n' "$(date '+%F %R')" "$REVIEW_ACK" >>"$report"
    ok "$(echo "$out" | tail -1 | cut -c1-60)…; accepted: $REVIEW_ACK"
  elif [[ $rc -eq 1 ]]; then bad "$(echo "$out" | tail -1)" \
      "Findings are advisory: fix them, or accept with REVIEW_ACK=\"<reason>\" and put the reason in the merge commit."
  else bad "$(echo "$out" | tail -1)" "The review didn't run; retry, or SECOND_REVIEWER=codex."; fi
fi

echo
if [[ ${#fails[@]} -eq 0 ]]; then echo "merge-gate: all clear for $(git rev-parse --abbrev-ref HEAD) into $BASE"; exit 0; fi
echo "merge-gate: ${#fails[@]} failed: ${fails[*]}"; exit 1

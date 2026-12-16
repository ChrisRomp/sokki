#!/bin/bash
# Fails when added lines carry a private name, path or address.
#
#   scripts/name-scan.sh --staged        # what `git commit` would add (git hook)
#   scripts/name-scan.sh A...B           # what branch B adds over A (merge gate)
#
# Why: Sokki's repo goes public; real names, Robin's home path and his work
# address must never land in a commit (.claude/rules/evals.md, AGENTS.md "Hard
# rules", memory "made-up test data"). Until 2026-12 this was a grep in
# the agents' brief that matched inside ordinary words ("Newton") and that
# agents forgot. Robin approved it as a check on 2026-12-04
# (docs/research/engineering-rules-2026-12.md).
#
# The names themselves are private and live outside the repo, in
# ${SOKKI_PRIVATE_NAMES:-~/.config/sokki/private-names.txt}: one per line,
# "word X" (whole word, any case) or "sub X" (anywhere, any case). Without
# that file the scan says so and passes, so other contributors aren't blocked.
#
# A line that must keep a name (legal pages, the licence's copyright line)
# goes under SKIP_PATHS, or into the names file as "allow <text>": a hit whose
# line contains that text passes. Word lists (dictionaries of the keyboard
# and autocorrect) are skipped: they hold first names as ordinary words.
set -uo pipefail
NAMES="${SOKKI_PRIVATE_NAMES:-$HOME/.config/sokki/private-names.txt}"
SKIP_PATHS='^(website/impressum/|crates/sokki-typos/data/|mobile/keyboard/src/main/assets/)'

if [[ ! -r "$NAMES" ]]; then
  echo "name-scan: no $NAMES on this machine, skipped" >&2
  exit 0
fi
case "${1:-}" in
  --staged) diff_args=(--cached) ;;
  "") echo "usage: $0 --staged | A...B" >&2; exit 2 ;;
  *) diff_args=("$1") ;;
esac

words=(); subs=(); allows=()
while read -r kind rest; do
  case "$kind" in
    word) words+=(-e "$rest") ;;
    sub) subs+=(-e "$rest") ;;
    allow) allows+=(-e "$rest") ;;
  esac
done < <(grep -vE '^\s*(#|$)' "$NAMES")

# Added lines as "path:line text".
added=$(git diff "${diff_args[@]}" -U0 --no-color --no-ext-diff 2>/dev/null | awk '
  /^\+\+\+ b\// { f = substr($0, 7); next }
  /^\+\+\+ / { f = ""; next }
  /^@@/ { split($3, a, ","); n = substr(a[1], 2); next }
  /^\+/ { if (f != "") print f ":" n ": " substr($0, 2); n++ }
' | grep -vE "$SKIP_PATHS")

hits=""
if [[ -n "$added" ]]; then
  [[ ${#words[@]} -gt 0 ]] && hits+=$(printf '%s\n' "$added" | grep -iwF "${words[@]}")$'\n'
  [[ ${#subs[@]} -gt 0 ]] && hits+=$(printf '%s\n' "$added" | grep -iF "${subs[@]}")
  hits=$(printf '%s\n' "$hits" | grep -v '^$' | sort -u)
  [[ ${#allows[@]} -gt 0 && -n "$hits" ]] && hits=$(printf '%s\n' "$hits" | grep -vF "${allows[@]}")
fi
if [[ -n "$hits" ]]; then
  echo "name-scan: private names in added lines; the repo goes public." >&2
  printf '%s\n' "$hits" | sort -u | cut -c1-160 >&2
  echo "Use made-up names (Anna Berg, Bernd Kurz) and \$HOME instead of a home path." >&2
  exit 1
fi
echo "name-scan: clean"

Read @AGENTS.md

## Claude Code only

AGENTS.md holds every rule for this repo, for Claude and Codex alike. This
file adds only what exists for Claude Code:

- `.claude/rules/*.md` load by themselves when you touch their paths
  (`paths:` frontmatter); the table at the end of AGENTS.md lists them.
- A SessionStart hook (`~/.claude/hooks/sokki-session-start.py`) loads the
  sokki-brief skill (process: board, release manager, handover, questions to
  Robin) with the live state, also after `/compact`. Elsewhere load it by
  hand.
- Hooks in `~/.claude/hooks/` (outside the repo, tests next to them):
  - `handover-check.py` (Stop): a turn that ends asking "archivieren?" or
    "Soll ich …?", or a handover without TLDR and Next, is sent back once.
  - `mac-guard.py` (PreToolUse Bash) logs or blocks builds outside
    build-slot, `open -a` without `-g`, `pkill` by shared name, deleting
    model/Playwright caches or Robin's data. Pass on purpose with
    `SOKKI_GUARD_OK=<reason>`.
  - `context-guard.py` (PostToolUse) warns once at ~300k tokens of context:
    finish the step cleanly and leave a handover note for a fresh session.
- Keep this file and AGENTS.md short (Robin, 16.12.2026): a new rule goes
  into the `.claude/rules/` file of its area, or better becomes a check
  (AGENTS.md "Checks instead of rules").

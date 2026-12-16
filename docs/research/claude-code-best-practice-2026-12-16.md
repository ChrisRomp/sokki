# Claude Code best-practice repo vs. Sokki's agent setup (2026-12-16)

**Task.** Robin: check https://github.com/shanraisshan/claude-code-best-practice
(84 tips, mostly from the Claude Code team) and say what Sokki's coding setup
can learn from it. Report for Robin:
https://claude.ai/artifact/6EsFW3aQE9p3Jjj2euGVYQ. Nothing built yet; Robin
decides.

## Measured (session transcripts in `~/.claude/projects/*handy-meetings*`, 2026-12-09..16)

| What | Number |
|---|---|
| Sokki sessions | 85 |
| ... that called the sokki-brief skill | 57 (6 of the 28 without are long work sessions, 53–4,388 model calls) |
| Context at the first model call, median | 67k tokens |
| Peak context, median / p90 / max | 244k / 367k / 773k |
| Sessions peaking over 200k / 400k | 46 / 2 |
| Always-loaded instructions (global + PycharmProjects CLAUDE.md, CLAUDE.md, AGENTS.md, brief) | ~57 KB, ~14k tokens; CLAUDE.md + AGENTS.md = 488 lines (repo advice: < 200 per file) |
| Merges into `meetings`, last 7 days | 113 |
| `cargo fmt --check` (src-tauri) / Prettier on src | clean / 3 files |

## Proposals (ranked)

1. Load sokki-brief by a `SessionStart` hook for paths with `handy-meetings`,
   and inject live state with `!command` in the skill (installed version vs.
   `meetings` HEAD, build-slot queue, own board card).
2. Context guard: a hook that says once, at ~300k, "compact with a hint or
   hand off to a fresh session". The repo puts context rot at ~300–400k.
3. A fresh-context reviewer (`/code-review`, or Codex) before merging
   branches that touch `src-tauri` or `crates/sokki-engine`.
4. Slimmer CLAUDE.md: path-scoped `.claude/rules/*.md` (`paths:` frontmatter)
   for i18n, error notices, website, evals; remove rules duplicated between
   CLAUDE.md and the brief. Needs a `.gitignore` exception; Codex reads only
   AGENTS.md.

Not adopted: auto-format hook (code is already formatted), auto mode instead
of bypass (mac-guard enforces the risky cases), squash merges, role agents
(PM/CTO/QA), big workflow frameworks.

Already in place before this review: checks instead of rules
(engineering-rules-2026-12.md), Stop hook for the handover, mac-guard,
merge gate, self-testing with backstage, parallel worktrees, research notes.

## Built (16.12.2026)

Robin said yes to all four (in the release manager's chat, 16.12.). Tested
in fresh headless sessions (`claude -p` in a worktree):

| # | What | Where | Tested |
|---|---|---|---|
| 1 | SessionStart hook loads sokki-brief + live state (installed version, newest release tag and merges since, branch vs. `meetings`, build-slot, how to find the card); again after `/compact`; logged per session | `~/.claude/hooks/sokki-session-start.py`, `~/.claude/skills/sokki-brief/state.sh` (also `` !`state.sh` `` in SKILL.md) | fresh session quotes the live state line and the brief's last section; nothing outside Sokki; 13 hook tests |
| 2 | Context guard: once at 300k (`SOKKI_CONTEXT_WARN`), re-armed after a compact | `~/.claude/hooks/context-guard.py` (PostToolUse) | fresh session with the threshold at 30k got the warning once, after its 2nd step |
| 3 | Second reviewer, opt-in | `scripts/second-review.sh`, `REVIEW=1 scripts/merge-gate.sh` | Claude `/code-review high` on a merged branch (22d73cca0): 2 min 22 s, `FINDINGS: 2`, exit 1; the first finding (a date like "03.12.2026" read as a phone number in `meeting-mail/src/reminder.rs`) holds on `meetings` |
| 4 | CLAUDE.md 232 → 25 lines, AGENTS.md 256 → 179, 7 path-scoped rule files; brief 12.9 KB → 6.7 KB | `CLAUDE.md`, `AGENTS.md`, `.claude/rules/`, `.gitignore` (only `.claude/rules/` shared) | fresh session: AGENTS.md in context, `notices.md` absent until `src-tauri/src/notices.rs` was read, then present |

Learned:
- **Hook context over ~10 KB is cut to a 2 KB preview** (Claude Code 2.1.336:
  "Output too large (12.7KB). Full output saved to …"). The first brief
  (12.9 KB) arrived cut off; the brief must stay under ~9 KB with the live
  state.
- **At a session's first tool call the transcript has no usage yet**, so the
  context guard measures from the second model call on (fine for 300k).
- **`--no-session-persistence` writes no transcript**: the guard can't run in
  such sessions (the reviewer uses it on purpose).
- Codex reads only AGENTS.md: before this change the Sokki rules (build-slot,
  never start the binary from a shell, private data, checks) were only in
  CLAUDE.md, so Codex never saw them. They are now in AGENTS.md.
- The reviewer is not deterministic: on the same branch Claude found 2, then
  6 issues; Codex 0, then 1. Run on this branch itself (`REVIEW=1
  scripts/merge-gate.sh`, 1 min 33 s) it found 6 real issues (stale pointers
  to the moved "Error notices", a typo'd base passing as "skipped", narrow
  rule globs, gate output); all fixed in the same branch.
- Without being told, the reviewer wrote a handover ("Next: I fix …") from
  the global rules; the script now tells it to report only and skips the
  brief (`SOKKI_NO_BRIEF=1`).
- `codex review --base` takes no custom prompt, and the model in
  `~/.codex/config.toml` (gpt-5.6-sol) is refused with a ChatGPT account; the
  script passes a supported one.

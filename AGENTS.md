# AGENTS.md

Guidance for every AI coding assistant in this repository (Codex reads this
file; Claude Code reads it through CLAUDE.md). Rules for one part of the
code live in `.claude/rules/` (table at the end): Claude Code loads them by
itself when it touches those paths; every other assistant reads the file
before editing there.

## Sokki: where things are

- `ARCHITECTURE.md`: the map. One engine (`crates/sokki-engine`), thin hosts
  per platform (macOS/Windows: `src-tauri`; Linux/Omarchy: `crates/sokki`),
  the code map and the invariants every change keeps.
- `MEETINGS.md`: what the fork adds, layout, tests, build.
- `CLI.md`: the `sokki` command (`transcribe`, `ask`, `config` for every
  setting) and the app's flags. Keep it current with `scripts/sokki`.
- `CONFIG.md`: every setting and how to change it. Settings live in
  `~/Library/Application Support/org.sokki.app/settings_store.json`; the app
  applies external edits within a second (`src-tauri/src/config_watch.rs`).
  Regenerate with `scripts/gen_config_docs.py` after changing `settings.rs`.
- `KNOWN_ISSUES.md`: every known problem. Add new ones there; don't wave
  quality problems away.
- `docs/research/`: the measurements behind every choice of model, prompt,
  live mode and runtime. Read it before changing any of these; add every new
  measurement with its date, task, numbers and sources (no transcript text).
  Robin (2026-11-25): "This information needs to be kept."
- `docs/design/`: Sokki's design norms (`.claude/rules/ui-design.md`).
- Releases: `scripts/release.sh`. It uploads the update feed (`latest.json`);
  a release made by hand has none.

## Commands

Prerequisites: [Rust](https://rustup.rs/) (latest stable), [Bun](https://bun.sh/).
Platform setup: [BUILD.md](BUILD.md).

```bash
bun install                 # dependencies
bun run tauri dev           # dev mode (cmake error on macOS: CMAKE_POLICY_VERSION_MINIMUM=3.5 bun run tauri dev)
bun run dev | build         # frontend only (Vite)
bun run lint                # ESLint (lint:fix to fix)
bun run format              # Prettier + cargo fmt (format:check to check)
bun run check:translations  # every key in every locale
```

Model for development:
`mkdir -p src-tauri/resources/models && curl -L -o src-tauri/resources/models/silero-vad-v6.2-F32.gguf https://huggingface.co/handy-computer/silero-vad-v6.2-gguf/resolve/main/silero-vad-v6.2-F32.gguf`

## Hard rules on Robin's Mac

- **Never start Sokki's binary from a shell**, only `open -a Sokki` (or
  `open -g`). A shell-started Sokki gets the shell's macOS permissions; on
  2026-11-19 its onboarding reset the running Sokki's Accessibility grant and
  froze all keyboard and mouse input. Never run `tccutil`, never click
  onboarding's permission buttons, no relaunch loops.
- **Heavy jobs wait in the Mac-wide queue** (`~/.local/bin/build-slot`): app
  builds, `cargo test`/`build` of src-tauri, emulators, model runs. Start
  detached (`build-slot submit --name "<task>" -- <cmd>`), then repeat
  `build-slot wait <job>` until it exits with anything but 124. Nothing heavy
  while a meeting records or processes. Details: `.claude/rules/building.md`.
- **Private data never enters the repo**: no real names, mails, meeting,
  chat or typing content in commits, tests, fixtures or docs. Tests use
  made-up data. Eval data lives outside (`.claude/rules/evals.md`).
- Kill only your own processes, never by a shared name. Never change a
  language model's temperature.

## Checks instead of rules

Robin (2026-12-04): a correction that repeats becomes a check, not another
line here (docs/research/engineering-rules-2026-12.md). What stops you:

- `.githooks/` (every commit and merge): noreply author, no private names in
  added lines (`scripts/name-scan.sh`); `pre-push` refuses pushing meetings'
  history to the public repo. Side sessions never push and never merge into
  `meetings`. Don't bypass with `--no-verify`.
- `scripts/merge-gate.sh`: run it before you hand a branch over; the release
  manager runs it before every merge. `website/` changes need `Website-OK:`
  with Robin's words. `REVIEW=1` adds a second reviewer with fresh context
  for branches that touch `src-tauri/` or `crates/sokki-engine/`
  (`scripts/second-review.sh`).
- `scripts/check-logo.sh` + `tests/logo.spec.ts`: one logo, never recoloured
  (`docs/design/logo.md`). `scripts/check-website-facts.ts`: a changed
  default needs the matching sentence on sokki.org.
  `scripts/check-platforms.ts`: every public platform named in the docs.
  `scripts/check-fix-in-place.ts`: no "in Settings" text without its button.
- `scripts/canvas-lint.py <canvas.json>` before every canvas publish.

## Test it yourself

Test every change yourself, end to end, before asking Robin to try it: in
Sokki Test (test mode, off-screen window) or the fake app
(`tests/fake-app.ts`); the installed app only after the release manager has
installed the release. When a change can't be tested without a person yet,
first build what's missing (a test mode, a CLI command, a log line, a
fixture). Background first, front-window tests on a hidden display with
backstage, the night run only for what that can't do:
`.claude/rules/testing.md`.

## User docs follow the product

A change users can notice (platform, command, setting, default, limit,
model) updates, in the same branch, every place that describes it, images
and videos included. Robin (2026-12-12): "dass alle docs (sokki CLI, docs,
github, website, etc) up to date sind." The list of places and the website
rules: `.claude/rules/user-docs.md`.

## Product rules

**Every action feels instant.** Robin: "Any action the user takes, should
feel as instant as possible."

- Show the result at once (button state, pill, list), then do the slow work
  in the background. The UI never waits for a model, processing, a lock or
  the main thread.
- Recording outranks everything: starting and stopping a meeting take effect
  immediately, also while another meeting is being processed (measured
  31–35 ms from click to recording, 7c1a1311).
- Log how long an action takes from click to visible result; a slow one is a
  bug (past cases: ea7f823a, 7c1a1311).

**Sokki does the step itself.** For every feature that ends in an action
(sending a mail, posting, sharing, inviting). Robin (2026-11-24): "weniger von
diesem der Mensch muss abschicken: Das macht NIEMAND."

- Sokki does the action. The user's part is one opt-in (a switch, a
  permission, a sign-in), not a step repeated every time. A draft, a copy
  button or "paste it yourself" is not a design.
- When an obstacle comes up (permission, app review, law, missing API), work
  out exactly what it takes before ruling anything out; then build the
  automatic path and handle the obstacle in the design.
- A manual step stays only where the law or a platform requires a person,
  then as one click inside Sokki. Name the source that requires it.

**As few rules as possible.** Add a rule, heuristic or threshold only when a
real recording shows it is needed. Code for a rule that hasn't fixed a real
case stays in but switched off, with a note saying so (example:
`DiarizeConfig::merge_similarity`).

## Design, notices, evals: the one-line versions

- A new screen design comes as four versions side by side on the design
  canvas, the pick marked "Empfehlung"; the canvas shows only what ships.
  Before designing or publishing boards: `.claude/rules/ui-design.md`.
- A failure the user isn't looking at is reported only with
  `notices::raise` (codes, never display strings; no new event, toast or
  popup); when the source next succeeds, `notices::clear` comes before any
  new raise for that session: `.claude/rules/notices.md`.
- Eval data stays in `$SOKKI_EVALS`, never in the repo; every run is
  written up in `docs/research/`: `.claude/rules/evals.md`.

## Code style and commits

- Rust: `cargo fmt` and `cargo clippy` before committing; handle errors
  explicitly (no `unwrap` in production); doc comments on public APIs.
- TypeScript/React: strict TypeScript, no `any`; functional components with
  hooks; Tailwind; path alias `@/` → `./src/`. Every user-facing string goes
  through i18next (ESLint enforces it).
- Commits: conventional prefixes (`feat:`, `fix:`, `docs:`, `refactor:`,
  `chore:`); the message says _why_.
- **Mandatory:** before opening a PR, issue or discussion, read and follow
  its template strictly, also the parts that look ceremonial (checklists,
  the AI Assistance disclosure) ([`.github/PULL_REQUEST_TEMPLATE.md`](.github/PULL_REQUEST_TEMPLATE.md),
  every section; leave a TODO for a "Human Written Description", never invent
  the contributor's voice). Issues: github.com/feynnon/sokki/issues.
  Translations: [CONTRIBUTING_TRANSLATIONS.md](CONTRIBUTING_TRANSLATIONS.md).
  Workflow: [CONTRIBUTING.md](CONTRIBUTING.md).

## Rules by area

Read the file before you edit its paths (Claude Code loads it by itself).

| File in `.claude/rules/` | Paths                                                 | What it holds                                                             |
| ------------------------ | ----------------------------------------------------- | ------------------------------------------------------------------------- |
| `desktop-app.md`         | `src-tauri/`, `src/`                                  | The app's structure, patterns, CLI flags, single instance, platform notes |
| `notices.md`             | notices and fixes (Rust and TS)                       | How to report an error: `notices::raise`, codes, titles, one fix button   |
| `ui-design.md`           | `src/`, `website/`, `docs/design/`, `tests/*.spec.ts` | Design norms, the design canvas, screenshots                              |
| `testing.md`             | code and tests                                        | Background tests, backstage, the night run                                |
| `building.md`            | `src-tauri/`, `crates/`, build scripts                | Test-app builds, profiles, build-slot                                     |
| `evals.md`               | eval scripts, `docs/evals.md`, `docs/research/`       | Where eval data lives and how runs are written up                         |
| `user-docs.md`           | docs, website, settings, CLI                          | Every place a user-visible change must update                             |

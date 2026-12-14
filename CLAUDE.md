Read @AGENTS.md

## This fork: Sokki

- `ARCHITECTURE.md`: the map. One engine (`crates/sokki-engine`), thin hosts
  per platform (macOS: `src-tauri`; Linux/Omarchy: `crates/sokki`), and the
  invariants every change keeps.
- `MEETINGS.md`: what the fork adds, layout, tests, build.
- `CLI.md`: the `sokki` command (`transcribe`, `ask`, `config` for every
  setting) and the app's flags. Keep it current with `scripts/sokki`.
- `CONFIG.md`: every setting, and how to change it. The app's settings live in
  `~/Library/Application Support/org.sokki.app/settings_store.json`;
  the app applies external edits within a second (`src-tauri/src/config_watch.rs`).
  Regenerate with `scripts/gen_config_docs.py` after changing `settings.rs`.
- `KNOWN_ISSUES.md`: every known problem. Add new ones there; don't wave
  quality problems away.
- `docs/research/`: the measurements behind the choice of language model,
  prompt, live mode and runtime (dictation cleanup, summaries, Müsli). Read
  it before changing any of these, and add every new measurement there with
  its numbers (no transcript text). Robin (2026-11-25): "This information
  needs to be kept."
- Releases: `scripts/release.sh`. It uploads the update feed (`latest.json`)
  that installed apps update from; a release made by hand has none.

## Checks instead of rules

Robin (2026-12-04): a correction that repeats becomes a check, not another
line here (docs/research/engineering-rules-2026-12.md). What stops you:

- `.githooks/` (every commit and merge): noreply author, no private names
  in added lines (`scripts/name-scan.sh`); `pre-push` refuses pushing
  meetings' history to the public repo (a side session did on 7.12.).
  Side sessions never push. Don't bypass with `--no-verify`.
- `scripts/merge-gate.sh`: run it before you hand a branch over; the
  release manager runs it before every merge. website/ changes need
  `Website-OK:` with Robin's words.
- `scripts/check-logo.sh` (in the merge gate) and `tests/logo.spec.ts`:
  one logo everywhere, never recoloured (`docs/design/logo.md`).
- `scripts/check-website-facts.ts`: a changed default needs the matching
  sentence on sokki.org.
- `scripts/canvas-lint.py <canvas.json>` before every canvas publish:
  nothing overlaps, each open question on its own page with its state on
  top (`docs/design-canvas.md`, Robin 11.12.: "I don't know what I should
  look at").
- `~/.claude/hooks/handover-check.py`: a turn that ends asking "archivieren?"
  or "Soll ich …?", or a handover without TLDR and Next, is sent back once.
- `~/.claude/hooks/mac-guard.py` logs (and, once Robin says so, blocks)
  builds outside build-slot, `open -a` without `-g`, `pkill` by shared name,
  deleting model/Playwright caches or Robin's data. Pass on purpose with
  `SOKKI_GUARD_OK=<reason>`.

## User docs follow the product

Robin (2026-12-12): "Wenn wir Linux und windows support hinzufügen: Dann
sollte das auch immer website und github repo docs so widerspiegeln! …
dass alle docs (sokki CLI, docs, github, website, etc) up to date sind."
On 12.12. Windows had been public for three releases and the GitHub
description still said "on your Mac".

- A change users can notice (platform, command, setting, default, limit,
  model) updates, in the same branch, every place that describes it:
  README.md, CLI.md, CONFIG.md, MEETINGS.md, docs/windows.md,
  docs/omarchy.md, KNOWN_ISSUES.md, and the website (index, facts, get,
  llms.txt, llms-full.txt; needs `Website-OK:`). Grep for the old wording.
- Images and videos count too: look at them (Read shows images; ffmpeg
  frames for videos). Robin (2026-12-13): "Bitte auch videos und Bilder
  explizit prüfen". The README poster said "on your Mac" a week after
  Windows went public. GitHub's social preview must equal website/og.png.
- `docs/platforms.json` lists the public platforms. `scripts/check-platforms.ts`
  (merge gate) fails until README, CLI.md and the website name each one;
  with `--github` it also checks the GitHub description (release manager,
  after every release). Linux moves to "public" when Robin says
  "Linux veröffentlichen".

## Design canvas: only what is current

The canvas "Sokki app" (https://claude.ai/artifact/CgS3dPVoeBLAUoJ2Lt1FFF)
shows Sokki as it is, so every session can see what is current. Robin
(2026-11-29): "alte Ideen raus, nur was gerade noch implementiert ist bleibt
drin … immer aufräumen am Ende."

- Page "Sokki heute" shows what ships, one board per screen or state. A built
  design replaces the board it changes; it doesn't sit next to it.
- Pages "Offen · <Thema>" hold only questions Robin still has to decide,
  one page per question, its state on top (`docs/design-canvas.md`).
- When a decision is made, delete the versions that weren't picked and their
  notes at once. Move the picked one to "Sokki heute" once it is built.
  Record what was dropped and why in the feature's `docs/research/` note,
  not on the canvas.
- A session isn't done until its canvas boards are cleaned up this way.

"Sokki heute" is photographed, not drawn, so it can't drift from the app.
Robin (2026-11-30): "Ich will den nicht prüfen müssen … Das wichtigste ist
auch, dass jeder Agent die entsprechenden Anpassungen macht." On 30.11. every
full-app board still showed the sidebar from before 0.2.60. How:
`docs/design-canvas.md`.

- Every session that changes something visible keeps its Playwright
  screenshot current (`tests/*.spec.ts`, made-up data) and its line in
  `docs/canvas-boards.json`, then runs `scripts/canvas-shots.sh` and
  publishes the boards it changed. Same session, before the handover.
- A new screen gets a screenshot and a board. A screen that's gone loses
  its board.
- At every release, the release manager runs `scripts/canvas-shots.sh` on
  the release commit, publishes all boards and updates the "Stand" note.
  The boards the script lists as "BY HAND, CHECK" get checked by eye.

## Design norms

UI work follows `docs/design/` (index: `docs/design/README.md`): how
shortcuts show (`shortcuts.md`) and how meeting events show
(`meeting-events.md`). That is Sokki's design (Robin, 2026-11-30:
"sicherstellen, dass das alle zukünftigen agents wissen, dass das unser
design ist"). Read the file before designing or changing a surface it
covers. To depart from it, show Robin four versions; once he picks, update
the file in the same commit.

## Test it yourself

Test every change yourself, end to end, before asking Robin to try it: in
Sokki Test (test mode, off-screen window) or the fake app
(`tests/fake-app.ts`). The installed app comes only after the release manager
has installed the release. Robin: "We really need you to be able to test everything
yourself … This makes everything soooo much faster." When a change can't be
tested without a person yet, first build what's missing (a test mode, a CLI
command, a log line, a fixture), then test.

Test in the background first. Robin (2026-11-30): "Wenn möglich, alle tests
im Hintergrund."

1. Whatever can run in the background runs there, at once, also while Robin
   works: unit tests, headless Playwright (`tests/fake-app.ts`), the test app
   in test mode, and window tests through Accessibility with the window
   off-screen (`SOKKI_TEST_WINDOW=1`, `ax <pid> press|set` in
   `scripts/night/ax.swift`; no mouse, no keyboard, no focus). Example:
   `scripts/night/test-speaker-merge.sh`.
2. Front-window tests and screen videos run on a hidden virtual display
   with backstage (`~/PycharmProjects/backstage`, its README), any time,
   while Robin works. Robin (2026-12-11): "Bitte lass alle zukünftigen sokki
   sessions so arbeiten - das ist richtig geil, dass die agents jetzt einfach
   unabhängig selber testen können, wann auch immer". Herd the windows onto
   the stage (`keep <pid>`), click through Accessibility (`press`), and check
   focus by the order apps were activated, not by who is in front at the
   end. Never bring Robin's own apps forward: where Sokki opens a link or
   another app, a test-mode-only override sends it to the stage. Add what
   you learn to backstage's README.
3. Only what backstage can't do (real global shortcuts, typing or pasting
   into Robin's apps) waits for the night run. Announce it: tell Robin in
   your handover what runs which night and what the Mac needs (lid open, on
   power), and put a reminder in his calendar for that evening.

Never start Sokki's binary from a shell, only `open -a Sokki`: a shell-started
Sokki gets the shell's macOS permissions, and on 2026-11-19 its onboarding
reset the running Sokki's Accessibility grant, which froze all keyboard and
mouse input. Never run `tccutil`, never click onboarding's permission
buttons, no relaunch loops.

## Eval data and test results

Robin (2026-11-26): "Shouldn't be in the repo I guess, but you know,
documented and available."

- Eval and test data never goes into the repo. It lives in
  `$SOKKI_EVALS/<set>/` (default `~/sokki-evals`). Each set has a `README.md`
  with what it is, its source, its licence, whether it is private or public,
  how to get or rebuild it, which scripts use it, and its fixed samples.
- `docs/evals.md` is the index. Every new set gets a row there, and public
  sets also get their source and SHA-256 in
  `mobile/keyboard/tools/eval_sources.json` (`fetch_evals.py` downloads
  them).
- Scripts find data with `evals.path()` (Python) or `$SOKKI_EVALS`, never
  with a hard-coded path. Run outputs go to `$SOKKI_EVALS/runs/<area>/`.
- A fixed sample keeps its seed and recipe so later results compare with
  earlier ones. A changed sample gets a new name.
- Private data (Robin's typing, dictations, calls, meetings) never goes into
  the repo, a test, a fixture or anywhere public. Tests use made-up data.
- Every eval run is written up in `docs/research/`: the date, the task, the
  set and sample, the numbers and the sources. Numbers only, no private text.

## Building

- Test apps: `scripts/test-dictation.sh --build` builds with the
  `fastrelease` profile (release without LTO, `src-tauri/Cargo.toml`) into
  `src-tauri/target/fastrelease/`. `PROFILE=release` builds exactly what
  `scripts/release.sh` ships. By hand: `bun run tauri build … -- --profile
  fastrelease`.
- Every heavy build waits in the Mac-wide queue (`~/.local/bin/build-slot`,
  see `~/PycharmProjects/CLAUDE.md`). Start it detached, e.g.
  `~/.local/bin/build-slot submit --name "<task>: test app" --
  scripts/test-dictation.sh --build`, then repeat `build-slot wait <job>`
  until it exits with anything but 124. A foreground tool call ends after
  10 min and loses its place in the queue. The build scripts queue through
  `scripts/build-lock.sh` and run on the job's slot.

## Every action feels instant

A general design rule for every click, shortcut and menu item. Robin: "Any
action the user takes, should feel as instant as possible."

- Show the result at once (button state, pill, list), then do the slow work in
  the background. The UI never waits for a model, processing, a lock or the
  main thread.
- Recording outranks everything: starting and stopping a meeting take effect
  immediately, also while another meeting is being processed; background work
  yields (measured 31–35 ms from click to recording, 7c1a1311).
- Log how long an action takes from click to visible result; a slow one is a
  bug. Past cases: meeting start/stop on the main thread (ea7f823a), a pill
  stuck at "starting" after a stop (7c1a1311).

## Sokki does the step itself

A general design rule for every feature that ends in an action: sending a
mail, posting in a chat, sharing a note, inviting someone. Robin (2026-11-24):
"weniger von diesem der Mensch muss abschicken: Das macht NIEMAND. … Wir
automatisieren, was wir automatisieren können."

- Sokki does the action itself. The user's part is one opt-in (a switch, a
  permission, a sign-in), not a step they repeat every time. A draft, a copy
  button or "paste it yourself" is not a design; nobody does it.
- When an obstacle comes up (a permission, an app review, a law, a missing
  API), work out exactly what it takes before you rule anything out. Then
  build the automatic path, and handle the obstacle in the design: a consent
  switch, the user's own account as sender, a text the user approved once.
- A manual step stays only where the law or a platform requires a person, and
  then it is one click inside Sokki. Name the source that requires it.

## As few rules as possible

Add a rule, heuristic or threshold only when a real recording shows it is
needed. Code for a rule that has not yet fixed a real case stays in but
switched off, with a note saying so; turn it on once a real case shows up
(example: `DiarizeConfig::merge_similarity`).

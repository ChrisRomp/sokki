# Dictating into the terminal (December 2026)

**Date:** 2026-12-03 (script), first night run 2026-12-04 00:30.
**Task:** prove that a dictation lands in the terminal on the Mac, launch week
(many early users are developers working in a terminal). Card
`terminal-dictation`.

## What the code does today

- A dictation is pasted once with Cmd+V (`paste_method: ctrl_v`), the
  cleaned text after the cleanup (`src-tauri/src/actions.rs`).
- The instant paste (draft first, end edited in place) was meant to stay
  off in terminals and code editors, but only `instant_paste::blind_ok`
  refused them. Terminal.app shows its scrollback to Accessibility as a
  readable text area, so it took the "readable" path first and got the
  instant paste (run 5 below). Fixed 12 Dec: `terminal_or_code` is checked
  before the readable check (log line "Instant paste: not here (a terminal
  or code editor); pasting once, cleaned").
- Sokki has no check for Secure Keyboard Entry (Terminal.app, iTerm2): no
  code looks at `IsSecureEventInputEnabled`. Whether a paste then fails
  silently is what the night test measures.

## How it is measured

`scripts/night/test-terminal-dictation.sh` (night only, it types into the
front window). A made-up German dictation with five list items (one is
"echo sokki test"), spoken by `say`, played as the test app's microphone
(`SOKKI_TEST_MIC`), cleaned with Sokki's cleanup model and really pasted
(`SOKKI_TEST_PASTE=1`) by the test app "Sokki Test Terminal"
(`org.sokki.test.speakers`, which has Accessibility).

Each terminal runs a plain zsh 5.9 with its own `ZDOTDIR`: a `preexec` hook
logs every command that runs, and `zle-line-pre-redraw` writes the line
editor's text with the time it changed. So:

- **complete**: the line editor holds the pasted text word for word.
- **executed**: commands that ran without Enter. Stronger than an
  `echo` marker: any line that runs is caught, whatever the transcript made
  of "echo sokki test".
- **seconds**: the stop of the dictation (wall clock logged by the test app)
  to the text in the line editor. Includes the cleanup and the first start
  of the cleanup model (the test app is started fresh for each target).
- **Claude Code**: its input box is read from the Terminal window; a message
  sent on its own shows as a new session file.
- **Secure Keyboard Entry**: switched on in Terminal.app's menu for one run,
  switched back afterwards; the run log records the value before and after.

The shell is plain zsh, not Robin's setup (oh-my-zsh and plugins can
change paste handling); bracketed paste is zsh's default since 5.1.

Warp and VS Code were uninstalled on Robin's request on 2026-12-03 before the first run; the script skips apps that aren't installed. Warp needs no account since November 2024 ("Skip for now" on first launch;
https://www.warp.dev/blog/lifting-login-requirement). Its input box is
Warp's own editor, not zsh's, so only "executed" is measurable there.

Checked in the background on 2026-12-03 (no window): the zsh hooks in a
pseudo terminal. A bracketed paste of four lines stayed in the line editor
(0 commands ran); the same text pasted without brackets ran 4 commands. So
the test tells the two apart.

## Run 1, 4 Dec 2026 (no result)

- 00:30–02:30: the guard "another night test runs" matched the script's own
  subshells (tee, command substitutions); it waited on itself. Fixed.
- 02:30 restart: the screen was locked, although the lock check said it
  wasn't (KNOWN_ISSUES N2, fixed). No terminal window opened; AppleEvents to
  Terminal and iTerm2 timed out, and macOS recorded T3 Code → Terminal as
  denied (N3). Terminal, iTerm2, Ghostty and Secure Keyboard Entry: not run.
- Claude Code: the test app's paste failed with "Enigo state not
  initialized": test mode never set up input simulation. Sokki raised its
  "PasteFailed" notice, so the failure wasn't silent. Fixed in the test
  switch (`initialize_enigo` runs when `SOKKI_TEST_PASTE` is set); says
  nothing about terminals.
- Secure Keyboard Entry stayed at its value before (0 → 0).
- Changes for run 2: terminals open `.command` files (no AppleEvents); the
  test shell exits by itself when the test ends; the display is held awake
  while the screen is unlocked; the lock check reads the session.

## Runs 2 and 3 (no result)

- Run 2 (planned 4 Dec 23:00): the scheduled agent task fired only on
  9 Dec, 20:00.
- Run 3 (9 Dec): started with `nohup … &` at 20:05; it died with the
  agent's turn, during its first wait. Night tests now start through
  `scripts/night/start-detached.sh` (own process session, waits for the
  clock time). Run 4: 10 Dec, 23:00.

## Run 4, 10–11 Dec (no result)

- The detached start worked: the script began at 23:00 and found the
  screen unlocked. It then hung until 07:00: `caffeinate`, started inside
  the guard's `$(…)`, held that pipe open, so the guard never returned, and
  it kept the display awake all night. Fixed (caffeinate on /dev/null,
  started from the main shell).
- A check of that fix at 07:00 found the Mac unlocked and idle and opened
  Terminal and iTerm2 for about a minute (closed again). Terminal's test
  shell never started: Terminal types the `.command` path into a login
  shell with the user's own zsh setup, and oh-my-zsh's "update? [Y/n]"
  read its first character. The test now postpones that check and restores
  the file exactly afterwards.

## Run 5, 12 Dec (11 Dec, 23:30; first result)

Test app built from `meetings` as of 9 Dec (0.2.14x), Robin's paste and
cleanup settings, plain zsh 5.9. One dictation of 16.3 s, 25 words in 7
lines after the cleanup.

- **Terminal.app, Claude Code in Terminal.app: bug.** The instant paste
  ran: the raw draft (197 chars) went in 0.6–0.7 s after the stop, then the
  cleaned text (168 chars) was added after it instead of replacing it. The
  line held both texts (365 chars). Nothing ran on its own; Claude Code
  sent nothing.
- **Ghostty, Terminal.app with Secure Keyboard Entry on:** pasted once,
  cleaned, complete, nothing ran, 2.5 s from the stop.
- **Secure Keyboard Entry doesn't block Sokki's paste:** with it on (the
  system reported secure input active), the text arrived complete. Why the
  Terminal run with it on took the right path: secure input hides the
  field from Accessibility, so the readable check failed and the terminal
  check came first.
- **iTerm2:** not measured; the test shell didn't start (iTerm2 opened, the
  `.command` file didn't run).
- Secure Keyboard Entry and the oh-my-zsh update file were restored.

## Run 6, 12–13 Dec (no result)

Skipped: the screen was locked from 23:00 until the 03:00 limit.

## Run 7, 13–14 Dec (half a result)

Test app built from `meetings` with the fix (8579c6679). Same dictation.

- **The fix decides right:** Terminal.app, Claude Code in Terminal.app,
  Ghostty and Terminal.app with Secure Keyboard Entry all logged "Instant
  paste: not here (a terminal or code editor); pasting once, cleaned". No
  draft went in.
- **But nothing reached the terminals:** meanwhile `meetings` gave
  `SOKKI_TEST_PASTE=<ms>` a second meaning (`paste_tx`, a simulated app that
  reads the clipboard late and sends no keys). The night test set
  `SOKKI_TEST_PASTE=1`, so the test app sent no keys. Completeness and
  "nothing ran" could not be measured (0 executed trivially). Fixed in the
  test: it now sets `SOKKI_TEST_REAL_PASTE=1`, `test_mic::real_paste` reads
  only that, and the result script reports `paste=simulated(no-keys-sent)`
  if it happens again.
- **The cleanup put the list on one line** in 3 of 4 dictations (same WAV;
  "1. … 2. … 3. …" in one line, 7 lines in the fourth). In run 5 all of them
  had 7 lines. This is the cleanup model, not the terminal. Noted here as
  seen; not followed up in this test.
- iTerm2: the shell didn't start again (KNOWN_ISSUES N5).
- Secure Keyboard Entry 0 before and after; oh-my-zsh update file restored
  byte for byte.

## Run 8, 14–15 Dec (no result)

Skipped: the screen was locked from 23:00 until the 03:00 limit, as in
run 6. The Mac locks 5 min after the display sleeps (10 min idle), so by
23:00 it was locked. Since then the test can start early (21:30) with
`NOT_BEFORE=23:00`: from the first check on an unlocked screen it holds the
display awake (`caffeinate -d`), checking every 2 min until 23:00.

## Run 9, 15–16 Dec (result, fix verified in Terminal.app)

Started at 21:30 with `NOT_BEFORE=23:00`; the screen stayed unlocked and
awake, the run began at 23:00. Test app from `meetings` with the fix
(8579c6679), real paste (`SOKKI_TEST_REAL_PASTE=1`). All four dictations
came out of the cleanup as 7 lines.

- **Terminal.app: fixed.** "Instant paste: not here (a terminal or code
  editor)", pasted once, cleaned, 25/25 words, nothing ran, 2.63 s from the
  stop to the full text in the line.
- **Claude Code in Terminal.app:** same decision, pasted once (Sokki: 2.47 s,
  Ok), nothing sent (no session file). The text in Claude Code's input
  could not be read: reading the window through Accessibility came back
  empty (it did in run 5 too). The test now records Claude Code's terminal
  output with `script -qF` instead; checked next night.
- **Ghostty:** complete 25/25, nothing ran, 2.69 s.
- **Secure Keyboard Entry on:** complete 25/25, nothing ran, 2.61 s.
- iTerm2: the shell didn't start (N5). Secure Keyboard Entry 0 before and
  after; oh-my-zsh update file restored byte for byte.

## Results

Run 9, 16 Dec (numbers only, made-up text). Run 5's Terminal.app and Claude
Code rows (raw + cleaned text) are what the fix changed.

| Target | Front app | Complete | Words | Executed | Stop → text (s) | Sokki: paste result | Notice shown |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Terminal.app | Terminal | yes | 25/25 | 0 | 2.63 | pasted once, cleaned | none |
| iTerm2 | iTerm2 | not measured (shell didn't start) | | | | | |
| Ghostty | Ghostty | yes | 25/25 | 0 | 2.69 | pasted once, cleaned | none |
| Warp | nicht installiert – übersprungen | | | | | | |
| VS Code terminal | nicht installiert – übersprungen | | | | | | |
| Claude Code (Terminal.app) | Terminal | not readable (see run 9) | – | 0 (nothing sent) | 2.47 (Sokki) | pasted once, cleaned | none |
| Terminal.app, Secure Keyboard Entry on | Terminal | yes | 25/25 | 0 | 2.61 | pasted once, cleaned | none needed |

## Sources

- zsh bracketed paste (`zle_bracketed_paste`, default since 5.1):
  https://zsh.sourceforge.io/Doc/Release/Zsh-Line-Editor.html#Special-Widgets
- Warp without login: https://www.warp.dev/blog/lifting-login-requirement

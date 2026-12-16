#!/usr/bin/env bash
# Night test: dictating into terminals (3.12.2026, launch week: many early
# users are developers in a terminal). One made-up German dictation with a
# list, cleaned like Robin's (cleanup on), really pasted with Cmd+V by a test
# app (SOKKI_TEST_REAL_PASTE=1, src-tauri/src/test_mic.rs) into:
#   Terminal.app, iTerm2, Ghostty, Warp, the VS Code terminal, Claude Code
#   in Terminal.app, and Terminal.app with Secure Keyboard Entry on.
# Per target it records:
#   complete   the pasted text is in the shell's line editor, word for word
#   executed   lines that ran on their own (a zsh preexec hook logs every
#              command; with bracketed paste nothing may run)
#   seconds    stop of the dictation → text in the terminal
#   notice     what Sokki logged or raised when the paste did nothing
# Each terminal runs a plain zsh with its own ZDOTDIR (scripts below), never
# Robin's shell setup. Claude Code: its input is read from the window, and a
# submitted message shows as a new session file.
#
# Uses only the test app "Sokki Test Terminal" (org.sokki.test.speakers,
# which has Accessibility; its own data dir), never /Applications/Sokki.app.
# Build it first:
#   TEST_ID=org.sokki.test.speakers TEST_NAME="Sokki Test Terminal" \
#     scripts/test-dictation.sh --build
#
# Takes the front window and types into it: run ONLY at night. With
# WAIT_UNTIL=HH:MM it waits for the guards (idle ≥ 600 s, screen unlocked,
# no meeting recording/processing, no other night test), checking every
# 10 min, and prints SKIP when they still fail at that time.
#   scripts/night/test-terminal-dictation.sh            # all targets, now
#   ONLY="terminal iterm" scripts/night/test-terminal-dictation.sh
#   NOT_BEFORE=23:00 WAIT_UNTIL=03:00 scripts/night/test-terminal-dictation.sh
# Started early (say 21:30) with NOT_BEFORE, it keeps the unlocked screen
# awake until the run, so the Mac doesn't lock itself in between.
set -uo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
ID=org.sokki.test.speakers
NAME="Sokki Test Terminal"
TESTAPP="$HOME/Applications/$NAME.app"
DATA="$HOME/Library/Application Support/$ID"
LOG="$HOME/Library/Logs/$ID/sokki.log"
REAL="$HOME/Library/Application Support/org.sokki.app"
evals="${SOKKI_EVALS:-$HOME/sokki-evals}"
out="${OUT:-$evals/runs/night/terminal-dictation-$(date +%Y%m%d-%H%M)}"
mkdir -p "$out"
exec > >(tee -a "$out/run.log") 2>&1
TARGETS="${ONLY:-terminal iterm ghostty warp vscode claude secure}"

# ---- guards -----------------------------------------------------------------
locked_bin="${TMPDIR:-/tmp}/sokki-screen-locked"
[ -x "$locked_bin" ] || swiftc -O "$root/scripts/night/screen_locked.swift" -o "$locked_bin"
# Holds the display awake while the screen is unlocked, so it doesn't sleep
# and lock while the test waits for an idle Mac or runs (macOS locks 5 min
# after the display sleeps on this Mac).
awake_pid=""
keep_awake() {
  [ -n "$awake_pid" ] && kill -0 "$awake_pid" 2>/dev/null && return
  # Its own fds on /dev/null: started inside $(…) it held the pipe open and
  # the script hung on it (night of 10.12., 23:00 until killed at 07:00).
  caffeinate -d -i -w $$ </dev/null >/dev/null 2>&1 & awake_pid=$!
}
guard_fail() {
  local idle
  # NOT_BEFORE=HH:MM: not in the evening, when a short break looks idle.
  if [ -n "${NOT_BEFORE:-}" ] && [ "$(date +%H)" -ge 12 ] && [ "$(date +%H%M)" -lt "${NOT_BEFORE/:/}" ]; then
    echo "before $NOT_BEFORE"; return 0
  fi
  if [ "$("$locked_bin")" = 1 ]; then echo "screen locked"; return 0; fi
  idle=$(ioreg -c IOHIDSystem | awk '/HIDIdleTime/ {print int($NF/1e9); exit}')
  [ "${idle:-0}" -ge 600 ] || { echo "idle ${idle}s < 600s"; return 0; }
  if grep -q '"kind": *"\(recording\|processing\)"' "$REAL/meetings/index.json" 2>/dev/null; then
    echo "a meeting records or processes"; return 0
  fi
  local others
  # Not this script: its subshells (tee, command substitutions) carry its
  # command line too, and $$ names only the parent (night of 4.12.: the run
  # waited on itself until 03:00).
  others=$(pgrep -fl 'scripts/night/test-' | grep -v 'test-terminal-dictation' | cut -d' ' -f1 | tr '\n' ' ' || true)
  [ -z "$others" ] || { echo "another night test runs (pid $others)"; return 0; }
  return 1
}
if [ -n "${WAIT_UNTIL:-}" ]; then
  while why=$(guard_fail); do
    # In this shell, not in guard_fail's subshell: awake_pid must persist.
    # Before NOT_BEFORE too, as soon as the screen is unlocked: runs 6 and 8
    # (12. and 14.12.) found it locked all night, because the display slept
    # and locked before the test started. Start the script an hour early
    # with NOT_BEFORE and it holds the screen from then on.
    case $why in
      "screen locked") ;;
      before*) [ "$("$locked_bin")" = 1 ] || keep_awake;;
      *) keep_awake;;
    esac
    if [ "$(date +%H%M)" -ge "${WAIT_UNTIL/:/}" ] && [ "$(date +%H)" -lt 12 ]; then
      echo "SKIP: $why at $(date +%H:%M)"; exit 3
    fi
    echo "$(date +%H:%M) waiting: $why"
    # Before NOT_BEFORE every 2 min: the display sleeps after 10 min idle.
    case $why in before*) sleep 120;; *) sleep 600;; esac
  done
elif why=$(guard_fail) && [ -z "${FORCE:-}" ]; then
  echo "SKIP: $why (FORCE=1 to run anyway)"; exit 3
fi
keep_awake
[ -d "$TESTAPP" ] || { echo "FAIL: no $TESTAPP; build it (see the header)"; exit 1; }
if strings "$TESTAPP/Contents/MacOS/sokki" | grep -q /usr/bin/tccutil; then
  echo "FAIL: the test app contains tccutil; rebuild it"; exit 1
fi
# The speech model (Robin's choice, shared Hugging Face cache): a missing
# model would make every target look like a paste failure.
model=$(jq -r '.settings.selected_model' "$REAL/settings_store.json")
if [ -z "$(find "$HOME/.cache/huggingface/hub" -name "$(basename "$model")" 2>/dev/null | head -1)" ]; then
  echo "FAIL: speech model $(basename "$model") is missing"; exit 1
fi
echo "Run $(date '+%F %T'), out: $out, targets: $TARGETS"

# ---- the dictation ----------------------------------------------------------
# Made-up text. "echo sokki test" is the harmless line the brief asks for;
# the preexec hook catches any line that runs, whatever its text.
say -v Anna -o "$out/say.aiff" "Notizen für den Umzug am Samstag. Erstens: Kartons im Keller zählen. \
Zweitens: den Transporter bei der Vermietung abholen. Drittens: echo sokki test. \
Viertens: die Pflanzen vorher gießen. Fünftens: Schlüssel beim Hausmeister abgeben."
afconvert -f WAVE -d LEI16@16000 -c 1 "$out/say.aiff" "$out/say.wav"
len=$(afinfo "$out/say.wav" | awk '/estimated duration/ {print $3}')
hold=$(echo "$len + 1" | bc)

# The test app's settings: Robin's paste and cleanup settings, nothing that
# reaches outside it.
mkdir -p "$DATA"
jq '.settings.onboarding_completed = true
  | .settings.dictation_cleanup_enabled = true
  | .settings.dictation_cleanup_cli = false
  | .settings.start_hidden = true | .settings.autostart_enabled = false
  | .settings.update_checks_enabled = false | .settings.show_tray_icon = false
  | .settings.meetings.detection_enabled = false
  | .settings.meetings.phone_link_enabled = false' \
  "$REAL/settings_store.json" > "$DATA/settings_store.json"
for f in gemma-4-E4B-it-Q4_K_M.gguf mtp-gemma-4-E4B-it.gguf; do
  if [ -f "$REAL/meeting-models/llm/$f" ] && [ ! -f "$DATA/meeting-models/llm/$f" ]; then
    mkdir -p "$DATA/meeting-models/llm"; ln "$REAL/meeting-models/llm/$f" "$DATA/meeting-models/llm/"
  fi
done

quit_test_app() {
  pkill -TERM -f "^$TESTAPP/Contents/MacOS/" 2>/dev/null || return 0
  for _ in $(seq 1 10); do pgrep -f "^$TESTAPP/Contents/MacOS/" >/dev/null || return 0; sleep 0.5; done
  pkill -KILL -f "^$TESTAPP/Contents/MacOS/" 2>/dev/null || true
}

# ---- the shell every terminal runs ------------------------------------------
zd="$out/zdotdir"
mkdir -p "$zd"
cat > "$zd/.zshrc" <<'ZSH'
# Plain zsh for the terminal dictation test: logs every command that runs
# and the line editor's text with the time it changed.
unsetopt BEEP
HISTFILE="$SOKKI_T/hist-$SOKKI_APP"
PS1='sokki-test %# '
zmodload zsh/datetime
autoload -Uz add-zsh-hook
_sokki_preexec() { print -r -- "$EPOCHREALTIME $1" >> "$SOKKI_T/exec-$SOKKI_APP.txt" }
add-zsh-hook preexec _sokki_preexec
typeset -g _sokki_last=''
zle-line-pre-redraw() {
  [[ "$BUFFER" == "$_sokki_last" ]] && return
  _sokki_last="$BUFFER"
  print -rn -- "$BUFFER" > "$SOKKI_T/buf-$SOKKI_APP.txt"
  print -r -- "$EPOCHREALTIME ${#BUFFER}" >> "$SOKKI_T/buf-$SOKKI_APP.t"
}
zle -N zle-line-pre-redraw
# The test ends the shell by creating done-<app>; a clean exit closes the
# window (no AppleEvents to the terminal needed).
TMOUT=1
TRAPALRM() { [[ -e "$SOKKI_T/done-$SOKKI_APP" ]] && exit 0 }
tty > "$SOKKI_T/tty-$SOKKI_APP"
print -r -- "$EPOCHREALTIME" > "$SOKKI_T/ready-$SOKKI_APP"
ZSH
shell_cmd() { echo "/usr/bin/env ZDOTDIR=$zd SOKKI_T=$out SOKKI_APP=$1 /bin/zsh -i"; }

front_app() {
  osascript -e 'tell application "System Events" to get bundle identifier of first application process whose frontmost is true' 2>/dev/null
}
wait_file() { for _ in $(seq 1 "$2"); do [ -e "$1" ] && return 0; sleep 0.5; done; return 1; }
kill_tty() { [ -n "${1:-}" ] && pkill -KILL -t "${1#/dev/}" 2>/dev/null; true; }

# ---- openers: each opens a window running the test shell, prints a handle --
# Terminal.app and iTerm2 open a .command file: no AppleEvents, which macOS
# refuses for an agent at night (4.12.2026: T3 Code → Terminal denied).
command_file() {  # target, command line
  local f="$out/open-$1.command"
  printf '#!/bin/zsh\n%s\nexit 0\n' "$2" > "$f"; chmod +x "$f"; echo "$f"
}
end_shell() {  # target: the test shell exits by itself (TRAPALRM)
  touch "$out/done-$1"; sleep 2
  local tty; tty=$(cat "$out/tty-$1" 2>/dev/null)
  [ -n "$tty" ] && pkill -KILL -t "${tty#/dev/}" 2>/dev/null; true
}
open_terminal() { open -a Terminal "$(command_file "$1" "$(shell_cmd "$1")")"; echo "$1"; }
close_terminal() { end_shell "$1"; }
iterm_was=$(pgrep -x iTerm2 >/dev/null && echo 1 || echo 0)
open_iterm() {
  defaults write com.googlecode.iterm2 SUEnableAutomaticChecks -bool false
  defaults write com.googlecode.iterm2 PromptOnQuit -bool false
  defaults write com.googlecode.iterm2 OnlyWhenMoreTabs -bool false
  open -a iTerm "$(command_file "$1" "$(shell_cmd "$1")")"; echo "$1"
}
close_iterm() {
  end_shell "$1"
  [ "$iterm_was" = 1 ] || pkill -TERM -x iTerm2 2>/dev/null || true
}
open_ghostty() {
  # A new Ghostty process of its own; quit afterwards by its pid.
  local before; before=$(pgrep -x ghostty | sort)
  open -na Ghostty --args --confirm-close-surface=false --quit-after-last-window-closed=true \
    -e /usr/bin/env "ZDOTDIR=$zd" "SOKKI_T=$out" "SOKKI_APP=$1" /bin/zsh -i
  sleep 2
  comm -13 <(echo "$before") <(pgrep -x ghostty | sort) | head -1
}
close_ghostty() { [ -n "$1" ] && kill -TERM "$1" 2>/dev/null; true; }
warp_was=$(pgrep -x stable >/dev/null && echo 1 || echo 0)
open_warp() {
  # Warp runs the login shell; ZDOTDIR from its environment brings the hooks.
  open -a Warp --env "ZDOTDIR=$zd" --env "SOKKI_T=$out" --env "SOKKI_APP=$1"
  echo warp
}
close_warp() { [ "$warp_was" = 1 ] || osascript -e 'tell application "Warp" to quit' >/dev/null 2>&1 || true; }
open_vscode() {
  # A VS Code of its own (own user data dir), its folder runs the test shell
  # as a task terminal on open, focused.
  local ws="$out/vscode-ws" ud="$out/vscode-user"
  mkdir -p "$ws/.vscode" "$ud/User"
  cat > "$ud/User/settings.json" <<JSON
{"security.workspace.trust.enabled": false, "task.allowAutomaticTasks": "on",
 "workbench.startupEditor": "none", "telemetry.telemetryLevel": "off",
 "update.mode": "none", "window.restoreWindows": "none"}
JSON
  cat > "$ws/.vscode/tasks.json" <<JSON
{"version": "2.0.0", "tasks": [{"label": "sokki-test-shell", "type": "process",
  "command": "/bin/zsh", "args": ["-i"],
  "options": {"env": {"ZDOTDIR": "$zd", "SOKKI_T": "$out", "SOKKI_APP": "$1"}},
  "isBackground": true, "problemMatcher": [],
  "presentation": {"focus": true, "panel": "dedicated", "reveal": "always"},
  "runOptions": {"runOn": "folderOpen"}}]}
JSON
  "/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code" \
    --user-data-dir "$ud" --extensions-dir "$out/vscode-ext" --new-window "$ws" >/dev/null 2>&1 &
  echo "$ud"
}
close_vscode() { pkill -TERM -f -- "--user-data-dir $1" 2>/dev/null; true; }

# ---- Secure Keyboard Entry (Terminal.app) -----------------------------------
secure_before=$(defaults read com.apple.Terminal SecureKeyboardEntry 2>/dev/null || echo 0)
toggle_secure() {
  osascript -e 'tell application "System Events" to tell process "Terminal"
    set m to menu 1 of menu bar item 2 of menu bar 1
    click (first menu item of m whose name contains "ecure Keyboard" or name contains "ichere Tastatur")
  end tell' >/dev/null
  sleep 1
}
secure_now() { ioreg -l -w 0 | grep -q kCGSSessionSecureInputPID && echo 1 || echo 0; }
restore_secure() {
  local now; now=$(defaults read com.apple.Terminal SecureKeyboardEntry 2>/dev/null || echo 0)
  if [ "$now" != "$secure_before" ] && pgrep -x Terminal >/dev/null; then
    open -a Terminal; sleep 1
    toggle_secure
    now=$(defaults read com.apple.Terminal SecureKeyboardEntry 2>/dev/null || echo 0)
  fi
  echo "Secure Keyboard Entry: before $secure_before, after $now"
  [ "$now" = "$secure_before" ] || echo "FAIL: Secure Keyboard Entry not restored"
}
# Terminal.app types the .command's path into a login shell running the
# user's own zsh setup. oh-my-zsh's "update? [Y/n]" read the first character
# of it (11.12.: "/" eaten, file not found). Postpone the check during the
# test and put the file back exactly afterwards.
omz_file="$HOME/.oh-my-zsh/cache/.zsh-update"
if [ -f "$omz_file" ]; then
  cp -p "$omz_file" "$out/zsh-update.orig"
  echo "LAST_EPOCH=$(( $(date +%s) / 86400 ))" > "$omz_file"
fi
restore_omz() {
  [ -f "$out/zsh-update.orig" ] || return 0
  cp -p "$out/zsh-update.orig" "$omz_file"
  cmp -s "$out/zsh-update.orig" "$omz_file" && echo "oh-my-zsh update check: restored" \
    || echo "FAIL: oh-my-zsh update check not restored"
}
trap 'quit_test_app; restore_secure; restore_omz' EXIT

# ---- one dictation ----------------------------------------------------------
dictate() {
  quit_test_app; sleep 1
  from=$(($(stat -f %z "$LOG" 2>/dev/null || echo 0) + 1))
  open -g --env SOKKI_TEST_MIC="$out/say.wav" --env SOKKI_TEST_HOLD_S="$hold" \
    --env SOKKI_TEST_REAL_PASTE=1 -a "$TESTAPP"
  for _ in $(seq 1 $(( (${hold%.*} + 120) * 2 ))); do
    tail -c +"$from" "$LOG" 2>/dev/null | grep -q "Test mode, paste returned\|Test mode, paste outcome\|Test mode, not pasted" && break
    sleep 0.5
  done
  sleep 3  # the terminal draws the text
  tail -c +"$from" "$LOG" > "$out/log-$1.txt"
  quit_test_app
}

claude_dir="$out/claude-cwd"
claude_proj="$HOME/.claude/projects/$(echo "$claude_dir" | sed 's|[/.]|-|g')"

run() {
  local t=$1 h="" app="$1"
  rm -f "$out"/{buf,exec,ready,done,tty}-"$t"*
  echo "== $t"
  case $t in
    terminal) h=$(open_terminal "$t");;
    iterm) [ -d /Applications/iTerm.app ] || { echo "RESULT $t skipped=not installed"; return; }
           h=$(open_iterm "$t");;
    ghostty) [ -d /Applications/Ghostty.app ] || { echo "RESULT $t skipped=not installed"; return; }
             h=$(open_ghostty "$t");;
    warp) [ -d /Applications/Warp.app ] || { echo "RESULT $t skipped=not installed"; return; }
          h=$(open_warp "$t");;
    vscode) [ -d "/Applications/Visual Studio Code.app" ] || { echo "RESULT $t skipped=not installed"; return; }
            h=$(open_vscode "$t");;
    secure)
      h=$(open_terminal "$t")
      wait_file "$out/ready-$t" 30
      [ "$(defaults read com.apple.Terminal SecureKeyboardEntry 2>/dev/null || echo 0)" = 1 ] || toggle_secure
      echo "secure input active: $(secure_now)";;
    claude)
      mkdir -p "$claude_dir"
      open -a Terminal "$(command_file claude "cd '$claude_dir' && tty > '$out/tty-claude' && script -qF '$out/typescript-claude' claude --model haiku --permission-mode plan")"
      h=claude
      sleep 12;;
  esac
  if [ "$t" != claude ] && ! wait_file "$out/ready-$t" 60; then
    echo "RESULT $t skipped=shell did not start (front: $(front_app))"
    "close_${t/secure/terminal}" "$h" 2>/dev/null || true
    [ "$t" = claude ] || true
    return
  fi
  sleep 2
  local front; front=$(front_app)
  echo "front app: $front"
  dictate "$t"
  if [ "$t" = claude ]; then
    # The front Terminal window's text, through Accessibility (System Events).
    osascript -e 'tell application "System Events" to tell process "Terminal" to get value of text area 1 of scroll area 1 of window 1' \
      > "$out/screen-claude.txt" 2>/dev/null || true
  fi
  if [ "$t" = secure ]; then
    echo "secure input active after: $(secure_now)"
    toggle_secure  # off again (restore_secure checks it at the end)
  fi
  case $t in
    terminal|secure|claude) close_terminal "$h";;
    iterm) close_iterm "$h";;
    ghostty) close_ghostty "$h";;
    warp) close_warp "$h";;
    vscode) close_vscode "$h";;
  esac
  python3 -I "$root/scripts/night/terminal_dictation_result.py" "$out" "$t" "$front" "$claude_proj"
  sleep 2
}

for t in $TARGETS; do run "$t"; done
echo
grep -h "^RESULT" "$out/run.log" | tee "$out/results.txt"
if grep -q "executed=[1-9]" "$out/results.txt"; then
  echo "FAIL: a dictation ran as a command (see $out)"; exit 2
fi
echo "DONE (details in $out)"

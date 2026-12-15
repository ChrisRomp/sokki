#!/bin/bash
# sokki-omarchy-setup against stand-ins for Omarchy's commands, in the Arch
# container (no desktop): the menu rows, the omarchy update hook, the keys,
# and that the user's own menu rows survive setup, an upgrade's refresh and
# --remove. The VM run (packaging/omarchy/vm-test) checks the real shell.
#
#   docker run --rm -v <repo>:/src -w /src sokki-build:arch bash packaging/docker/setup-test.sh
set -euo pipefail

SRC=$(cd "$(dirname "$0")/../.." && pwd)
SETUP="$SRC/packaging/omarchy/bin/sokki-omarchy-setup"
fails=0
step() { printf '\n== %s\n' "$*"; }
ok() { echo "  ok    $*"; }
bad() { echo "  FAIL  $*"; fails=$((fails + 1)); }

# Setup refuses root, so as a normal user.
if (( EUID == 0 )); then
  # Docker blocks Landlock, so pacman's download sandbox can't start.
  grep -q '^DisableSandbox' /etc/pacman.conf || sed -i 's/^\[options\]$/[options]\nDisableSandbox/' /etc/pacman.conf
  command -v jq >/dev/null || pacman -Sy --noconfirm --needed jq >/dev/null
  id tester &>/dev/null || useradd -m tester
  exec runuser -u tester -- bash "$0" "$@"
fi

home=$(mktemp -d)
stubs=$(mktemp -d)
export HOME=$home XDG_CONFIG_HOME=$home/.config XDG_RUNTIME_DIR=$home/run
mkdir -p "$XDG_RUNTIME_DIR"
# Omarchy's commands, recording their calls; hyprctl binds nothing.
for cmd in omarchy-shell omarchy-bar omarchy-restart-hyprctl omarchy-restart-shell \
  omarchy-plugin-disable omarchy-dictation-use systemctl sokki; do
  printf '#!/bin/bash\necho "%s $*" >>"%s/calls"\n' "$cmd" "$stubs" >"$stubs/$cmd"
done
printf '#!/bin/bash\n[[ $1 == binds ]] && echo "[]"\n' >"$stubs/hyprctl"
chmod +x "$stubs"/*
export PATH="$stubs:$PATH" SOKKI_OMARCHY_PLUGIN="$SRC/packaging/omarchy/plugin"
menu=$XDG_CONFIG_HOME/omarchy/extensions/omarchy-menu.jsonc
hook=$HOME/.config/omarchy/hooks/post-update.d/sokki
bindings=$XDG_CONFIG_HOME/hypr/bindings.lua

# The menu's JSONC as JSON: whole-line comments out, trailing commas out.
menu_json() {
  sed -e '/^[[:space:]]*\/\//d' "$menu" | tr '\n' ' ' | sed -e 's/,[[:space:]]*}/}/g' | jq -c .
}
rows() { menu_json | jq -r 'keys[]' | sort | tr '\n' ' '; }

step "1. Setup with the user's own menu rows already there"
mkdir -p "${menu%/*}"
cat >"$menu" <<'EOF'
{
  "trigger.mine": {"label":"Mine","action":"true"},
  "install.ai.desktop.other": {"label":"Other","action":"true"}
}
EOF
bash "$SETUP" >/dev/null
want="install.ai.desktop.other install.ai.desktop.sokki remove.ai.desktop.sokki setup.config.sokki setup.default.dictation.sokki trigger.capture.meeting trigger.capture.meeting-notes trigger.capture.meeting-stop trigger.mine "
[[ $(rows) == "$want" ]] && ok "menu parses, with Sokki's rows and the user's" || bad "rows: $(rows)"
[[ -x $hook ]] && grep -q 'sokki update --with-omarchy' "$hook" && ok "post-update hook: $hook" || bad "no update hook"
grep -q 'SUPER + CTRL + M' "$bindings" && ok "keys in bindings.lua" || bad "no keys"

step "2. Setup again changes nothing"
before=$(cat "$menu" "$hook" "$bindings")
bash "$SETUP" >/dev/null
[[ $(cat "$menu" "$hook" "$bindings") == "$before" ]] && ok "same files" || bad "files changed on a second run"

step "3. An older Sokki's rows are replaced at the service's start (--refresh)"
# The rows 0.2.155 and earlier wrote: three capture rows and the dictation row.
awk '/^  "(setup\.config|install\.ai\.desktop|remove\.ai\.desktop)\.sokki"/ { next } { print }' "$menu" >"$menu.old"
cat "$menu.old" >"$menu" && rm "$menu.old"
[[ $(rows) != "$want" ]] && ok "made it the old block: $(menu_json | jq -r 'keys | length') rows" || bad "the old block was not made"
rm -f "$hook"
mkdir -p "$HOME/.config/omarchy/plugins/sokki.meetings"
bash "$SETUP" --refresh >/dev/null
[[ $(rows) == "$want" ]] && ok "rows current again, the user's kept" || bad "rows after refresh: $(rows)"
[[ $(grep -c 'sokki: begin' "$menu") == 1 ]] && ok "one Sokki block" || bad "$(grep -c 'sokki: begin' "$menu") Sokki blocks"
[[ -x $hook ]] && ok "hook back" || bad "refresh did not add the hook"

step "4. After an update (--after-update) the shell restarts only for a changed plugin"
copy=$HOME/.config/omarchy/plugins/sokki.meetings
: >"$stubs/calls"
bash "$SETUP" --after-update >/dev/null
! grep -q omarchy-restart-shell "$stubs/calls" && ok "plugin unchanged: no restart" || bad "restarted for an unchanged plugin"
echo "// an older version" >>"$copy/Service.qml"
bash "$SETUP" --after-update >/dev/null
[[ $(grep -c omarchy-restart-shell "$stubs/calls") == 1 ]] && diff -rq "$SOKKI_OMARCHY_PLUGIN" "$copy" >/dev/null &&
  ok "plugin changed: new copy, shell restarted once" || bad "after-update: $(grep -c omarchy-restart-shell "$stubs/calls") restarts"
echo "// an older version" >>"$copy/Service.qml"
: >"$stubs/calls"
bash "$SETUP" --refresh >/dev/null
! grep -q omarchy-restart-shell "$stubs/calls" && diff -rq "$SOKKI_OMARCHY_PLUGIN" "$copy" >/dev/null &&
  ok "the service's own start (--refresh): new copy, no restart" || bad "--refresh restarted the shell"

step "5. --remove takes out Sokki's rows, hook and keys, nothing else"
bash "$SETUP" --remove >/dev/null
[[ $(rows) == "install.ai.desktop.other trigger.mine " ]] && ok "only the user's rows left" || bad "rows after remove: $(rows)"
[[ ! -e $hook ]] && ok "hook gone" || bad "hook still there"
! grep -q 'sokki' "$bindings" && ok "keys gone" || bad "keys still there"

step "6. --dictation keeps the previous engine's output out of setup's"
# Superwhisper's stop prints a long JSON line (VM, 15 Dec 2026).
printf '#!/bin/bash\necho "omarchy-dictation-use $*" >>"%s/calls"\necho "{\\"state\\":\\"stopped\\"}"\n' "$stubs" >"$stubs/omarchy-dictation-use"
out=$(bash "$SETUP" --dictation)
grep -q 'omarchy-dictation-use sokki' "$stubs/calls" && ok "made Sokki the dictation engine" || bad "omarchy-dictation-use not called"
[[ $out != *'{'* ]] && ok "no JSON in setup's output" || bad "setup printed: $out"

step "7. The dictation installer's notification has its title"
# Omarchy's omarchy-notification-send takes a value after -g (a glyph); a
# missing glyph made -g swallow the title (VM, 15 Dec 2026). The stand-in
# parses the flags the same way and records title and body.
printf '#!/bin/bash\nexit 1\n' >"$stubs/omarchy-cmd-missing"
printf '#!/bin/bash\necho "$1"\n' >"$stubs/omarchy-i18n"
printf '#!/bin/bash\ntrue\n' >"$stubs/sokki-omarchy-setup"
cat >"$stubs/omarchy-notification-send" <<STUB
#!/bin/bash
pos=()
while (( \$# )); do
  case \$1 in
    -g|--glyph) echo "glyph=\$2" >>"$stubs/notify"; shift 2 ;;
    --app-name|-t|-u) shift 2 ;;
    *) pos+=("\$1"); shift ;;
  esac
done
printf 'title=%s\nbody=%s\n' "\${pos[0]}" "\${pos[1]}" >>"$stubs/notify"
STUB
chmod +x "$stubs"/*
bash "$SRC/packaging/omarchy/bin/omarchy-install-dictation-sokki" >/dev/null
grep -qx 'title=Sokki Dictation Ready' "$stubs/notify" && ok "title: Sokki Dictation Ready" || bad "notification: $(tr '\n' ' ' <"$stubs/notify")"
grep -qx 'body=dictation.hint' "$stubs/notify" && ok "body: the hint" || bad "body: $(grep body= "$stubs/notify")"
[[ $(grep glyph= "$stubs/notify") != "glyph=" && $(grep glyph= "$stubs/notify") != "glyph=Sokki Dictation Ready" ]] &&
  ok "a glyph after -g" || bad "glyph: $(grep glyph= "$stubs/notify")"

printf '\n%s\n' "$( ((fails)) && echo "$fails FAILED" || echo "all passed")"
exit $((fails > 0))

#!/bin/bash
# Installs (or updates) Sokki on Omarchy:
#
#   curl -fsSL https://sokki.org/omarchy | bash
#   curl -fsSL https://sokki.org/omarchy | bash -s -- --dictation      # Sokki for Alt + Space, no question
#   curl -fsSL https://sokki.org/omarchy | bash -s -- --no-dictation   # leave Alt + Space as it is
#   curl -fsSL https://sokki.org/omarchy | bash -s -- --no-llm      # no Ollama, no summaries
#
# Until sokki.org/omarchy is live, the same file is at
# https://raw.githubusercontent.com/feynnon/sokki/main/packaging/omarchy/install.sh
#
# Installs the sokki-bin package (from your configured repositories, else
# the AUR, else built from the newest GitHub release with Linux files), sets Sokki up for you
# with sokki-omarchy-setup, and downloads the speech models.
set -euo pipefail

REPO="feynnon/sokki"
PACKAGE="sokki-bin"

say() { printf '\033[1m%s\033[0m\n' "$*"; }
fail() { printf '\033[31m%s\033[0m\n' "$*" >&2; exit 1; }

in_aur() {
  curl -fsS --connect-timeout 10 "https://aur.archlinux.org/rpc/v5/info?arg%5B%5D=$PACKAGE" 2>/dev/null |
    jq -e '.resultcount > 0' >/dev/null 2>&1
}

# The newest release that already has this machine's Linux files: a release
# gets them ~8 minutes after it is made, so "latest" can be one without.
newest_linux_release() {
  curl -fsSL --connect-timeout 10 "https://api.github.com/repos/$REPO/releases?per_page=10" |
    jq -r --arg arch "$(uname -m)" '
      [.[] | select(.draft == false and .prerelease == false)
           | (.tag_name | ltrimstr("v")) as $v
           | select([.assets[].name] | index("PKGBUILD") and index("sokki-\($v)-linux-\($arch).tar.gz"))
           | .tag_name] | first // empty'
}

# makepkg with the PKGBUILD attached to that release; it downloads the
# release tarball and checks it against the checksums in that PKGBUILD.
build_from_release() {
  local tag
  tag=$(newest_linux_release) || true
  [[ -n $tag ]] || fail "No Linux release found at https://github.com/$REPO/releases"
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  say "Downloading Sokki ${tag#v}…"
  curl -fsSL "https://github.com/$REPO/releases/download/$tag/PKGBUILD" -o "$tmp/PKGBUILD"
  curl -fsSL "https://github.com/$REPO/releases/download/$tag/$PACKAGE.install" -o "$tmp/$PACKAGE.install"
  # Build only, then pacman -U, which brings the dependencies too: makepkg
  # -si runs `sudo -k pacman` for each, so it asks for the password once for
  # the dependencies and again for the package. -d (skip the dependency
  # check) only when one is missing, since it prints a warning.
  local deps nodeps=()
  deps=$(cd "$tmp" && makepkg --printsrcinfo | sed -n "s/^[[:space:]]*depends\(_$(uname -m)\)\{0,1\} = //p")
  # shellcheck disable=SC2086 # one dependency per word
  pacman -T $deps >/dev/null || nodeps=(-d)
  (cd "$tmp" && makepkg "${nodeps[@]}" --noconfirm) || fail "makepkg could not build Sokki ${tag#v}"
  local packages=()
  mapfile -t packages < <(cd "$tmp" && makepkg --packagelist | while read -r p; do [[ -f $p ]] && echo "$p"; done)
  (( ${#packages[@]} )) || fail "makepkg built no package"
  sudo pacman -U --needed --noconfirm "${packages[@]}"
}

# packaging/docker/update-test.sh loads the functions above and runs them.
[[ ${SOKKI_INSTALL_FUNCTIONS_ONLY:-} == 1 ]] && return 0

[[ $(uname -s) == "Linux" && -f /etc/arch-release ]] || fail "This installer is for Omarchy. For the Mac app, see https://sokki.org"
command -v omarchy-shell >/dev/null || fail "Sokki needs Omarchy 4 (omarchy-shell was not found)."
(( EUID != 0 )) || fail "Run this as yourself, not as root."
case "$(uname -m)" in
  x86_64 | aarch64) ;;
  *) fail "Sokki is built for x86_64 and aarch64, not $(uname -m)." ;;
esac

if pacman -Qq sokki-git &>/dev/null; then
  say "sokki-git is installed; leaving it as it is."
elif pacman -Si "$PACKAGE" &>/dev/null; then
  say "Installing $PACKAGE…"
  if pacman -Qq "$PACKAGE" &>/dev/null; then
    sudo pacman -S --needed --noconfirm "$PACKAGE"
  else
    omarchy-pkg-add "$PACKAGE"
  fi
elif in_aur; then
  say "Installing $PACKAGE from the AUR…"
  if pacman -Qq "$PACKAGE" &>/dev/null; then
    yay -S --needed --noconfirm "$PACKAGE"
  else
    omarchy-pkg-aur-add "$PACKAGE"
  fi
else
  build_from_release
fi

say "Setting Sokki up…"
setup_args=()
for a in "$@"; do [[ $a == --no-llm || $a == --no-dictation ]] || setup_args+=("$a"); done

# Dictation: Omarchy has one engine for Alt + Space (Superwhisper by default
# since 4.5). Ask whether Sokki should be it, unless the flags say; through
# `curl | bash` the question goes to the terminal, not the script's stdin.
# Without a terminal (a script), the current engine stays.
current_engine() { cat "${XDG_CONFIG_HOME:-$HOME/.config}/omarchy/defaults/dictation" 2>/dev/null || true; }
if [[ " $* " != *" --dictation "* && " $* " != *" --no-dictation "* && $(current_engine) != sokki ]] &&
  { : </dev/tty; } 2>/dev/null; then
  engine=$(current_engine)
  printf '\033[1mUse Sokki for dictation (Alt + Space, or hold Right Alt)%s? [Y/n] \033[0m' \
    "${engine:+ instead of $engine}"
  read -r answer </dev/tty || answer=n
  [[ $answer =~ ^[Nn] ]] || setup_args+=(--dictation)
fi
sokki-omarchy-setup "${setup_args[@]}"

# Summaries come from a local model through Ollama. Omarchy's own Ollama
# install picks the CPU-only package unless CUDA or ROCm is already there, so
# on AMD and Intel graphics we install the Vulkan build, and switch on
# integrated AMD GPUs, which Ollama otherwise skips. An Ollama that is
# already installed is left as it is (`sokki doctor` says what to change).
install_ollama() {
  local vendors pkg
  vendors=$(cat /sys/class/drm/card*/device/vendor 2>/dev/null | sort -u)
  if grep -q 0x10de <<<"$vendors"; then pkg=ollama-cuda; else pkg=ollama-vulkan; fi
  say "Installing Ollama ($pkg) for summaries…"
  omarchy-pkg-add "$pkg"
  if grep -q 0x1002 <<<"$vendors"; then
    sudo mkdir -p /etc/systemd/system/ollama.service.d
    printf '[Service]\nEnvironment=OLLAMA_IGPU_ENABLE=1\n' |
      sudo tee /etc/systemd/system/ollama.service.d/sokki-igpu.conf >/dev/null
    sudo systemctl daemon-reload
  fi
  sudo systemctl enable --now ollama
}
if [[ " $* " != *" --no-llm "* ]] && ! command -v ollama >/dev/null; then
  install_ollama
fi

if command -v ollama >/dev/null; then
  say "Downloading the speech models and the summary model…"
else
  say "Downloading the speech models…"
fi
sokki models install

sokki doctor || true

say "Done. Sokki asks when a call starts; Super + Ctrl + M shows your meetings."

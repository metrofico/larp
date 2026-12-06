#!/usr/bin/env bash
# One step from a fresh clone to the title running: what is missing is
# installed, larp.exe is built if a source changed, the Proton prefix is made
# once, the game's folder is asked for once, and the title is started. Every
# step is one of the scripts beside this one; a later run does only what is
# still to do.
#
#   ./linux/play.sh                 # everything, then play
#   ./linux/play.sh --no-run        # everything but starting the title
#   ./linux/play.sh -- <args>       # the rest goes to linux/run.sh
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
# shellcheck source=/dev/null
source "$SCRIPT_DIR/common.sh"
REPO_ROOT="$(larp_repo_root)"
cd "$REPO_ROOT"

# cargo-xwin and the Rust proxies live here, and a login shell may not have it.
export PATH="$HOME/.cargo/bin:$PATH"

RUN=1
RUN_ARGS=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-run) RUN=0; shift ;;
    -h|--help) sed -n '2,10p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
    --) shift; RUN_ARGS+=("$@"); break ;;
    *) RUN_ARGS+=("$1"); shift ;;
  esac
done

say() { printf '\n== %s\n' "$*"; }

# 1. System packages: only pacman is done for the user; the other distros'
#    lists are in docs/linux.md.
missing=()
need() { command -v "$1" >/dev/null 2>&1 || missing+=("$2"); }
need rustup rustup
need clang-cl clang
need lld-link lld
need dxc directx-shader-compiler
need umu-run umu-launcher
need winetricks winetricks
need cabextract cabextract
if [[ "${#missing[@]}" -gt 0 ]]; then
  if command -v pacman >/dev/null 2>&1; then
    say "Installing with pacman (asks for your password): ${missing[*]}"
    # With -Syu: a package database older than the mirrors answers 404.
    sudo pacman -Syu --needed "${missing[@]}"
  else
    printf 'error: missing: %s\nInstall them as docs/linux.md lists for your distribution, then run this again.\n' "${missing[*]}" >&2
    exit 1
  fi
fi

# 2. The project's Rust and cargo-xwin, in the user's home.
CHANNEL="$(larp_toolchain_channel "$REPO_ROOT")"
if ! rustup run "$CHANNEL" rustc --version >/dev/null 2>&1 \
  || ! rustup target list --toolchain "$CHANNEL" --installed 2>/dev/null | grep -qx 'x86_64-pc-windows-msvc'; then
  say "Installing Rust $CHANNEL with the Windows target"
  rustup toolchain install "$CHANNEL" --profile minimal --target x86_64-pc-windows-msvc
fi
if ! command -v cargo-xwin >/dev/null 2>&1; then
  say "Installing cargo-xwin"
  cargo install cargo-xwin --locked
fi

# 3. larp.exe and the replacement shaders: cargo does nothing when no source
#    changed. The Windows SDK cargo-xwin fetches the first time has a licence
#    of Microsoft's, accepted here as upstream's guide has it.
say "Building larp.exe"
XWIN_ACCEPT_LICENSE="${XWIN_ACCEPT_LICENSE:-1}" "$SCRIPT_DIR/build.sh"

# 4. The Proton prefix and Microsoft's shader compiler in it, once.
check="$("$SCRIPT_DIR/setup.sh" --check 2>&1 || true)"
if grep -q 'prefix init: no' <<<"$check" || grep -Eq 'd3dcompiler: (missing|outdated)' <<<"$check"; then
  say "Preparing the Proton prefix (once; a window of Wine's may ask to be accepted)"
  "$SCRIPT_DIR/setup.sh"
fi

# 5. Where the game is, asked once and kept in linux.env.
CONFIG="${LARP_LINUX_CONFIG:-${XDG_CONFIG_HOME:-$HOME/.config}/larp/linux.env}"
if [[ -z "${LARP_GAME_EXE:-}" ]] && ! grep -Eq '^[[:space:]]*LARP_GAME_EXE=' "$CONFIG" 2>/dev/null; then
  say "Where is the game? Choose the folder that holds game_scarlett_master.exe"
  game=""
  if [[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]] && command -v zenity >/dev/null 2>&1; then
    game="$(zenity --file-selection --directory --title='Folder with game_scarlett_master.exe' 2>/dev/null || true)"
  elif [[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]] && command -v kdialog >/dev/null 2>&1; then
    game="$(kdialog --getexistingdirectory "$HOME" --title 'Folder with game_scarlett_master.exe' 2>/dev/null || true)"
  fi
  if [[ -z "$game" ]]; then
    read -r -e -p 'Folder: ' game
  fi
  game="${game%/}"
  [[ "$game" == *game_scarlett_master.exe ]] || game="$game/game_scarlett_master.exe"
  if [[ ! -f "$game" ]]; then
    printf 'error: %s is not there.\n' "$game" >&2
    exit 1
  fi
  mkdir -p "$(dirname "$CONFIG")"
  printf 'LARP_GAME_EXE="%s"\n' "$game" >>"$CONFIG"
  printf 'Kept in %s\n' "$CONFIG"
fi

if [[ "$RUN" -eq 0 ]]; then
  say "Ready. To play: ./linux/play.sh"
  exit 0
fi
say "Starting the title"
exec "$SCRIPT_DIR/run.sh" "${RUN_ARGS[@]}"

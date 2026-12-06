#!/usr/bin/env bash
# Series S, a PlayStation gamepad. The same choices as docs/launchers/5-Play-SeriesS-Gamepad-PS.bat on Windows,
# then linux/play.sh: what is missing is installed and built, and the title
# is started. A value already in the environment is kept.
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
export LARP_CONTROLS="${LARP_CONTROLS:-pad}"
export LARP_PROMPTS="${LARP_PROMPTS:-playstation}"
export LARP_DS_TRIGGERS="${LARP_DS_TRIGGERS:-1}"
export LARP_KEYBOARD_DRIVING="${LARP_KEYBOARD_DRIVING:-0}"
export LARP_DISPLAY_MODE="${LARP_DISPLAY_MODE:-borderless}"
exec "$DIR/play.sh" -- "$@" -- --console series-s

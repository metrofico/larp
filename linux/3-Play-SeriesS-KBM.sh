#!/usr/bin/env bash
# Series S, keyboard and mouse. The same choices as docs/launchers/3-Play-SeriesS-KBM.bat on Windows,
# then linux/play.sh: what is missing is installed and built, and the title
# is started. A value already in the environment is kept.
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
export LARP_CONTROLS="${LARP_CONTROLS:-mnk}"
export LARP_PROMPTS="${LARP_PROMPTS:-keys}"
export LARP_MOUSE_CAMERA="${LARP_MOUSE_CAMERA:-direct}"
export LARP_KEYBOARD_DRIVING="${LARP_KEYBOARD_DRIVING:-1}"
export LARP_VEHICLE_AUTO_CENTER="${LARP_VEHICLE_AUTO_CENTER:-0}"
export LARP_DISPLAY_MODE="${LARP_DISPLAY_MODE:-borderless}"
exec "$DIR/play.sh" -- "$@" -- --console series-s

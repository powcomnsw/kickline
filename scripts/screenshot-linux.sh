#!/usr/bin/env bash
# A picture of Kickline on a virtual screen (Linux), to look at a layout change
# without a Mac build. Uses throwaway settings; sends nothing to any lights.
#
#   cargo build --release -p lumen-app
#   ./scripts/screenshot-linux.sh out.png [app options, e.g. --watch or --page=auto]
#
# Needs: xvfb and ImageMagick (import). WAIT=seconds before the picture (25).
set -euo pipefail
out="$1"; shift
app="$(cd "$(dirname "$0")/.." && pwd)/target/release/lumen-app"
# KICKLINE_HOME: a folder to use as HOME (say one holding a stand-in rekordbox library), kept afterwards.
keep="${KICKLINE_HOME:-}"
export HOME="${KICKLINE_HOME:-$(mktemp -d)}" LIBGL_ALWAYS_SOFTWARE=1 APP="$app" OUT="$out" WAIT="${WAIT:-25}"
export XDG_DATA_HOME="$HOME/data"
[ -n "$keep" ] || trap 'rm -rf "$HOME"' EXIT
xvfb-run -a -s "-screen 0 1280x800x24" bash -c '
  # A first launch opens the setup guide: launch once before the one that counts.
  "$APP" --example-face >/dev/null 2>&1 & p=$!; sleep 8; kill $p; wait $p 2>/dev/null
  "$APP" --theme=2 --example-face --audio=demo "$@" >/dev/null 2>&1 & p=$!
  sleep "$WAIT"; import -window root "$OUT"; kill $p; wait $p 2>/dev/null; true' _ "$@"

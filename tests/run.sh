#!/bin/sh
# Run the tests.
#
#   tests/run.sh
#
# The module's tests run under every Lua that is installed: luajit, lua, and Rex's own, through
# `rex config check`, which loads a file without a server. Python checks trace and traffic counters.
# The saver itself runs in a pty that plays the terminal, which needs luajit and python3.
# Whatever is missing is skipped with a note.

set -u

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root" || exit 1
failed=0

have() {
  command -v "$1" >/dev/null 2>&1 && return 0
  echo "SKIP $1: not on PATH" >&2
  return 1
}

if have luajit; then
  luajit tests/module_spec.lua || failed=1
  luajit tests/render_spec.lua || failed=1
fi
have lua && { lua tests/module_spec.lua || failed=1; }
if have rex; then
  # `rex config check` prints a report of the config after the file's own output. Show it only
  # when the file failed.
  if output=$(rex --autostart=false config check tests/module_spec.lua 2>&1); then
    printf '%s\n' "$output" | grep '^PASS '
  else
    printf '%s\n' "$output" >&2
    failed=1
  fi
fi
if have python3; then
  python3 tests/test_flight_profile.py || failed=1
  python3 tests/test_rex_traffic.py || failed=1
  if have luajit; then
    python3 tests/terminal.py || failed=1
    python3 tests/terminal.py --seconds 4 --check-motion --pane 100x25x8x18 --resize 200x50 \
      seed=3 fps=20 scale=0.5 mbps=2 detail=0 || failed=1
    python3 tests/terminal.py --seconds 6 --check-motion --frame-edits --pane 320x80x8x18 \
      seed=3 fps=24 scale=0.5 mbps=8 detail=0 || failed=1
    python3 tests/terminal.py --no-graphics || failed=1
  fi
fi

exit "$failed"

#!/bin/sh
# Run the tests.
#
#   tests/run.sh
#   tests/run.sh --rust    # Rust PTY regressions only, after a release build on macOS or Linux
#
# The module and viewer tests run under every installed Lua, including Rex's own through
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

if [ "$#" -eq 1 ] && [ "$1" = --rust ]; then
  if [ ! -x rust/target/release/hubble-hd ]; then
    echo 'Build first with cargo build --locked --release --manifest-path rust/Cargo.toml --bin hubble-hd' >&2
    exit 1
  fi
  trial() {
    python3 tests/terminal.py --rust --pane 128x36x8x16 "$@" || failed=1
  }
  python3 tests/pause.py || failed=1
  python3 tests/rex_plugin.py || failed=1
  trial --seconds 1.5 --signal INT mode=filtered format=png8 scale=0.375
  trial --seconds 1.5 --signal TERM mode=dense
  trial --seconds 1.5 --signal HUP mode=filtered scene=pass format=auto scale=0.375
  trial --seconds 2 --shm-reader stall mode=filtered format=shm scale=0.375
  trial --seconds 0.65 --shm-reader hangup mode=filtered format=shm-zlib scale=0.375
  trial --seconds 4 --shm-reader pause mode=filtered format=shm-png8 scale=0.375
  exit "$failed"
elif [ "$#" -ne 0 ]; then
  echo 'usage: tests/run.sh [--rust]' >&2
  exit 2
fi

if have luajit; then
  luajit tests/module_spec.lua || failed=1
  luajit tests/render_spec.lua || failed=1
  luajit tests/viewers_spec.lua || failed=1
fi
if have lua; then
  lua tests/module_spec.lua || failed=1
  lua tests/viewers_spec.lua || failed=1
fi
if have rex; then
  # `rex config check` prints a report of the config after the file's own output. Show it only
  # when the file failed.
  for spec in tests/module_spec.lua tests/viewers_spec.lua; do
    if output=$(rex --autostart=false config check "$spec" 2>&1); then
      printf '%s\n' "$output" | grep '^PASS ' || failed=1
    else
      printf '%s\n' "$output" >&2
      failed=1
    fi
  done
fi
if have python3; then
  python3 tests/test_package.py || failed=1
  python3 -m unittest discover -s tests -p 'test_tablet_*.py' || failed=1
  python3 tests/test_flight_profile.py || failed=1
  python3 tests/test_shm_png8.py || failed=1
  python3 tests/test_placement.py || failed=1
  python3 tests/test_pose_profile.py || failed=1
  python3 tests/test_rex_traffic.py || failed=1
  python3 tests/test_phone_handoff.py || failed=1
  python3 tests/test_rex_motion.py || failed=1
  if have luajit; then
    python3 tests/test_lua_terminal.py || failed=1
    python3 tests/terminal.py || failed=1
    python3 tests/terminal.py --seconds 4 --check-motion --pane 100x25x8x18 --resize 200x50 \
      seed=3 fps=20 scale=0.5 mbps=2 detail=0 || failed=1
    python3 tests/terminal.py --seconds 6 --check-motion --frame-edits --pane 320x80x8x18 \
      seed=3 fps=24 scale=0.5 mbps=8 detail=0 || failed=1
    # Without pacing this sends about ten times its budget. The two runs above stay under theirs.
    python3 tests/terminal.py --seconds 6 --pane 320x80x8x18 seed=3 fps=24 mbps=1 detail=0 || failed=1
    python3 tests/terminal.py --no-graphics || failed=1
  fi
fi

exit "$failed"

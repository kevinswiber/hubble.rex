#!/bin/bash
# Two signed Apple silicon ZIPs from separate revisions, oldest first.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work/Test User"
mkdir -p "$HOME" "$work/native" "$work/lua/hubble"
cp native/install.sh "$work/native"
cp lua/hubble/init.lua "$work/lua/hubble"
pin="$work/native/aarch64-apple-darwin.txt"
install_zip() { /bin/bash "$work/native/install.sh" "$@"; }
select_zip() {
  local name revision archive digest
  name=$(basename "$1" .zip)
  revision=$(unzip -p "$1" "$name/BUILD.txt" | awk '/^revision /{print substr($2,1,12)}')
  archive=$(shasum -a 256 < "$1")
  digest=$(unzip -p "$1" "$name/bin/hubble-hd" | shasum -a 256)
  printf 'v0 %s %s %s\n' "$revision" "${archive%% *}" "${digest%% *}" > "$pin"
}
selected() {
  LUA_PATH="$work/lua/?/init.lua;;" lua -e '
    local s=dofile("examples/clutch/managed.lua")
    s.config(s,s.opts)
    print(require("hubble").savers()["hubble-hd"].command[1])'
}
select_zip "$1"
install_zip "$1"
first=$(selected)
select_zip "$2"
if install_zip "$1" 2>"$work/error"; then exit 1; fi
grep 'SHA-256 mismatch' "$work/error"
test -x "$first"
install_zip "$2"
second=$(selected)
test "$first" != "$second"
select_zip "$1"
install_zip "$work/no-network"
test "$(selected)" = "$first"
printf 'damaged' > "$first"
if install_zip "$1" 2>"$work/error"; then exit 1; fi
grep 'SHA-256 mismatch' "$work/error"
test -x "$second"
echo 'PASS install, bad ZIP, update, offline rollback, damaged cache'

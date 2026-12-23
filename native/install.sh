#!/bin/bash
# Clutch runs this on the pane host. An optional local ZIP uses the same pins.
set -euo pipefail
umask 077
fail() { echo "Hubble: $*" >&2; exit 1; }
[[ $(uname -s) == Darwin ]] || fail "requires macOS or the Windows installer"
if [[ $(/usr/sbin/sysctl -n hw.optional.arm64 2>/dev/null || true) == 1 ]]; then
  target=aarch64-apple-darwin
elif [[ $(uname -m) == x86_64 ]]; then
  target=x86_64-apple-darwin
else
  fail "unsupported Mac architecture"
fi
read -r tag revision archive digest extra < "$(dirname "$0")/$target.txt"
[[ $tag =~ ^v[0-9][0-9A-Za-z.-]*$ && $revision =~ ^[0-9a-f]{12}$ &&
   $archive =~ ^[0-9a-f]{64}$ && $digest =~ ^[0-9a-f]{64}$ && -z $extra ]] ||
  fail "invalid release pin"
name=hubble-hd-$revision-$target
dir="${HOME:?}/.local/share/rex/hubble/managed/$digest"
exe="$dir/hubble-hd"
verify() {
  local hash
  hash=$(shasum -a 256 < "$1")
  [[ ${hash%% *} == "$2" ]] || fail "SHA-256 mismatch for $1"
}
mkdir -p "$dir"
[[ ! -L $dir && ! -L $exe ]] || fail "unexpected symlink"
tmp=$(mktemp -d "$dir/.stage.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
if [[ ! -e $exe ]]; then
  if [[ $# == 1 ]]; then
    cp "$1" "$tmp/package.zip"
  else
    [[ $# == 0 ]] || fail "expected at most one local ZIP"
    curl -q --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
      --max-time 90 -o "$tmp/package.zip" \
      "https://github.com/kevinswiber/hubble.rex/releases/download/$tag/$name.zip"
  fi
  verify "$tmp/package.zip" "$archive"
  unzip -p "$tmp/package.zip" "$name/bin/hubble-hd" > "$tmp/hubble-hd"
  verify "$tmp/hubble-hd" "$digest"
  chmod 755 "$tmp/hubble-hd"
  codesign --verify --strict -R '=anchor apple generic and identifier "dev.swiber.hubble.hd" and certificate leaf[subject.OU] = "VF8AG9AF93"' "$tmp/hubble-hd"
  "$tmp/hubble-hd" --help >/dev/null
  mv -n "$tmp/hubble-hd" "$exe"
fi
[[ -f $exe && -x $exe ]] || fail "invalid cached executable"
verify "$exe" "$digest"
printf '%s\n' "$target" > "$tmp/target"
mv -fh "$tmp/target" "$dir/../target"
echo "Hubble $tag verified at $exe"

#!/bin/sh
# Build Hubble.saver for this Mac, and a window to try it in, under
# rust/target/macos. Set SIGN to a codesign identity to replace the ad hoc
# signature. With --install, also put the saver where macOS looks for it.
set -eu
cd "$(dirname "$0")/.."

out=rust/target/macos
saver=$out/Hubble.saver
arch=$(uname -m)
system=14.0
export MACOSX_DEPLOYMENT_TARGET=$system

cargo build --locked --release --manifest-path rust/Cargo.toml \
    --package saver-terminal --features gpu --example hubble_saver

rm -rf "$saver"
mkdir -p "$saver/Contents/MacOS"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' rust/terminal/Cargo.toml | head -1)
sed "s/VERSION/$version/" macos/Info.plist >"$saver/Contents/Info.plist"

swift="xcrun swiftc -O -swift-version 5 -target $arch-apple-macos$system"
$swift -parse-as-library -module-name Hubble -import-objc-header macos/hubble.h \
    -emit-library -Xlinker -bundle macos/HubbleView.swift macos/Options.swift \
    rust/target/release/examples/libhubble_saver.a \
    -framework ScreenSaver -framework Metal -framework QuartzCore \
    -framework CoreGraphics -framework IOKit \
    -o "$saver/Contents/MacOS/Hubble"
$swift macos/window.swift -framework ScreenSaver -o "$out/window"

codesign --force --sign "${SIGN:--}" "$saver"
codesign --verify --strict "$saver"
echo "$saver"

if [ "${1:-}" = --install ]; then
    installed="$HOME/Library/Screen Savers/Hubble.saver"
    mkdir -p "$HOME/Library/Screen Savers"
    # Not over the old files, which macOS may still have open.
    rm -rf "$installed"
    ditto "$saver" "$installed"
    echo "$installed"
fi

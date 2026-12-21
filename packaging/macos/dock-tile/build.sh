#!/usr/bin/env bash
# Builds MonoDockTile.docktileplugin, Mono's Dock tile plug-in (see MonoDockTile.m): the app
# icon picked in Settings → Appearance → App icon on the Dock, also while Mono is quit.
#   packaging/macos/dock-tile/build.sh <path>/MonoDockTile.docktileplugin [version]
# build-desktop.sh puts it in Mono.app/Contents/PlugIns. Universal (Apple silicon + Intel)
# where the SDK has both, macOS 11+, ad-hoc signed. Needs clang and the macOS SDK — the
# Command Line Tools are enough (xcode-select --install). Exits non-zero if it can't build.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="${1:?usage: $0 <path>/MonoDockTile.docktileplugin [version]}"
VERSION="${2:-1.0}"

if ! command -v clang >/dev/null 2>&1; then
  echo "dock tile: clang not found (install the Xcode command line tools)" >&2
  exit 1
fi

rm -rf "$OUT"
mkdir -p "$OUT/Contents/MacOS"
BIN="$OUT/Contents/MacOS/MonoDockTile"
FLAGS=(-fobjc-arc -bundle -O2 -Wall -Wextra -mmacosx-version-min=11.0 -framework AppKit)
if ! clang -arch arm64 -arch x86_64 "${FLAGS[@]}" -o "$BIN" "$HERE/MonoDockTile.m" 2>/dev/null; then
  # An SDK without one of the two architectures: this Mac's alone (errors show here).
  clang "${FLAGS[@]}" -o "$BIN" "$HERE/MonoDockTile.m"
fi
sed "s/__VERSION__/$VERSION/g" "$HERE/Info.plist" > "$OUT/Contents/Info.plist"

# Sign the plug-in before the app is signed around it (the Dock's helper loads only signed
# code; an ad-hoc signature is enough for it).
if command -v codesign >/dev/null 2>&1; then
  codesign --force --sign - "$OUT" || echo "dock tile: warning: ad-hoc signing failed" >&2
fi
echo "dock tile: built $OUT ($(lipo -archs "$BIN" 2>/dev/null || echo '?'))"

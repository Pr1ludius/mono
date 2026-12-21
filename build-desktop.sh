#!/usr/bin/env bash
# Build Mono as a native macOS app.
#   ./build-desktop.sh               → dist-desktop/Mono.app for this Mac
#   ./build-desktop.sh --universal   → one Mono.app for Apple silicon and Intel Macs (what the
#                                      release workflow ships, see docs/RELEASING.md)
# The Windows app is built with cargo alone; see docs/RELEASING.md.
set -euo pipefail
cd "$(dirname "$0")"
# cargo may not be on PATH in a shell started by an app. Only then read rustup's own setup, and
# without -e and -u for that one line: the file isn't ours, and on GitHub's macOS runners it
# stops a `set -u` shell at once (the first release build ended right here).
if ! command -v cargo >/dev/null 2>&1; then
  set +eu
  source "$HOME/.cargo/env" 2>/dev/null
  set -eu
fi

UNIVERSAL=0
for arg in "$@"; do
  case "$arg" in
    --universal) UNIVERSAL=1 ;;
    *) echo "usage: $0 [--universal]" >&2; exit 2 ;;
  esac
done

# The version: Cargo.toml's, or MONO_VERSION when set (the release workflow sets it from the
# tag). cargo reads the same variable (src/update.rs, VERSION), so Info.plist and Settings →
# About always agree.
VERSION="${MONO_VERSION:-$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)}"
TARGET_DIR="${CARGO_TARGET_DIR:-target}"
CARGO_ARGS=(--profile desktop --no-default-features --features desktop)

if [ "$UNIVERSAL" = 1 ]; then
  # Same minimum as LSMinimumSystemVersion below, for both halves.
  export MACOSX_DEPLOYMENT_TARGET=11.0
  BIN="$TARGET_DIR/mono-universal"
  for T in aarch64-apple-darwin x86_64-apple-darwin; do
    rustup target add "$T" >/dev/null 2>&1 || true
    cargo build "${CARGO_ARGS[@]}" --target "$T"
  done
  lipo -create -output "$BIN" "$TARGET_DIR/aarch64-apple-darwin/desktop/mono" "$TARGET_DIR/x86_64-apple-darwin/desktop/mono"
else
  cargo build "${CARGO_ARGS[@]}"
  BIN="$TARGET_DIR/desktop/mono"
fi

APP=dist-desktop/Mono.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/Mono"
# The icon (Round 44, assets/icon/make_icon.py): one picture for light and dark mode alike.
# macOS 26+ draws it from the Icon Composer document compiled into Assets.car
# (CFBundleIconName below), in every icon style (default, dark, clear, tinted); macOS 11-25
# take the flat renders actool puts beside it, or MonoDark.icns (CFBundleIconFile). Needs
# Xcode 26 or later; with an older actool Mono is built with MonoDark.icns alone (a flat icon
# on macOS 26+ too). MONO_REQUIRE_ICON=1 (the release workflow) makes that an error.
cp assets/icon/MonoDark.icns "$APP/Contents/Resources/MonoDark.icns"
ICON_KEY=""
ICON_TMP="$(mktemp -d)"
if xcrun actool assets/icon/Mono.icon --compile "$ICON_TMP" --app-icon Mono --enable-on-demand-resources NO \
     --development-region en --target-device mac --platform macosx --minimum-deployment-target 11.0 \
     --output-partial-info-plist "$ICON_TMP/partial.plist" >/dev/null && [ -f "$ICON_TMP/Assets.car" ]; then
  cp "$ICON_TMP/Assets.car" "$APP/Contents/Resources/Assets.car"
  ICON_KEY="<key>CFBundleIconName</key><string>Mono</string>"
else
  if [ "${MONO_REQUIRE_ICON:-}" = 1 ]; then
    echo "error: assets/icon/Mono.icon could not be compiled (needs Xcode 26 or later)" >&2
    exit 1
  fi
  echo "warning: assets/icon/Mono.icon could not be compiled (needs Xcode 26 or later); the app gets MonoDark.icns only" >&2
fi
rm -rf "$ICON_TMP"
# Round 45 — the other icons (Settings → Appearance → App icon; assets/icon/make_icon.py): Mono
# puts the picked one in the Dock while it runs (src/desktop.rs, `app_icon::choose`), and its
# Dock tile plug-in draws it there while Mono is quit (packaging/macos/dock-tile/). Needs clang
# (the Command Line Tools); without it Mono is built without the plug-in (the Dock then shows
# Mono's own icon while Mono is quit). MONO_REQUIRE_DOCKTILE=1 (the release workflow) makes
# that an error.
mkdir -p "$APP/Contents/Resources/AppIcons"
cp assets/icon/alt/*.png "$APP/Contents/Resources/AppIcons/"
DOCKTILE_KEY=""
if bash packaging/macos/dock-tile/build.sh "$APP/Contents/PlugIns/MonoDockTile.docktileplugin" "$VERSION"; then
  DOCKTILE_KEY="<key>NSDockTilePlugIn</key><string>MonoDockTile.docktileplugin</string>"
else
  rm -rf "$APP/Contents/PlugIns"
  if [ "${MONO_REQUIRE_DOCKTILE:-}" = 1 ]; then
    echo "error: the Dock tile plug-in could not be built" >&2
    exit 1
  fi
  echo "warning: the Dock tile plug-in could not be built; the Dock shows Mono's own icon while Mono is quit" >&2
fi
# Each sound pack's reminder and morning-summary sound, for notifications that macOS shows
# while Mono is closed (src/mac_notify.rs, `pack_file`; how they were made: src/sound.rs).
cp assets/sounds/mono-*.caf "$APP/Contents/Resources/"
# The focus sounds' recordings (src/sound.rs, `Ambient`; credits in NOTICE.md).
mkdir -p "$APP/Contents/Resources/ambient"
cp assets/sounds/ambient/*.m4a "$APP/Contents/Resources/ambient/"
# The licence and the name and icon terms travel with the app (GPL §4 and §7; NOTICE.md).
cp LICENSE NOTICE.md "$APP/Contents/Resources/"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Mono</string>
  <key>CFBundleDisplayName</key><string>Mono</string>
  <key>CFBundleIdentifier</key><string>app.mono.calendar</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleExecutable</key><string>Mono</string>
  <key>CFBundleIconFile</key><string>MonoDark</string>
  $ICON_KEY
  $DOCKTILE_KEY
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
</dict>
</plist>
PLIST
# codesign refuses a bundle with Finder info, resource forks or similar extended attributes
# ("resource fork, Finder information, or similar detritus not allowed"). They can come with
# a copied file, or from an older Mono (up to 0.1.3) that ran from this same path: while macOS
# was light it gave its bundle a custom icon, an "Icon\r" file plus Finder info. Strip them
# all; the attributes macOS protects (com.apple.provenance) stay, and codesign accepts those.
rm -f "$APP/Icon"$'\r'
xattr -cr "$APP" 2>/dev/null || true
# Ad-hoc signature: macOS then treats Mono as a proper app with its own identity
# (app.mono.calendar), which scheduled notifications and their permission are tied to.
# Without it the app still works (reminders then come the old way, while Mono runs), so a
# missing or failing codesign only warns. (The release workflow verifies the signature.)
if ! command -v codesign >/dev/null 2>&1; then
  echo "warning: codesign not found; $APP is not signed (install the Xcode command line tools)" >&2
elif ! codesign --force --deep --sign - "$APP"; then
  echo "warning: ad-hoc signing failed; $APP is built but not signed" >&2
fi
echo "Built → $APP ($VERSION$( [ "$UNIVERSAL" = 1 ] && echo ', Apple silicon + Intel'))"

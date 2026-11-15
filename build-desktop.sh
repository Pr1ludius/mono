#!/usr/bin/env bash
# Build Mono as a native macOS app: ./build-desktop.sh  → dist-desktop/Mono.app
set -euo pipefail
cd "$(dirname "$0")"
source "$HOME/.cargo/env" 2>/dev/null || true
cargo build --release --no-default-features --features desktop
APP=dist-desktop/Mono.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/mono "$APP/Contents/MacOS/Mono"
cp assets/icon/Mono.icns "$APP/Contents/Resources/Mono.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Mono</string>
  <key>CFBundleDisplayName</key><string>Mono</string>
  <key>CFBundleIdentifier</key><string>app.mono.calendar</string>
  <key>CFBundleVersion</key><string>0.1.0</string>
  <key>CFBundleShortVersionString</key><string>0.1</string>
  <key>CFBundleExecutable</key><string>Mono</string>
  <key>CFBundleIconFile</key><string>Mono</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
</dict>
</plist>
PLIST
echo "Built → $APP"

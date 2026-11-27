#!/usr/bin/env bash
# Build Mono for the browser: ./build.sh [release]
# Output: dist/ — the app, the "Today" widget (dist/?widget) and the installable PWA files.
set -euo pipefail
cd "$(dirname "$0")"
source "$HOME/.cargo/env" 2>/dev/null || true
PROFILE="${1:-dev}"
TARGET_DIR="${CARGO_TARGET_DIR:-target}"
if [ "$PROFILE" = "release" ]; then
  cargo build --target wasm32-unknown-unknown --release
  WASM="$TARGET_DIR/wasm32-unknown-unknown/release/mono.wasm"
else
  cargo build --target wasm32-unknown-unknown --profile wasm-dev
  WASM="$TARGET_DIR/wasm32-unknown-unknown/wasm-dev/mono.wasm"
fi
mkdir -p dist/icons
rm -rf dist/snippets   # wasm-bindgen regenerates its JS snippets on every build
if [ "$PROFILE" = "release" ]; then
  wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir dist --out-name mono "$WASM"
else
  wasm-bindgen --target web --no-typescript --out-dir dist --out-name mono "$WASM"
fi
cp index.html dist/index.html
cp assets/style.css dist/style.css
cp assets/widget.css dist/widget.css
# The focus sounds' recordings, fetched only when one is first played (the service worker
# keeps them in a cache of their own, so they aren't fetched again after an update that
# leaves them as they are).
mkdir -p dist/sounds
cp assets/sounds/ambient/*.m4a dist/sounds/
# PWA: manifest, icons, and a service worker whose cache name changes with every build.
cp assets/pwa/manifest.webmanifest dist/manifest.webmanifest
cp assets/pwa/*.png dist/icons/
BUILD_ID=$( (cat dist/mono_bg.wasm dist/mono.js dist/index.html dist/style.css dist/widget.css dist/manifest.webmanifest; find dist/snippets -type f -exec cat {} + 2>/dev/null || true) | shasum | cut -c1-12)
# The service worker also keeps wasm-bindgen's small JS snippets, so the app works offline
# after the very first visit. (No `sed -i`: its syntax differs between macOS and Linux, and
# the website workflow builds on Linux.)
SNIPPETS=$(cd dist && find snippets -type f -name '*.js' 2>/dev/null | sort | sed "s|^|'./|; s|$|',|" | tr -d '\n')
# The recordings' cache is named after the files, so it is kept across builds until one changes.
SOUNDS_ID=$(cat assets/sounds/ambient/*.m4a | shasum | cut -c1-12)
sed -e "s/__BUILD__/$BUILD_ID/" -e "s/__SOUNDS__/$SOUNDS_ID/" -e "s|/\*__SNIPPETS__\*/|$SNIPPETS|" assets/pwa/sw.js > dist/sw.js
# Pre-compressed copies (brotli via node when available, else gzip): the wasm is ~2.9 MB raw,
# ~0.6 MB as brotli. serve.py (and most static hosts) send these to browsers that accept them.
rm -f dist/*.br dist/*.gz
for f in dist/mono_bg.wasm dist/mono.js dist/style.css dist/widget.css; do
  gzip -9 -k -f "$f"
  if command -v node >/dev/null 2>&1; then
    node -e "const z=require('zlib'),fs=require('fs');fs.writeFileSync(process.argv[1]+'.br',z.brotliCompressSync(fs.readFileSync(process.argv[1]),{params:{[z.constants.BROTLI_PARAM_QUALITY]:11}}))" "$f"
  fi
done
echo "Built ($PROFILE, $BUILD_ID) → dist/ ($(du -h dist/mono_bg.wasm | cut -f1) wasm, $( [ -f dist/mono_bg.wasm.br ] && du -h dist/mono_bg.wasm.br | cut -f1 || du -h dist/mono_bg.wasm.gz | cut -f1) compressed)"

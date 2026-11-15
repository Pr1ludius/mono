#!/usr/bin/env bash
# Build Mono for the browser: ./build.sh [release]
set -euo pipefail
cd "$(dirname "$0")"
source "$HOME/.cargo/env" 2>/dev/null || true
PROFILE="${1:-dev}"
if [ "$PROFILE" = "release" ]; then
  cargo build --target wasm32-unknown-unknown --release
  WASM=target/wasm32-unknown-unknown/release/mono.wasm
else
  cargo build --target wasm32-unknown-unknown --profile wasm-dev
  WASM=target/wasm32-unknown-unknown/wasm-dev/mono.wasm
fi
mkdir -p dist
wasm-bindgen --target web --no-typescript --out-dir dist --out-name mono "$WASM"
cp index.html dist/index.html
cp assets/style.css dist/style.css
echo "Built ($PROFILE) → dist/ ($(du -h dist/mono_bg.wasm | cut -f1) wasm)"

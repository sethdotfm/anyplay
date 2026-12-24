#!/usr/bin/env bash
# Builds the demo into dist/: a folder of static files with relative links, for any web server.
set -euo pipefail
cd "$(dirname "$0")"
root=$(cd ../.. && pwd)
target=${CARGO_TARGET_DIR:-$root/target/demo}

want=$(sed -n '/^name = "wasm-bindgen"$/{n;s/version = "\(.*\)"/\1/p}' Cargo.lock)
have=$(wasm-bindgen --version 2>/dev/null | cut -d' ' -f2 || true)
if [ "$have" != "$want" ]; then
  echo "wasm-bindgen $want is necessary, and '$have' is installed. Run:" >&2
  echo "  cargo install wasm-bindgen-cli --version $want --locked" >&2
  exit 1
fi

cargo build --locked --release --target wasm32-unknown-unknown --target-dir "$target"
rm -rf dist
wasm-bindgen --target web --no-typescript --remove-name-section --out-dir dist \
  "$target/wasm32-unknown-unknown/release/anyplay_demo.wasm"
cp web/* dist/
cp "$root/packaging/brand/anyplay.svg" dist/icon.svg
cp "$root/assets/fonts/AtkinsonHyperlegibleNext-VF.ttf" dist/
cp "$root"/assets/fonts/OFL*.txt dist/
wasm=dist/anyplay_demo_bg.wasm
echo "wasm: $(wc -c <"$wasm") bytes, $(gzip -9c "$wasm" | wc -c) bytes with gzip"

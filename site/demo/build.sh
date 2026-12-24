#!/usr/bin/env bash
# Builds the demo into dist/: a folder of static files with relative links, for any web server.
set -euo pipefail
cd "$(dirname "$0")"
root=$(cd ../.. && pwd)
target=${CARGO_TARGET_DIR:-$root/target/demo}

# The version of the tool must be the version in the lock file.
want=$(sed -n '/^name = "wasm-bindgen"$/{n;s/version = "\(.*\)"/\1/p}' Cargo.lock)
export PATH="$target/tools/bin:$PATH"
if [ "$(wasm-bindgen --version 2>/dev/null)" != "wasm-bindgen $want" ]; then
  cargo install wasm-bindgen-cli --version "$want" --locked --root "$target/tools"
fi
rustup target add wasm32-unknown-unknown

cargo build --locked --release --target wasm32-unknown-unknown --target-dir "$target"
rm -rf dist
wasm-bindgen --target web --no-typescript --remove-name-section --out-dir dist \
  "$target/wasm32-unknown-unknown/release/anyplay_demo.wasm"
cp web/demo.css web/start.js dist/
# The page that works alone: the same body, next to its files.
sed -e '/<!-- page.html -->/{r page.html' -e 'd}' web/index.html | sed 's|"\./demo/|"./|' >dist/index.html
cp "$root/packaging/brand/anyplay.svg" dist/icon.svg
cp "$root/assets/fonts/AtkinsonHyperlegibleNext-VF.ttf" dist/
cp "$root"/assets/fonts/OFL*.txt dist/
wasm=dist/anyplay_demo_bg.wasm
echo "wasm: $(wc -c <"$wasm") bytes, $(gzip -9c "$wasm" | wc -c) bytes with gzip"

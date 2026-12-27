#!/usr/bin/env sh
# Builds the lab for the web into dist/web: index.html, copper_lab.js and copper_lab_bg.wasm. Serve them with any
# web server. Needs `rustup target add wasm32-unknown-unknown` and the wasm-bindgen-cli of the version in Cargo.lock.
set -eu
cd "$(dirname "$0")/.."
target="${CARGO_TARGET_DIR:-target}"
version="$(sed -n '/^name = "wasm-bindgen"$/{n;s/version = "\(.*\)"/\1/p;}' Cargo.lock)"
case "$(wasm-bindgen --version 2>/dev/null || true)" in
  *" $version") ;;
  *) echo "Run: cargo install wasm-bindgen-cli --version $version --locked" >&2; exit 1 ;;
esac
CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS='--cfg getrandom_backend="wasm_js"' \
  cargo build --locked --profile web --target wasm32-unknown-unknown -p copper-lab --lib
mkdir -p dist/web
wasm-bindgen --target web --no-typescript --out-dir dist/web --out-name copper_lab \
  "$target/wasm32-unknown-unknown/web/copper_lab.wasm"
cp crates/copper-lab/web/index.html dist/web/
echo "dist/web is ready"

#!/bin/sh
set -eu

if ! rustup target list --installed | grep -qx wasm32-unknown-unknown; then
    echo "missing Rust target: run 'rustup target add wasm32-unknown-unknown'" >&2
    exit 1
fi

if ! command -v wasm-bindgen >/dev/null 2>&1; then
    echo "missing wasm-bindgen CLI: run 'cargo install wasm-bindgen-cli --version 0.2.131 --locked'" >&2
    exit 1
fi

if [ "$(wasm-bindgen --version)" != "wasm-bindgen 0.2.131" ]; then
    echo "wasm-bindgen CLI 0.2.131 is required" >&2
    exit 1
fi

cargo build --locked --release -p kakoi-playground --target wasm32-unknown-unknown
wasm-bindgen \
    --target web \
    --no-typescript \
    --out-dir site/assets/wasm \
    --out-name kakoi_playground \
    target/wasm32-unknown-unknown/release/kakoi_playground.wasm

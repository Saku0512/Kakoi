#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
prefix=${PREFIX:-"$HOME/.local"}
target=${CARGO_TARGET_DIR:-target}
cargo build --locked --workspace --release --target-dir "$target"
install -d "$prefix/bin" "$prefix/lib/kakoi"
install -m 644 "$target/release/libkakoi_runtime.a" "$prefix/lib/kakoi/"
install -m 755 "$target/release/kakoi" "$target/release/kakoic" "$prefix/bin/"

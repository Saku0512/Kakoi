#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
prefix=${PREFIX:-"$HOME/.local"}
target=${CARGO_TARGET_DIR:-target}
# An implicit target from Cargo configuration changes the output layout.
# Select the supported target explicitly and copy from that same location.
triple=x86_64-unknown-linux-gnu
cargo build --locked --workspace --release --target "$triple" --target-dir "$target"
products="$target/$triple/release"
install -d "$prefix/bin" "$prefix/lib/kakoi"
install -m 644 "$products/libkakoi_runtime.a" "$prefix/lib/kakoi/"
install -m 755 "$products/kakoi" "$products/kakoic" "$prefix/bin/"

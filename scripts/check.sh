#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo fmt --all -- --check
cargo test --locked --workspace
prefix=$(mktemp -d)
trap 'rm -rf "$prefix"' EXIT
PREFIX="$prefix" sh scripts/install.sh
KAKOI_RUNTIME="$prefix/lib/kakoi/libkakoi_runtime.a" TMPDIR="$prefix" \
    cargo test --locked -p kakoi-llvm --test boundaries -- --ignored
unset KAKOI_RUNTIME
PATH="$prefix/bin:$PATH"
export PATH
kakoi --version
kakoic --version
python3 -B tests/conformance.py -v
python3 -B tests/scalar.py
python3 -B tests/release_checks.py -v
python3 -B tests/native.py -v

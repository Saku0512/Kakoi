#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo fmt --all -- --check
cargo test --locked --workspace
prefix=$(mktemp -d)
trap 'rm -rf "$prefix"' EXIT
PREFIX="$prefix" sh scripts/install.sh
unset KAKOI_RUNTIME
PATH="$prefix/bin:$PATH"
export PATH
kakoi --version
kakoic --version
python3 -B tests/conformance.py -v
python3 -B tests/scalar.py
python3 -B tests/native.py -v

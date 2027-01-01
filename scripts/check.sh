#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
if [ "$#" = 0 ]; then
    prefix=$(mktemp -d)
    trap 'rm -rf "$prefix"' EXIT
elif [ "$#" = 2 ] && [ "$1" = --keep-install ]; then
    mkdir "$2"
    prefix=$(cd "$2" && pwd -P)
else
    echo "Usage: sh scripts/check.sh [--keep-install NEW_DIRECTORY]" >&2
    exit 2
fi
cargo fmt --all -- --check
cargo test --locked --workspace
PREFIX="$prefix" sh scripts/install.sh
KAKOI_RUNTIME="$prefix/lib/kakoi/libkakoi_runtime.a" TMPDIR="$prefix" \
    cargo test --locked -p kakoi-llvm --test boundaries -- --ignored
unset KAKOI_RUNTIME
PATH="$prefix/bin:$PATH"
export PATH
kakoi --version
kakoic --version
python3 -B tests/conformance.py -v
python3 -B tests/guidance.py -v
python3 -B tests/tools.py -v
python3 -B tests/scalar.py
python3 -B tests/release_checks.py -v
python3 -B tests/candidate_parallel.py -v
python3 -B tests/native.py -v
python3 -B tests/differential.py -v
python3 -B tests/performance_v050.py
python3 -B tests/lto_compat_v050.py -v

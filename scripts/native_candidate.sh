#!/bin/sh
# The required linux job covers the installed suite. Independently test the
# locked archive and shared Rust cases here. Never seal a partial candidate.
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
PREFIX="$work/install" sh scripts/install.sh
export PATH="$work/install/bin:$PATH"
kakoi doctor
python3 -B tests/native_contract.py
python3 -B scripts/package.py "$work/package" --installed "$work/install"
if [ -n "${KAKOI_SPDX_PYTHON:-}" ]; then
    "$KAKOI_SPDX_PYTHON" -B scripts/spdx_upstream.py "$work/package" 1
fi

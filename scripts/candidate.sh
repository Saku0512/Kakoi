#!/bin/sh
# Verification never creates a tag, release or remote artifact.
set -eu
[ "$#" = 1 ] || { echo "Usage: sh scripts/candidate.sh NEW_OUTPUT_DIRECTORY" >&2; exit 2; }
mkdir "$1"
out=$(cd "$1" && pwd -P)
cd "$(dirname "$0")/.."
case "$out/" in "$PWD/"*) echo "Use an output directory outside the checkout" >&2; exit 2 ;; esac
export PYTHONDONTWRITEBYTECODE=1
unset KAKOI_RUNTIME KAKOI_LLVM_BIN CC
sha=$(git rev-parse HEAD)
test -z "$(git status --porcelain)" || { echo 'Dirty candidate checkout' >&2; exit 1; }
test "$sha" = "${GITHUB_SHA:-$sha}" || { echo 'Wrong candidate checkout' >&2; exit 1; }
prefix=$(mktemp -d)
proof_build=$(mktemp -d)
trap 'rm -rf "$prefix" "$proof_build"' EXIT
run() {
    log=$1
    shift
    if ! "$@" >"$out/$log" 2>&1; then cat "$out/$log" >&2; exit 1; fi
    tail -n 4 "$out/$log"
}
{
    echo "$sha"
    uname -sm
    getconf GNU_LIBC_VERSION
    rustc -Vv
    cargo -V
    python3 --version
    cc --version
    coqc -v
    opt-19 --version
    llc-19 --version
} >"$out/versions.log" 2>&1
installed="$prefix/installed"
python3 -B scripts/candidate_checks.py "$out" "$installed" "$proof_build"
tail -n 4 "$out/compiler.log"
tail -n 4 "$out/proofs.log"
(cd "$installed" && sha256sum bin/kakoi bin/kakoic lib/kakoi/libkakoi_runtime.a) >"$out/installation.sha256"
PATH="$installed/bin:$PATH"
export PATH
kakoi doctor >>"$out/versions.log" 2>&1
kakoic --version >>"$out/versions.log"
if ! python3 -B tests/compare.py "$proof_build" "$out/compare.json" >>"$out/proofs.log" 2>&1; then
    cat "$out/proofs.log" >&2
    exit 1
fi
tail -n 4 "$out/proofs.log"
run package.log python3 scripts/package.py "$out" --installed "$installed"
run benchmarks.md python3 scripts/benchmark.py --installed "$installed" --repeats 5 --level 0
python3 scripts/release.py seal "$out" "$sha"
(cd "$out" && sha256sum -c SHA256SUMS)

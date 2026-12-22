#!/bin/sh
# Linux x86-64. Install only the verified executable in a fresh directory.
set -eu
cd "$(dirname "$0")/.."
version=0.22.3
digest=f035cdae94653ba549241b4ef9e442b35649e9f7f5c1ee462381571763a9ff8c
dist=cargo-deny-$version-x86_64-unknown-linux-musl
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl --fail --silent --show-error --location --proto '=https' --retry 3 \
    "https://github.com/EmbarkStudios/cargo-deny/releases/download/$version/$dist.tar.gz" \
    -o "$work/tool.tar.gz"
printf '%s  %s\n' "$digest" "$work/tool.tar.gz" | sha256sum -c -
tar -xzf "$work/tool.tar.gz" -C "$work" --strip-components=1 "$dist/cargo-deny"
export PATH="$work:$PATH"
cargo deny --version
cargo deny --workspace --locked check advisories bans licenses sources

# Check both outcomes against the real policy. A missing tool, configuration
# error or failed network request must never count as a rejected license.
cp deny.toml "$work/"
cd "$work"
mkdir src
touch src/lib.rs
cat > Cargo.toml <<'TOML'
[package]
name = "license-control"
version = "0.1.0"
edition = "2021"
license = "MIT"
TOML
cargo generate-lockfile --offline
cargo deny --locked --offline check licenses
sed -i 's/"MIT"/"GPL-3.0-only"/' Cargo.toml
expect_rejection() {
    if cargo deny --locked --offline check "$1" > result.log 2>&1; then
        echo "Policy unexpectedly allowed the $1 fixture" >&2
        exit 1
    fi
    if ! grep -Fq "error[$2]" result.log || ! grep -Fq "$3" result.log; then
        cat result.log >&2
        exit 1
    fi
    echo "Expected rejection confirmed for $1 ($2)"
}
expect_rejection licenses rejected GPL-3.0-only

# Resolve a local Git dependency in a disposable Cargo home. No registry or
# external repository is needed to prove the source restriction is effective.
sed -i 's/"GPL-3.0-only"/"MIT"/' Cargo.toml
mkdir -p upstream/src
touch upstream/src/lib.rs
sed 's/license-control/source-control/' Cargo.toml > upstream/Cargo.toml
git -C upstream init -q
git -C upstream add Cargo.toml src/lib.rs
git -C upstream -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm fixture
url=$(python3 -c 'from pathlib import Path; print(Path("upstream").resolve().as_uri())')
printf '\n[dependencies]\nsource-control = { git = "%s" }\n' "$url" >> Cargo.toml
export CARGO_HOME="$work/cargo-home"
cargo generate-lockfile
expect_rejection sources source-not-allowed source-control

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
if cargo deny --locked --offline check licenses >result.log 2>&1; then
    echo "License policy accepted the forbidden fixture" >&2
    exit 1
fi
cat result.log
grep -Fq 'GPL-3.0-only' result.log
grep -Fq 'error[rejected]' result.log
echo "License controls passed"

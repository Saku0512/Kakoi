#!/bin/sh
# Install the reviewed Linux x86-64 scanner into an isolated directory.
set -eu
[ "$#" -eq 1 ] || { echo 'usage: install_grype.sh DIRECTORY' >&2; exit 2; }
version=0.124.0
digest=eac3d7bfde660dcf286c32da3e470e1dd957fe5fe31bf4b32967587b35fb28fe
asset=grype_${version}_linux_amd64.tar.gz
mkdir -p "$1"
root=$(cd "$1" && pwd -P)
curl -fsSL --proto '=https' --tlsv1.2 --retry 3 \
    "https://github.com/anchore/grype/releases/download/v${version}/${asset}" \
    -o "$root/$asset"
printf '%s  %s\n' "$digest" "$root/$asset" | sha256sum -c -
tar -xzf "$root/$asset" -C "$root" grype
"$root/grype" version

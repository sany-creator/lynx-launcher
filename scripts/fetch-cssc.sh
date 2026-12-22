#!/usr/bin/env bash
set -euo pipefail

if [[ $(uname -s -m) != 'Linux x86_64' ]]; then
    echo 'Set LYNX_CSSC to a native lynx-cssc executable on this host.' >&2
    exit 1
fi

tag=lynx-sdk-fb3beae2-429158e2
sha256=6f0f8bdc66b8ba49f596f3b1d4e327c26c7ae1785702c1ce79c780a4e16e4b0d
cache="$(dirname -- "$0")/../.deps"
if [[ -L "$cache" || -L "$cache/lynx-sdk/current" ]]; then
    echo 'Use a local .deps directory or set LYNX_CSSC to the compiler path.' >&2
    exit 1
fi
dest="$cache/lynx-sdk/current/host-linux-x86_64"
mkdir -p "$dest"
tmp=$(mktemp -d "$dest/.fetch.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
curl -fsSL "https://github.com/sany-creator/lynx-rust/releases/download/$tag/lynx-cssc-linux-x86_64.tar.gz" \
    -o "$tmp/cssc.tar.gz"
printf '%s  %s\n' "$sha256" "$tmp/cssc.tar.gz" | sha256sum --check
tar -xzf "$tmp/cssc.tar.gz" -C "$tmp" lynx-cssc
mv "$tmp/lynx-cssc" "$dest/lynx-cssc"

#!/bin/sh
set -eu
cd "$(dirname "$0")"
out=${1:-build}
mkdir -p "$out"
[ "$(uname -m)" = aarch64 ]
CZ_CASEFOLD="$PWD/casefold.rs" "${RUSTC:-rustc}" --edition=2024 -C opt-level=2 -C strip=symbols \
    -C "linker=${CC:-cc}" "$PWD/main.rs" -o "$out/cardputer-zero-files"
printf '\nCZAPP-METADATA=files 1 %s\n' "$(cat VERSION)" >> "$out/cardputer-zero-files"

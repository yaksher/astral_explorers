#!/bin/sh
set -eu
cd "$(dirname "$0")"
export CARGO_BUILD_JOBS=1
out=../../../../target/metal-panel
if [ "${1:-}" = "--band" ]; then out="$out-band"; fi
mkdir -p "$out"
clang -O2 -fobjc-arc -mmacosx-version-min=15.0 -Wall -Wextra -Werror \
    -c host.m -o "$out/host.o"
rustc --edition 2024 -C opt-level=2 -D warnings main.rs \
    -C link-arg="$out/host.o" -l framework=Metal -l framework=Foundation -l objc \
    -o "$out/check"
exec "$out/check" "$@"

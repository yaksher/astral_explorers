#!/bin/sh
# Run from the repository root. This does not install or launch the desktop app.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER=
export CARGO_TARGET_DIR="$PWD/target/metal-parts"
cargo build --lib --no-default-features --frozen
lib="$CARGO_TARGET_DIR/debug"
# Cargo layouts with a shared deps directory and with per-crate outputs.
set --
for dir in "$lib/deps" "$lib"/build/*/*/out; do
    if [ -d "$dir" ]; then set -- "$@" -L "dependency=$dir"; fi
done
rustc --edition=2024 "$here/export.rs" --extern "astral_explorers=$lib/libastral_explorers.rlib" \
    "$@" -o "$CARGO_TARGET_DIR/export"
"$CARGO_TARGET_DIR/export"

#!/bin/bash
# Separate source roots and targets. Never modifies a source checkout.
set -euo pipefail
d=$(cd "$(dirname "$0")" && pwd)
python3 -B "$d/export.py" "$1" "$2" "$3"
cd "$2"
export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_BUILD_DIR="$PWD/target"
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true
exe=saturn_crash
if [ "$3" != control ]; then exe=probe_ledger; fi
rustc -vV >compiler.txt
cargo build --offline --frozen -j1 --no-default-features --profile play --example "$exe" >build.log 2>&1
shasum -a256 "target/play/examples/$exe" >binary.sha256

#!/bin/bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
python3 -B "$here/inject_water.py" "$1"
cd "$1"
export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_BUILD_DIR="$PWD/target"
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true
export CARGO_PROFILE_PLAY_DEBUG=0 CARGO_PROFILE_PLAY_STRIP=debuginfo
rustc -vV >compiler.txt
cargo build --offline --frozen -j1 --no-default-features --profile play --example probe_ledger >build.log 2>&1
shasum -a256 target/play/examples/probe_ledger >binary.sha256

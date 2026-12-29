#!/bin/bash
# One fresh export, one private target. Recheck output against the build manifest.
set -euo pipefail
root=$(cd "$1" && pwd)
name=${2:?example}
cd "$root"
export CARGO_TARGET_DIR="$root/target" CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true
timeout -k 3 400 cargo build --frozen --offline --release --no-default-features --example "$name" --message-format=json-render-diagnostics > "$name.jsonl"
shasum -a 256 "target/release/examples/$name"

#!/bin/bash
set -euo pipefail
d=$(cd "$(dirname "$0")" && pwd)
out="$1"
mkdir "$out"
git archive 745014cfc0dc218d7e23eb528278aedfe56a8138 Cargo.toml Cargo.lock build.rs src examples native content tests benchmarks/air benchmarks/orbit benchmarks/mission benchmarks/frame/contract.metal benchmarks/spaceplane benchmarks/rover | tar -xf - -C "$out"
cd "$out"
patch --batch -p1 < "$d/claim.patch"
shasum -a256 -c "$d/claim.sha256"
python3 -B "$d/probe.py" .
export RUSTC_WRAPPER= CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_BUILD_DIR="$PWD/target"
export CARGO_PROFILE_DEV_OPT_LEVEL=0 CARGO_PROFILE_DEV_DEBUG=0
cargo build --offline --frozen -j1 --no-default-features --example saturn_crash >build.log 2>&1
export ASTRAL_PHYSICS_THREADS=4
for speed in 500 250; do
  target/debug/examples/saturn_crash --trace parked "$speed" 181 >"$speed.csv" 2>"$speed.log"
done

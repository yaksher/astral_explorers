#!/bin/bash
# Run after compare.sh on its private source export.
set -euo pipefail
d=$(cd "$(dirname "$0")" && pwd)
cd "$1"
python3 -B "$d/every.py" .
export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_BUILD_DIR="$PWD/target"
export CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_TEST_OPT_LEVEL=0
export RUSTC_WRAPPER= CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1
for n in 2 4 5; do
  ASTRAL_PHYSICS_THREADS="$n" cargo test --offline --frozen -j1 --no-default-features --lib every_interruption_restores_unvisited_slots -- --test-threads=1 >"slot-$n.log" 2>&1
  grep '1 passed' "slot-$n.log"
done

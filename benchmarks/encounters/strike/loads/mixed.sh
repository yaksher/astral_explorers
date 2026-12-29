#!/bin/bash
set -eu
d=benchmarks/encounters/strike/loads
out=$1
python3 -B "$d/export.py" "$out/mixed" trial saturn
bash "$d/fixtures.sh" "$out/mixed"
cat "$d/mixed.rs" >> "$out/mixed/src/thermal/fragment_trials.rs"
(
    cd "$out/mixed"
    export CARGO_TARGET_DIR="$PWD/target" CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_BUILD_JOBS=1 RUSTC_WRAPPER=
    cargo test --offline --frozen --no-default-features --lib --jobs 1 -- thermal::fragment_trials --test-threads=1 --nocapture
) > "$out/mixed.log" 2>&1

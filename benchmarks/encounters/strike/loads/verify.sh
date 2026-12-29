#!/bin/bash
# Inside the exported trial-saturn directory. Keep this target separate.
set -eu
export CARGO_TARGET_DIR="$PWD/test-build" CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_BUILD_JOBS=1 RUSTC_WRAPPER=
cargo test --offline --frozen --no-default-features --lib --jobs 1 -- thermal::fragment_trials --test-threads=1 --nocapture
cargo test --offline --frozen --no-default-features --lib --jobs 1 -- thermal:: flight::debris:: t05_dry_debris \
    an_earlier_remote_fracture t07_moving_seams t07_exposure t07_rotating_support t07_water bare_tank_supports \
    t04_tear t04_tapered_tear guided_landing --test-threads=1 --nocapture

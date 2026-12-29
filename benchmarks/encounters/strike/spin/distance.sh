#!/bin/bash
set -eu
cd "$1"
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true ASTRAL_KSP_PARTS= ASTRAL_PHYSICS_THREADS=1
export CARGO_TARGET_DIR="$PWD/target" ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_OPT_LEVEL=0
timeout -k 1 155 cargo test --offline --frozen --no-default-features --lib -- spin_orbit_probe guided_landing --test-threads=1 --nocapture

#!/bin/bash
set -euo pipefail
cd "$1"
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true ASTRAL_KSP_PARTS= ASTRAL_PHYSICS_THREADS=1
export CARGO_TARGET_DIR="$PWD/target" ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_OPT_LEVEL=0
timeout -k 3 210 cargo test --offline --frozen --lib --no-default-features -- \
    ground::spin:: ground::fast_ground:: t07_terrain t07_first_contact terrain::edits::sweep_tests \
    splash::tests independent_landing_rings t07_ridge guided_landing \
    t07_a_brief_unload t07_clear_prefix t07_grazing t07_forecast_keeps t07_crossing_a_crease \
    t07_shallow_pass t07_excavation_wakes t09_formation_and_impact_replay \
    mixed_terrain_survives_recording_and_snapshot terrain_cut_beneath_landed_craft_survives_snapshot \
    --test-threads=1

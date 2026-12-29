#!/bin/bash
set -eu
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true
d=benchmarks/encounters/strike/loads
out=$1
python3 -B "$d/export.py" "$out/sizes" trial saturn
python3 -B "$d/storage.py" "$out/sizes"
(
    cd "$out/sizes"
    CARGO_TARGET_DIR="$PWD/target" CARGO_PROFILE_PLAY_OPT_LEVEL=1 \
        cargo build --offline --frozen --profile play --jobs 1 --no-default-features --example saturn_crash
) >"$out/sizes.log" 2>&1
mkdir "$out/storage"
export ASTRAL_PHYSICS_THREADS=4
for name in 500 250 fly; do
    stem="$out/storage/$name"
    set -- parked "$name" 181
    if [ "$name" = "fly" ]; then set -- fly 120 1200; fi
    "$out/sizes/target/play/examples/saturn_crash" --trace "$@" >"$stem.trace" 2>"$stem.log"
    cmp "$stem.trace" "$out/cold/stock-4-$name.csv"
done

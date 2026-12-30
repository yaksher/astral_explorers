#!/bin/bash
# Fresh output directory containing stock and trial saturn_crash executables.
set -euo pipefail
D=$(cd "${1:?pass the pin directory}" && pwd)
mkdir -p "$D/home"
export HOME="$D/home" ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
unset ASTRAL_KSP_PARTS
for args in "parked 500 181" "parked 250 181" "fly 120 1200"; do
    key=${args// /-}
    for arm in stock trial; do
        for workers in 1 4; do
            export ASTRAL_PHYSICS_THREADS="$workers"
            "$D/$arm" --trace $args > "$D/$arm-$workers-$key.csv" 2>/dev/null
        done
        cmp "$D/$arm-1-$key.csv" "$D/$arm-4-$key.csv"
        # Discard the wall clock field and the stderr timing summary.
        "$D/$arm" $args 2>/dev/null | cut -d, -f1,2,4- > "$D/$arm-scene-$key.csv"
    done
done

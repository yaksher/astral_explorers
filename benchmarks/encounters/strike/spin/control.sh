#!/bin/bash
# The small executable's trace mode zeros all timings, including on shortened steps.
set -euo pipefail
here=$(pwd)
for arm in "$@"; do
    export ASTRAL_STOCK_PARTS="$here/$arm/content/parts.toml" ASTRAL_KSP_PARTS=
    for n in ${WORKERS:-1 4}; do
        export ASTRAL_PHYSICS_THREADS=$n
        timeout -k 2 30 "$arm/target/release/examples/fast_work" trace 1 \
            pair-head pair-glance pair-opposed pair-clear pair-slow tank-head tank-slow tank-clear \
            ground-normal ground-oblique ground-ridge ground-clear ground-slow ground-earth ground-earth-intact ground-landing \
            > "$arm/control-$n.csv"
        cmp "$1/control-1.csv" "$arm/control-$n.csv"
    done
done

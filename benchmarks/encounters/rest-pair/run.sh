#!/bin/bash
# All clocks below are simulation clocks. Execute the private pin only.
set -euo pipefail
d="$PWD/dist/20-rest-pair"
(cd "$d" && shasum -a 256 -c pin.sha256)
export ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
unset ASTRAL_KSP_PARTS ASTRAL_EXPLORERS_PROFILE FAST_TIME REST_SEED REST_BEGIN
for n in 4 1; do
    arm="$d/workers-$n"
    mkdir "$arm"
    export ASTRAL_PHYSICS_THREADS="$n"
    export HOME="$d/private/home" TMPDIR="$d/private/tmp" XDG_DATA_HOME="$d/private/data" XDG_CONFIG_HOME="$d/private/config" XDG_CACHE_HOME="$d/private/cache"
    "$d/observer" --test-threads=1 flight::ground::crater_coast:: flight::intercraft::sleep:: \
        t07_rocking_ring t07_terrain_rolling_hull t07_saturn_v_rests \
        persistent_stack_wakes t05_dry_debris t05_floor_strike t05_separating_tanks \
        t05_a_squeezed t05_gentle_large t05_a_failed_skin > "$d/tests-$n.log"
    grep -q 'test result: ok. 25 passed;' "$d/tests-$n.log"
    for mode in common natural game; do
        for scene in 500 250 fly; do
            export REST_OUT="$arm/$mode-$scene" REST_MODE="$mode" REST_CASE="$scene"
            if [[ $scene == 500 ]]; then export REST_TICKS=7200; else export REST_TICKS=1800; fi
            mkdir "$REST_OUT"
            "$d/observer" --ignored --exact flight::intercraft::observer::follow >> "$d/runs-$n.log"
        done
    done
done
diff -qr "$d/workers-1" "$d/workers-4"
# Give the other game cases the same number of ordinary requests as parked 500.
for n in 4 1; do
    export ASTRAL_PHYSICS_THREADS="$n" REST_MODE=game REST_TICKS=7200
    for scene in 250 fly; do
        export REST_OUT="$d/workers-$n/long-game-$scene" REST_CASE="$scene"
        mkdir "$REST_OUT"
        "$d/observer" --ignored --exact flight::intercraft::observer::follow >> "$d/long-$n.log"
        head -n 1801 "$REST_OUT/calls.csv" | cmp "$d/workers-$n/game-$scene/calls.csv" -
    done
done
diff -qr "$d/workers-1" "$d/workers-4"

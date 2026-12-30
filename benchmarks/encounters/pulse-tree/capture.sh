#!/bin/bash
# Supply a new directory with only the three pinned executables.
set -euo pipefail
D=$(cd "${1:?pass the pin directory}" && pwd)
for name in stock trial observe; do
    test -x "$D/$name"
done
mkdir "$D/observed" "$D/home"
export HOME="$D/home" ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
unset ASTRAL_KSP_PARTS PULSE_FIXED PULSE_STOCK PULSE_COLD
for args in "parked 500 181" "parked 250 181" "fly 120 1200"; do
    key=${args// /-}
    for arm in stock trial; do
        ASTRAL_PHYSICS_THREADS=4 "$D/$arm" --trace $args > "$D/$arm-4-$key.csv" 2>/dev/null
    done
    ASTRAL_PHYSICS_THREADS=1 "$D/trial" --trace $args > "$D/trial-1-$key.csv" 2>/dev/null
    export ASTRAL_PHYSICS_THREADS=4
    for arm in stock trial cold; do
        unset PULSE_STOCK PULSE_COLD
        case "$arm" in
            stock) export PULSE_STOCK=1 ;;
            cold) export PULSE_COLD=1 ;;
        esac
        export PULSE_OUT="$D/observed/$arm-$key"
        mkdir "$PULSE_OUT"
        "$D/observe" --trace $args > "$PULSE_OUT/state.csv" 2> "$PULSE_OUT/run.log"
        if [[ "$args" = parked* ]]; then
            PULSE_FIXED=1 "$D/observe" --trace $args > "$PULSE_OUT/fixed.csv" 2> "$PULSE_OUT/fixed.log"
        fi
    done
done
python3 -B "$(dirname "$0")/check.py" "$D"

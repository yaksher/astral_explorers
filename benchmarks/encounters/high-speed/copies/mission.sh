#!/bin/sh
# No timing comparison. Use the ordinary record pass or omit --record-only for all restores.
set -eu
src=$(cd "$1" && pwd)
mkdir "$2"
out=$(cd "$2" && pwd)
export ASTRAL_KSP_PARTS= ASTRAL_PHYSICS_THREADS=4
for arm in stock reuse; do
    export ASTRAL_STOCK_PARTS="$src/$arm/content/parts.toml"
    timeout -k 2 240 "$src/$arm/target/release/examples/mission_replay" "$out/$arm" \
        ${3:+"$3"} > "$out/$arm.log"
    for name in lune formation closing impact avoid; do
        cmp "benchmarks/mission/$name.kmr" "$out/$arm/$name.kmr"
    done
    grep 'ContactGroup' "$out/$arm.log" | cmp benchmarks/mission/contacts.txt -
    python3 -B benchmarks/mission/replay_events.py "$out/$arm.log"
    grep -E 'touchdown|landed|workers=|closest sampled range|Landed' "$out/$arm.log"
done

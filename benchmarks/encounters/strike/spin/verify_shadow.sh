#!/bin/bash
# Invoke only on the shadow export, never on either timing binary.
set -euo pipefail
cd "$1"
export ASTRAL_KSP_PARTS= ASTRAL_STOCK_PARTS="$PWD/content/parts.toml" LC_ALL=C
exe=target/release/examples/fast_work
for n in ${WORKERS:-1 4}; do
    export ASTRAL_PHYSICS_THREADS=$n
    for mode in stock shadow; do
        unset SPIN_APPLY
        if [ "$mode" = shadow ]; then export SPIN_APPLY=1; fi
        timeout -k 2 60 "$exe" trace 1 pair-head pair-glance pair-opposed pair-clear pair-slow tank-head tank-slow tank-clear \
            ground-normal ground-oblique ground-ridge ground-clear ground-slow ground-earth ground-earth-intact ground-landing \
            > "$mode-$n.csv" 2> "$mode-$n.log"
        cmp ../base-small/control-1.csv "$mode-$n.csv"
        grep '^pose,' "$mode-$n.log" > "$mode-$n.poses"
        if [ "$n" -gt 1 ]; then sort -o "$mode-$n.poses" "$mode-$n.poses"; fi
        { cat fields.csv; grep '^spin,' "$mode-$n.log"; } > "$mode-$n.counts"
    done
    cmp "stock-$n.poses" "shadow-$n.poses"
    shasum -a 256 *-"$n".poses
    if [ -f src/contact/rim.rs ]; then
        for mode in stock shadow; do
            grep '^wall,' "$mode-$n.log" > "$mode-$n.walls"
            if [ "$n" -gt 1 ]; then sort -o "$mode-$n.walls" "$mode-$n.walls"; fi
        done
        cmp "stock-$n.walls" "shadow-$n.walls"
        shasum -a 256 *-"$n".walls
    fi
done

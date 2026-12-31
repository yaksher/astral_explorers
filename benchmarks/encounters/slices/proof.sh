#!/bin/sh
. benchmarks/encounters/slices/env.sh
mkdir -p "$D/proof"
for workers in 4 1; do
    export ASTRAL_PHYSICS_THREADS=$workers
    for case in 500 250 fly; do
        "$D/bin/stock" proof "$case" > "$D/proof/$workers-stock-$case.csv"
        for mode in proof fine; do
            "$D/bin/sliced" "$mode" "$case" > "$D/proof/$workers-$mode-$case.csv"
        done
    done
    "$D/bin/sliced" session > "$D/proof/$workers-session.txt"
done
python3 -B "$P/verify.py" "$D/proof" "$@" > "$D/verified.csv"
cat "$D/verified.csv" "$D/proof/"*-session.txt

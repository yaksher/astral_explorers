#!/bin/sh
# Run only within a granted quiet-host window. Six fresh-process pairs per case.
. benchmarks/encounters/slices/env.sh
export ASTRAL_PHYSICS_THREADS=4
mkdir "$D/clock"
shasum -a 256 "$D/bin/stock" "$D/bin/sliced" > "$D/clock/binaries.txt"
for block in 1 2 3 4 5 6; do
    mkdir "$D/clock/$block"
    case "$block" in
        1|4) set -- 500 250 fly ;;
        2|5) set -- 250 fly 500 ;;
        3|6) set -- fly 500 250 ;;
    esac
    case "$block" in
        1|3|5) arms="stock sliced" ;;
        *) arms="sliced stock" ;;
    esac
    for case in "$@"; do
        for arm in $arms; do
            echo "$block $case $arm"
            "$D/bin/$arm" clock "$case" > "$D/clock/$block/$arm-$case.csv"
        done
    done
done

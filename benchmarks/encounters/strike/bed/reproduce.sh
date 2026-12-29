#!/bin/bash
# From repository root, in an untimed window. Each export gets a new target.
set -euo pipefail
P=benchmarks/encounters/strike/bed
T=${1:?fresh output directory}
mkdir "$T"
export CARGO_BUILD_JOBS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 RUSTC_WRAPPER=
unset BED_SHADOW BED_SRC BED_OPT BED_ALL BED_RESTORE BED_DISABLE BED_TROUGH BED_INPUT
python3 -m zipfile -e "$P/variants.zip" "$T/patches"
run() { python3 -B "$P/run_bed.py" "$@"; }
phase() { python3 -B "$P/phases.py" "$@"; }
run "$T/plain-v1" --build plain --out "$T/plain"
run "$T/check-v2" --build observed --out "$T/stock" --compare "$T/plain"
phase "$T/check-v2" "$T/extras"
for arm in wall blanket; do
    run "$T/$arm-v1" --build observed --patch "$T/patches/$arm.patch" --out "$T/$arm" --case normal --case oblique --case ridge
done
for arm in prior refit; do
    run "$T/$arm-v2" --build observed --patch "$T/patches/$arm.patch" --out "$T/$arm"
    phase "$T/$arm-v2" "$T/$arm-extras"
done
run "$T/prior-clean" --build plain --patch "$T/patches/prior.patch" --out "$T/prior-plain"
BED_DISABLE=1 run "$T/prior-v2" --case normal --case oblique --out "$T/disabled" --compare "$T/stock"
BED_RESTORE=1 run "$T/prior-clean" --case normal --case oblique --out "$T/restored-fleet"
for arm in stock wall prior refit; do
    python3 -B "$P/rays.py" "$T/check-v2" "$T/$arm/ground-normal" "$T/$arm/ground-oblique"
done
for arm in extras prior-extras refit-extras; do
    python3 -B "$P/rays.py" "$T/check-v2" "$T/$arm/groove/ground-normal"
done
export BED_SRC=114f2fb7e55cec6a4513878ef84916c0f3174f6f
run "$T/source-clean" --build plain --out "$T/source-plain"
run "$T/source-obs" --build observed --out "$T/source-observed" --compare "$T/source-plain"
BED_DISABLE=1 run "$T/source-obs" --case normal --case oblique --out "$T/source-disabled" --compare "$T/plain"
BED_RESTORE=1 run "$T/source-clean" --case normal --case oblique --out "$T/source-restore"
phase "$T/source-obs" "$T/source-phases"
python3 -B "$P/mirror.py" "$T/check-v2" "$T/source-obs" "$T/mirror"
BED_SHADOW=1 run "$T/shadow-v2" --build observed --out "$T/shadow2" --case normal --compare "$T/source-plain"
phase "$T/shadow-v2" "$T/shadow-extra" n-minus n-plus n-late groove steep
O=$T/reports
mkdir "$O"
python3 -B "$P/checks.py" "$T" "$O"
python3 -B "$P/source.py" "$T" "$O"
python3 -B "$P/reduce.py" "$T" "$O/full"
python3 -B "$P/recovery.py" "$T" "$O"
python3 -B "$P/response.py" "$O"
python3 -B "$P/budget.py" "$T" "$O"
python3 -B "$P/footprint.py" >"$O/footprint.csv"

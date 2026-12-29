#!/bin/bash
# Run from the tested checkout. Reference directory is from bed/reproduce.sh.
set -euo pipefail
out=${1:?fresh output directory}
old=$(cd "${2:?reference bed directory}" && pwd)
rev=$(git rev-parse "${3:?source revision}^{commit}")
export BED_SRC="$rev" CARGO_BUILD_JOBS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 RUSTC_WRAPPER=
unset BED_SHADOW BED_OPT BED_ALL BED_RESTORE BED_DISABLE BED_TROUGH BED_INPUT
git diff --quiet "$rev" -- src/ground.rs src/contact.rs src/contact/rim.rs src/debris.rs src/intercraft.rs src/flight.rs
d=benchmarks/encounters/strike
p="$d/bed"
mkdir "$out"
out=$(cd "$out" && pwd)
mkdir "$out/reports"
for name in stock extras plain; do ln -s "$old/$name" "$out/$name"; done
run() { python3 -B "$p/run_bed.py" "$@"; }
run "$out/clean" --build plain --out "$out/prior-plain"
run "$out/observer" --build observed --out "$out/prior" --compare "$out/prior-plain"
python3 -B "$p/phases.py" "$out/observer" "$out/prior-extras"
python3 -B "$d/audit/compare.py" "$d/audit" "$out/prior" "$out/prior-extras" "$out/reports/pins.csv"
cmp "$d/audit/prior.csv" "$out/reports/pins.csv"
BED_RESTORE=1 run "$out/clean" --case normal --case oblique --out "$out/restored-fleet"
BED_DISABLE=1 run "$out/observer" --case normal --case oblique --out "$out/disabled" --compare "$out/plain"
python3 -B "$p/checks.py" "$out" "$out/reports"
cmp "$p/proofs.csv" "$out/reports/proofs.csv"
python3 -B "$p/mirror.py" "$old/check-v2" "$out/observer" "$out/mirror"
cmp "$out/mirror/mirror.csv" "$p/mirror.csv"

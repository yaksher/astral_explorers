#!/bin/bash
set -euo pipefail
cd "$1"
export ASTRAL_STOCK_PARTS="$PWD/content/parts.toml" ASTRAL_PHYSICS_THREADS=1 ASTRAL_KSP_PARTS=
exe=target/release/examples
timeout -k 2 40 "$exe/fast_work" trace 1 ground-normal ground-oblique ground-ridge ground-clear ground-slow ground-earth ground-earth-intact ground-landing > ground.csv 2> ground.log
for case in 'parked 500 181' 'parked 250 181' 'fly 120 1200'; do
    read -r mode speed steps <<< "$case"
    timeout -k 2 40 "$exe/saturn_crash" --trace "$mode" "$speed" "$steps" > "$speed.csv" 2> "$speed.log"
done
cat fields.csv > counts.csv
grep -h '^spin,' ground.log {500,250,120}.log >> counts.csv

#!/bin/bash
# Build diagnostics independently of the clocked releases.
set -euo pipefail
out=${1:?relative three-arm output}
d=benchmarks/encounters/strike/spin
root="$out/diagnostics"
mkdir "$root"
ln -s ../wall-small "$root/base-small"
ln -s ../final-small "$root/trial-small"
# The original resume.sh reads only the release artifacts and writes into root.
bash "$d/resume.sh" "$root"
mkdir -p "$root/replay/shadow"
(cd "$out/final-small" && tar -cf - Cargo.toml Cargo.lock build.rs src examples native content tests benchmarks) | tar -xf - -C "$root/replay/shadow"
python3 -B "$d/profile.py" "$root/replay/shadow" shadow > "$root/replay/shadow/fields.csv"
bash "$d/build.sh" "$root/replay/shadow" fast_work > "$root/shadow.log" 2>&1
# Keep the control input outside the clean release trees.
mkdir "$root/replay/base-small"
cp "$out/check/wall-small-1.csv" "$root/replay/base-small/control-1.csv"
WORKERS="1 2 4 5" bash "$d/verify_shadow.sh" "$root/replay/shadow"

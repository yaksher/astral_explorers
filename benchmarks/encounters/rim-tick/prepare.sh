#!/bin/bash
# Generate the same non-incremental, lock-and-pin script against the same archive.
set -euo pipefail
base=benchmarks/encounters/rim-arrival
git diff --exit-code 34a1c73f7ead242cf65af62e9912e79e5cfc0a0f -- "$base"
python3 -B "$base/check.py"
sed -e 's/rim-arrival/rim-tick/g' -e '/^python3 -B/d' "$base/prepare.sh" | bash
d=dist/20-rim-tick
sed 's@/workers-@/screen-@g;s@/export-@/screen-log-@g;/^for n/i\
unset RIM_STUDIES
' "$d/run.sh" > "$d/screen.sh"

#!/bin/bash
# Stop before the second invocation unless all three stock routes fail.
set -euo pipefail
d=dist/20-rim-tick
b=benchmarks/encounters/rim-tick
bash "$d/screen.sh"
RIM_STUDIES=$(python3 -B "$b/check.py" --screen "$d/screen-1")
test "$RIM_STUDIES" = center,toward,flush || exit 1
export RIM_STUDIES
bash "$d/run.sh"
python3 -B "$b/check.py" --raw "$d"

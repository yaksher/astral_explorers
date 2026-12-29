#!/bin/bash
set -euo pipefail
x=$1
d=benchmarks/encounters/profile-confirm
pilot=benchmarks/encounters/profile-crash
spin=benchmarks/encounters/strike/spin
ref=benchmarks/encounters/strike/combined/raw.zip
python3 -B "$d/verify_build.py" "$x" > "$x/ids.csv"
python3 -B "$pilot/coverage.py" "$x" | cmp - "$x/coverage.txt"
(cd "$x/source"; shasum -a 256 -c ../train/source.sha > ../source-check.log)
(cd "$x"; shasum -a 256 -c hashes.txt tool.sha)
unzip -p "$pilot/raw.zip" ref/small.csv | cmp - "$x/base-small/control-1.csv"
for pair in "1 4" "2 5"; do
    dir=$x/check-${pair/ /-}
    timeout -k 2 140 python3 -B "$spin/run.py" check "$x" "$dir" $pair
    for n in $pair; do
        for arm in base trial; do
            for c in 500 250 fly small; do
                unzip -p "$ref" "check/final-$c-$n.csv" | cmp - "$dir/$arm-$c-$n.csv"
            done
        done
    done
done
python3 -B - "$x" <<'PY'
import sys
from pathlib import Path
sys.path.insert(0, 'benchmarks/encounters/strike/spin')
from run import ARMS, launch, refs, nonclock, require
root = Path(sys.argv[1]).resolve()
expected = nonclock(refs(root)["small"])
for n in (1, 2, 4, 5):
    for arm in ARMS:
        require(nonclock(launch(root, arm, "small", n, False)) == expected, (arm, n))
        print(arm, n, "supplemental plain", len(expected))
PY

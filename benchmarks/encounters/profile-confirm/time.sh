#!/bin/bash
# Use only with an exclusive grant after checking quiet host and all controls.
set -euo pipefail
x=$1
d=benchmarks/encounters/profile-confirm
s=$x/series
test -s "$s/preflight.log"
test ! -e "$s/order.log"
test "$(grep -c '^verified ' "$x/replay.log")" -eq 40
test "$(grep -c '1562 restored paths' "$x/replay.log")" -eq 8
test "$(grep -c 'supplemental plain 71' "$x/check.log")" -eq 8
python3 -B "$d/plan.py" order | cmp - "$d/order.txt"
python3 -B "$d/verify_build.py" "$x" > "$s/before.csv"
cmp "$x/ids.csv" "$s/before.csv"
(cd "$x"; shasum -a 256 -c hashes.txt)
timeout -k 2 "${2:-210}" python3 -B "$d/plan.py" clock "$x" > "$s/order.log"
python3 -B "$d/verify_build.py" "$x" > "$s/after.csv"
cmp "$x/ids.csv" "$s/after.csv"
awk '{print $NF}' "$s/order.log" | cmp - "$d/order.txt"
wc -l "$s/order.log"
head -1 "$s/order.log"
tail -1 "$s/order.log"
date -u

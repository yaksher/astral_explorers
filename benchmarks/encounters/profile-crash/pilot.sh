#!/bin/bash
# Run only after an exclusive CPU reservation and a reviewed live preflight.
set -euo pipefail
x=$1
d=benchmarks/encounters/profile-crash
s=benchmarks/encounters/strike/spin
test -s "$x/pilot/preflight.log"
test ! -e "$x/pilot/order.log"
test "$(grep -c '^verified ' "$x/replay.log")" = 40
test "$(grep -c 'supplemental plain 71' "$x/check.log")" = 8
python3 -B "$d/identity.py" "$x" > "$x/pilot/before.csv"
cmp "$x/ids.csv" "$x/pilot/before.csv"
(cd "$x"; shasum -a 256 -c hashes.txt)
timeout -k 2 45 python3 -B "$s/run.py" clock "$x" "$x/pilot/clock" 6 > "$x/pilot/order.log"
test "$(wc -l < "$x/pilot/order.log")" -eq 56
python3 -B "$d/identity.py" "$x" > "$x/pilot/after.csv"
cmp "$x/ids.csv" "$x/pilot/after.csv"
head -1 "$x/pilot/order.log"
tail -1 "$x/pilot/order.log"
date -u

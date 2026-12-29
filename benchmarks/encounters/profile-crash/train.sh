#!/bin/bash
# No held-out workload may run against this binary. Drop the example's own clocks.
set -euo pipefail
root=$(cd "$1" && pwd)
cd "$root"
tool=tool/bin/llvm-profdata
export ASTRAL_PHYSICS_THREADS=4 ASTRAL_KSP_PARTS= ASTRAL_STOCK_PARTS="$root/source/content/parts.toml"
test ! -e train.profdata
test -z "$(ls -A raw)"
for speed in 350 450; do
    export LLVM_PROFILE_FILE="$root/raw/$speed.profraw"
    timeout -k 2 100 train/target/release/examples/saturn_crash parked "$speed" 181 2>/dev/null |
        cut -d, -f1-2,4- > "raw/$speed.csv"
    test "$(wc -l < "raw/$speed.csv")" -eq 182
    test -s "$LLVM_PROFILE_FILE"
done
unset LLVM_PROFILE_FILE
"$tool" merge --failure-mode=any raw/350.profraw raw/450.profraw -o train.profdata
"$tool" show --all-functions --counts train.profdata > counts.txt
grep -q 'Instrumentation level: IR' counts.txt
shasum -a 256 raw/* train.profdata counts.txt > hashes.txt

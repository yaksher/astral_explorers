#!/bin/bash
# Extract function annotations from the exact Rust bitcode linked into the executables.
set -euo pipefail
cd "$1"
arm=$2
lib=$(sed -n 's/^astral_explorers=//p' "$arm/saturn_crash.args")
member=$(tool/bin/llvm-ar t "$lib" | grep '\.rcgu\.o$')
if [ "$arm" = train ]; then
    tool/bin/llvm-ar p "$lib" "$member" | tool/bin/llvm-dis - -o - |
        LC_ALL=C grep -E '^@__prof[dc]_' > "$arm/params.txt"
    exit 0
fi
[[ "$arm" = trial || "$arm" = base ]]
for example in fast_work mission_replay; do
    grep -Fx "astral_explorers=$lib" "$arm/$example.args" >/dev/null
done
shasum -a 256 "$lib" > "$arm/library.sha"
tool/bin/llvm-ar p "$lib" "$member" | tool/bin/llvm-dis - -o - |
    LC_ALL=C grep -E '^define |^![0-9]+ = !\{!"(function_entry_count|ProfileSummary)' > "$arm/functions.txt"

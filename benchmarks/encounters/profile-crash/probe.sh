#!/bin/bash
# Confirm the compiler consumes a cross-crate IR profile before any game build.
set -euo pipefail
d=benchmarks/encounters/profile-crash
root=$(cd "$1" && pwd)
p="$root/probe"
tool="$root/tool/bin/llvm-profdata"
mkdir "$p" "$p/use"
common=(--edition 2024 -O -Ccodegen-units=1 -Clto=thin)
rustc "${common[@]}" --crate-type=rlib -Cprofile-generate="$p" "$d/probe.rs" --out-dir "$p"
rustc "${common[@]}" --extern probe="$p/libprobe.rlib" -Cprofile-generate="$p" "$d/harness.rs" --out-dir "$p"
LLVM_PROFILE_FILE="$p/three.profraw" "$p/harness" > "$p/generated.txt"
"$tool" merge "$p/three.profraw" -o "$p/three.profdata"
"$tool" show --function choose --counts "$p/three.profdata"
rustc "${common[@]}" --crate-type=rlib -Cprofile-use="$p/three.profdata" -Cllvm-args=-pgo-warn-missing-function \
    --emit=link,llvm-ir "$d/probe.rs" --out-dir "$p/use"
id=$(sed -n 's/^define .*@choose(.*!prof !\([0-9]*\).*/\1/p' "$p"/use/*.ll)
grep -F "!${id} = !{!\"function_entry_count\", i64 16384}" "$p"/use/*.ll
rustc "${common[@]}" --extern probe="$p/use/libprobe.rlib" "$d/harness.rs" --out-dir "$p/use"
"$p/use/harness" | cmp "$p/generated.txt" -

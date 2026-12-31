#!/bin/bash
# Reuse the verified overlay, logs and lock/pin procedure in a new output root.
set -euo pipefail
old=benchmarks/encounters/cap-patch
new=benchmarks/encounters/rim-extreme
git diff --exit-code 5df28bab6996cb5de6d3d5840aa3de26311d83d8 -- "$old"
out=dist/20-rim-extreme
mkdir -p dist
mkdir "$out"
echo '*' > "$out/.gitignore"
mkdir "$out/overlay"
for file in observe.py run.sh build.sh; do
    sed -e 's/20-cap-patch/20-rim-extreme/g' \
        -e 's@benchmarks/encounters/cap-patch@dist/20-rim-extreme/overlay@g' \
        -e 's/^mkdir "$OUT"$/test -d "$OUT"/' \
        "$old/$file" > "$out/overlay/$file"
done
cp "$old/probe.rs" "$out/overlay/probe.rs"
patch -d "$out/overlay" -p0 < "$new/probe.patch"

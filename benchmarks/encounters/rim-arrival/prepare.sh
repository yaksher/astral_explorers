#!/bin/bash
# Stage the single non-incremental test in a fresh task directory. No builds here.
set -euo pipefail
old=benchmarks/encounters/cap-patch
new=benchmarks/encounters/rim-arrival
git diff --exit-code db32593c02bbece00ba4ce6824cac1226ae0aa39 -- "$old" benchmarks/encounters/rim-extreme
python3 -B "$new/geometry.py"
out=dist/20-rim-arrival
mkdir -p dist
mkdir "$out"
echo '*' > "$out/.gitignore"
cp "$old/probe.rs" "$out/probe.rs"
patch -d "$out" -p0 < benchmarks/encounters/rim-extreme/probe.patch
sed -e 's/20-cap-patch/20-rim-arrival/g' -e 's@encounters/cap-patch@encounters/rim-arrival@g' \
    -e 's/^mkdir "$OUT"$/test -d "$OUT"/' -e 's@/usr/bin/lockf -k @/usr/bin/lockf -k -t 0 @' \
    -e 's/src\/{lib,intercraft}/src\/{lib,intercraft,encounter}/' \
    -e 's/^cargo test/CARGO_INCREMENTAL=0 cargo test/' \
    -e 's/import hashlib, json, os, shutil/import hashlib, json, os, subprocess/' \
    -e "s/shutil.copy2(pin, dest)/subprocess.run(['\/bin\/cp', '-c', pin, dest], check=True)/" \
    -e '/^cd "$OUT\/source"/a\
df -k .\
test "$(df -k . | tail -1 | tr -s " " | cut -d " " -f 4)" -ge 3565159 || exit 75
' "$old/build.sh" > "$out/build.sh"
sed 's/20-cap-patch/20-rim-arrival/g' "$old/run.sh" > "$out/run.sh"

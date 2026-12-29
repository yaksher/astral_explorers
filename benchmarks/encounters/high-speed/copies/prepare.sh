#!/bin/sh
# Run from the project root with an unused directory. Only the export is patched.
set -eu
base=4d371a116782c2a6d87f27c48b97ba2ba857f063
mkdir "${1:?supply a fresh directory}"
out=$(cd "$1" && pwd)
for arm in stock reuse; do
    mkdir "$out/$arm"
    git archive "$base" Cargo.toml Cargo.lock build.rs src examples tests native/portrait.h \
        benchmarks/mission/support_cpu.rs benchmarks/orbit 'benchmarks/air/*.craft' \
        'benchmarks/mission/*.kmr' benchmarks/rover/course23-304.ktr \
        'content/*.toml' 'content/terrain/*.dem' 'content/terrain/*.tile' 'content/terrain/*.sea' |
        tar -xf - -C "$out/$arm"
done
patch -F 0 -d "$out/reuse" -p1 < "$PWD/benchmarks/encounters/high-speed/copies/reuse.patch"

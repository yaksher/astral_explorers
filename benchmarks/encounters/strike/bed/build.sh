#!/bin/bash
# Run one build at a time. Never reuse another arm's Cargo target.
set -euo pipefail
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true
unset CARGO_TARGET_DIR
mkdir -p "$1"
o=$(cd "$1" && pwd)
p="$PWD/benchmarks/encounters/strike/bed"
d="$PWD/benchmarks/encounters/high-speed"
arm=$2
case "$arm" in
    stock) revision=745014cfc0dc218d7e23eb528278aedfe56a8138 ;;
    wall) revision=${3:?supply the wall commit or a patch} ;;
    *) exit 1 ;;
esac
for mode in saturn small; do
    folder="$o/$arm-$mode"
    exe=saturn_crash
    mkdir "$folder"
    src=$revision
    if test -f "$revision"; then
        src=745014cfc0dc218d7e23eb528278aedfe56a8138
    fi
    git archive "$src" Cargo.toml Cargo.lock build.rs src examples native content tests benchmarks/air benchmarks/orbit benchmarks/mission benchmarks/frame/contract.metal benchmarks/spaceplane benchmarks/rover | tar -xf - -C "$folder"
    if test -f "$revision"; then
        patch -s -d "$folder" -p1 < "$revision"
    fi
    if test "$mode" = small; then
        python3 -B "$d/work/fixture.py" "$folder" "$folder/src/intercraft/fast_pair.rs" "$folder/src/ground/fast_ground.rs"
        exe=fast_work
    fi
    (cd "$folder" && cargo build -j1 --offline --frozen --release --no-default-features --example "$exe" --message-format=json-render-diagnostics > "$o/$arm-$mode.jsonl") >"$o/$arm-$mode.log" 2>&1 || { tail -30 "$o/$arm-$mode.log"; exit 1; }
    mkdir -p "$o/bin/$arm"
    cp "$folder/target/release/examples/$exe" "$o/bin/$arm/$exe"
    shasum -a 256 "$o/bin/$arm/$exe"
done

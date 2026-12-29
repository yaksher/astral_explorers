#!/bin/bash
set -eu
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true
unset CARGO_TARGET_DIR
d=benchmarks/encounters/strike/patch
out=$1
arm=$2
shift 2
mkdir -p "$out/bin/$arm"
for mode in saturn small; do
    dir="$out/$arm-$mode"
    python3 -B "$d/export.py" "$dir" "$arm" "$mode" "$@"
    exe=saturn_crash
    if [ "$mode" = small ]; then exe=fast_work; fi
    (cd "$dir" && cargo build --offline --frozen --release --no-default-features --jobs 1 --example "$exe") >"$dir.log" 2>&1 || { tail -30 "$dir.log"; exit 1; }
    cp "$dir/target/release/examples/$exe" "$out/bin/$arm/"
    shasum -a 256 "$out/bin/$arm/$exe"
done

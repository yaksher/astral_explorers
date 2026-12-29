#!/bin/bash
# Diagnostic exports use separate build trees. Run after capturing the cold release traces.
set -eu
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true
export CARGO_PROFILE_PLAY_OPT_LEVEL=1
unset CARGO_TARGET_DIR
d=benchmarks/encounters/strike/patch
out=$1
mkdir -p "$out/observers"
for arm in stock batch; do
    dir="$out/$arm-probe"
    python3 -B "$d/export.py" "$dir" "$arm" observe
    (cd "$dir" && cargo build --profile play --offline --frozen --jobs 1 --no-default-features \
        --example saturn_crash --example fast_work)
    ln -s "$(cd "$dir" && pwd)/target/play/examples" "$out/observers/$arm"
    python3 -B "$d/driver.py" trace "$out/$arm-counts" "$out/observers" "$arm"
done
python3 -B "$d/export.py" "$out/path" stock small
python3 -B "$d/path.py" "$out/path"
(cd "$out/path" && cargo build --profile play --offline --frozen --jobs 1 --no-default-features \
    --example saturn_crash)
mkdir "$out/path-counts"
for name in 500 250 fly; do
    args=(parked "$name" 181)
    if [ "$name" = fly ]; then args=(fly 120 1200); fi
    for i in 1 2 3; do
        stem="$out/path-counts/$i-$name"
        ASTRAL_PHYSICS_THREADS=4 python3 -c \
            'import subprocess,sys; subprocess.run(sys.argv[1:],check=True,timeout=60)' \
            "$out/path/target/play/examples/saturn_crash" --trace "${args[@]}" \
            >"$stem.csv" 2>"$stem.log"
        cmp "$out/cold/stock-4-$name.csv" "$stem.csv"
    done
done

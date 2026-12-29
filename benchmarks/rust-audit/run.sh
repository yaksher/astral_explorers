#!/bin/sh
# Run from the repository root with an unused output directory.
set -eu
base=f3ccbff87c0fa99b9d977775b08d4b92d78c4a61
probe="$PWD/benchmarks/rust-audit"
mkdir "${1:?supply a new directory}"
out=$(cd "$1" && pwd)
mkdir "$out/source"
git archive "$base" Cargo.toml Cargo.lock build.rs src examples tests native/portrait.h \
    'content/*.toml' 'content/terrain/*.dem' 'content/terrain/*.tile' 'content/terrain/*.sea' |
    tar -xf - -C "$out/source"
cd "$out/source"
cp "$probe/clone_allocations.rs" examples/
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER=
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_OPT_LEVEL=0
export CARGO_TARGET_DIR="$out/target" ASTRAL_PHYSICS_THREADS=1
export ASTRAL_STOCK_PARTS="$PWD/content/parts.toml" ASTRAL_KSP_PARTS=
rustc -Vv
cargo -V

# Change only the exported sources. Use the same target to reuse dependencies.
for arm in stock stage stage_bus; do
    case "$arm" in
        stage) patch -F 0 -p1 < "$probe/stage.patch" ;;
        stage_bus) patch -F 0 -p1 < "$probe/bus.patch" ;;
    esac
    cargo build --frozen --no-default-features --example clone_allocations
    for run in first repeat; do
        "$CARGO_TARGET_DIR/debug/examples/clone_allocations" "$out/$arm-$run.bin" > "$out/$arm-$run.csv"
        cmp "$out/stock-first.bin" "$out/$arm-$run.bin"
    done
    cmp "$out/$arm-first.csv" "$out/$arm-repeat.csv"
    echo "$arm"
    cat "$out/$arm-first.csv"
done
wc -c "$out/stock-first.bin"

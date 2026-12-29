#!/bin/sh
# Keep both plain clocks separate from the allocation observers.
set -eu
src=$(cd "${1:?path from prepare.sh}" && pwd)
suite="$PWD/benchmarks/encounters/high-speed/copies"
audit="$PWD/benchmarks/rust-audit"
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER=
for arm in stock reuse; do
    root=$src/$arm
    cmp -s "$audit/clone_allocations.rs" "$root/examples/clone_allocations.rs" || cp "$audit/clone_allocations.rs" "$root/examples/"
    cp "$suite/cases.rs" "$root/examples/common/copy_cases.rs"
    for bin in clock observe; do
        cp "$suite/$bin.rs" "$root/examples/copy_$bin.rs"
    done
    sed -n '/^const DT:/p; /^fn parked(/,/^}/p' "$root/examples/saturn_crash.rs" >> "$root/examples/common/copy_cases.rs"
    sed -n '/^fn digest(/,/^}/p' "$root/examples/saturn_crash.rs" >> "$root/examples/copy_observe.rs"
    cp "$suite/counter.rs" "$root/examples/common/copy_counter.rs"
    (
        cd "$root"
        export CARGO_TARGET_DIR="$root/target"
        cargo build --release --frozen --no-default-features --example saturn_crash --example mission_replay \
            --example copy_observe --example clone_allocations --example copy_clock
    )
done

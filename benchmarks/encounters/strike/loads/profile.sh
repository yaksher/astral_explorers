#!/bin/bash
# Diagnostics only. No release measurements use these exports.
set -eu
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true
export ASTRAL_PHYSICS_THREADS=4
d=benchmarks/encounters/strike/loads
out=$1

build_profile() {
    (cd "$1" && CARGO_TARGET_DIR="$PWD/target" CARGO_PROFILE_PLAY_OPT_LEVEL=1 \
        cargo build --offline --frozen --profile play --jobs 1 --no-default-features --example saturn_crash
    ) >"$1.log" 2>&1
}

capture_profile() {
    local binary=$1 prefix=$2 name
    for name in 500 250 fly; do
        set -- parked "$name" 181
        if [ "$name" = fly ]; then set -- fly 120 1200; fi
        "$binary" --trace "$@" >"$prefix$name.csv" 2>"$prefix$name.log"
    done
}

# On a later integration, compare with an unmodified export of that very
# commit. Its model or trajectory may differ from the historical archive.
if [ "$#" -eq 2 ]; then
    rev=$(git rev-parse --verify "$2^{commit}")
    mkdir -p "$out"
    echo "$rev" > "$out/revision.txt"
    python3 -B "$d/export.py" "$out/reference" stock saturn --revision "$rev"
    python3 -B "$d/export.py" "$out/profile" stock observe --revision "$rev"
    build_profile "$out/reference"
    mkdir "$out/control"
    capture_profile "$out/reference/target/play/examples/saturn_crash" "$out/control/"
else
    python3 -B "$d/export.py" "$out/profile" stock observe
fi
build_profile "$out/profile"
mkdir "$out/counts"
for run in 1 2 3; do
    capture_profile "$out/profile/target/play/examples/saturn_crash" "$out/counts/$run-"
done
if [ "$#" -eq 2 ]; then
    python3 -B "$d/phase.py" "$out" "$out/phase" "$out/control"
else
    python3 -B "$d/phase.py" "$out" "$out/phase"
fi

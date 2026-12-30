#!/bin/bash
# Run in a disposable clean checkout at the game root. Keep only the pins and observations.
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export P="$PWD/benchmarks/encounters/local-yield"
export D="$PWD/dist/14-yield-trace"
git diff --quiet HEAD -- src examples || exit 1
mkdir -p dist
mkdir "$D"
printf '*\n' > "$D/.gitignore"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" sh -eu <<'BUILD'
patches=""
restore() {
    for patch in $patches; do git apply -R "$P/$patch.patch"; done
    patches=""
}
apply() {
    git apply "$P/$1.patch"
    patches="$1 $patches"
}
pin() {
    touch -c src/lib.rs src/main.rs examples/saturn_crash.rs
    cargo build --frozen --release --no-default-features --example saturn_crash
    cp "$CARGO_TARGET_DIR/release/examples/saturn_crash" "$D/$1"
    shasum -a 256 "$D/$1"
}
trap restore EXIT
pin stock
apply candidate
pin trial
apply events
apply offers
pin observed
restore
apply events
pin events
BUILD
git diff --quiet HEAD -- src examples
bash "$P/capture.sh" "$D"
export HOME="$D/home" ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
unset ASTRAL_KSP_PARTS OMIT_OFFER
for args in "parked 250 181" "parked 500 181" "fly 120 1200"; do
    key=${args// /-}
    for mode in events observed omit; do
        pin="$D/$mode"
        unset OMIT_OFFER
        if [ "$mode" = omit ]; then
            [ "$key" = parked-250-181 ] || continue
            export OMIT_OFFER=2
            pin="$D/observed"
        fi
        for workers in 1 4; do
            export ASTRAL_PHYSICS_THREADS=$workers
            out="$D/$mode-$workers-$key"
            "$pin" --trace $args 2>&1 >"$out.csv" | sed '/ simulated_s=/d' >"$out.log"
            "$pin" $args 2>/dev/null | cut -d, -f1,2,4- >"$out-work.csv"
        done
    done
done
python3 -B "$P/trace.py" "$D"

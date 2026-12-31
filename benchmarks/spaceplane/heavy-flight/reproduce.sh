#!/bin/bash
# Run from the checkout root. Keep compiler output in the common target.
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
here="$PWD/benchmarks/spaceplane/heavy-flight"
mkdir -p dist/31-heavy-flight
run="$(mktemp -d "$PWD/dist/31-heavy-flight/repeat.XXXXXXXX")"
export run
printf '*\n' > "$run/.gitignore"
echo "Kite output $run"
export HOME="$run/home" TMPDIR="$run/scratch" XDG_DATA_HOME="$run/data"
export XDG_CACHE_HOME="$run/data" XDG_CONFIG_HOME="$run/data"
mkdir "$HOME" "$TMPDIR" "$XDG_DATA_HOME" "$run/engine"
# Only the scratch directories created by this invocation are disposable.
trap 'rm -rf "$run/engine" "$run/home" "$run/scratch" "$run/data"' EXIT
git archive c2b07ca5ff56e6502b202f0fdf6a04b2e1240689 \
    src native content Cargo.toml Cargo.lock build.rs examples tools | tar -x -C "$run/engine"
(
    cd "$run/engine"
    cp "$here/trial.rs" examples/heavy_flight.rs
    cp "$here/cases.txt" examples/kite-cases.txt
    cp "$here/kite.craft" examples/kite.craft
    export ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
    /usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" sh -ec '
        touch -c build.rs src/lib.rs src/main.rs examples/heavy_flight.rs
        CARGO_INCREMENTAL=0 RUSTC_WRAPPER= cargo build --frozen --profile play \
            --no-default-features --example heavy_flight
        cp "$CARGO_TARGET_DIR/play/examples/heavy_flight" "$run/check"
    '
    "$run/check" "$run/flight" > "$run/checks.txt"
)
python3 -B "$here/check.py" "$run/flight"
cmp "$here/checks.txt" "$run/checks.txt"
for file in states.csv results.csv touches.csv; do
    cmp "$here/$file" "$run/flight/$file"
done
echo "All three routes match the recorded tables."

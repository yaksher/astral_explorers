#!/bin/sh
# From the repository root in a clean disposable worktree at the indicated base.
# Use one distinct output directory, with no untracked changes under src or native.
set -eu
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
d=benchmarks/frame/terrain-cost
out="$PWD/dist/51-terrain-cost"
export ASTRAL_PHYSICS_THREADS=4 ASTRAL_KSP_PARTS='' ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
mkdir -p "$out/home" "$out/tmp"
export TMPDIR="$out/tmp/" CFFIXED_USER_HOME="$out/home"
if [ "${1:-}" != locked ]; then
    git diff --exit-code HEAD -- src native build.rs content Cargo.toml Cargo.lock
    exec /usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" sh "$0" locked "$@"
fi

pin_release() {
    mkdir "$out/$1"
    # This shared target can have an apparently fresh binary from another branch.
    touch -c build.rs src/lib.rs src/main.rs
    cargo build --locked --release --bin astral-explorers -v > "$out/$1/build.log" 2>&1
    cp "$CARGO_TARGET_DIR/release/astral-explorers" "$out/$1/"
    cp "$CARGO_TARGET_DIR/release/astral-explorers.d" "$out/$1/"
    git diff HEAD -- src native > "$out/$1/source.patch"
    shasum -a 256 "$out/$1/astral-explorers"
}

case "$2" in
    base)
        pin_release base
        python3 -B "$d/fixtures.py" "$out" > "$out/fixtures.log" 2>&1
        git apply "$d/observer.patch"
        pin_release observe-base
        git apply -R "$d/observer.patch"
        ;;
    trial)
        git apply "$d/candidate.patch"
        # The observer's eviction hunk straddles the spacing precheck.
        sed -e 's/let center = tile.cube(0.5, 0.5).normalized();/let center = patch.center;/' \
            -e 's/!changed.affects_grid(body, center, halo, step)/step >= fade || !changed.affects_grid(body, center, halo, step)/' \
            "$d/observer.patch" > "$out/observe-trial.patch"
        touch -c build.rs src/lib.rs src/main.rs
        cargo test --locked --lib --bin astral-explorers -- terrain:: landscape:: mission_profile:: --test-threads=4 > "$out/test.log" 2>&1
        pin_release trial
        git apply "$out/observe-trial.patch"
        pin_release observe-trial
        git apply -R "$out/observe-trial.patch"
        git apply -R "$d/candidate.patch"
        ;;
    *) echo "Expected base or trial" >&2; exit 1 ;;
esac
git diff --exit-code HEAD -- src native

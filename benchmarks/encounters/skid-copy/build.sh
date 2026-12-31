#!/bin/bash
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export RUSTC_WRAPPER= CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export ROOT="$PWD" TOOL="$PWD/benchmarks/encounters/skid-copy" D="$PWD/dist/23-skid-copy"
export ARM="$D/$1" BUILD="$2"
test ! -e "$ARM"
mkdir -p "$ARM/source"
export HOME="$ARM/home" XDG_DATA_HOME="$ARM/data" TMPDIR="$ARM/scratch" XDG_CACHE_HOME="$ARM/cache" XDG_CONFIG_HOME="$ARM/config"
mkdir -p "$HOME" "$XDG_DATA_HOME" "$TMPDIR" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME"
git rev-parse HEAD > "$ARM/revision"
git archive HEAD Cargo.lock Cargo.toml build.rs src native examples tests | tar -x -C "$ARM/source"
ln -s "$PWD/content" "$ARM/source/content"
ln -s "$PWD/benchmarks" "$ARM/source/benchmarks"
cd "$ARM/source"
if [[ -n "${3:-}" ]]; then
    shasum -a 256 "$TOOL/$3" > "$ARM/patch.sha"
    /usr/bin/patch --batch -p1 < "$TOOL/$3" > "$ARM/patch.log"
fi
if [[ "$BUILD" == observe ]]; then
    python3.14 -B "$TOOL/instrument.py"
elif [[ "$BUILD" == release ]]; then
    sed '/^fn main()/,$d' examples/saturn_crash.rs > examples/skid_time.rs
    cat "$TOOL/release.rs" >> examples/skid_time.rs
    shasum -a 256 examples/skid_time.rs > "$ARM/example.sha"
fi
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" /bin/bash "$TOOL/locked.sh"

#!/bin/bash
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export RUSTC_WRAPPER= CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export TOOL="$PWD/benchmarks/encounters/opening-alloc" ARM="$PWD/dist/23-opening-alloc/$1"
export BUILD="${2:-stock}"
[[ "$1" =~ ^[a-zA-Z0-9_-]+$ ]]
[[ "$BUILD" == stock || "$BUILD" == trial || "$BUILD" == tests ]]
revision=525f8ccf0a14e21313cb15b7510b9045006962ab
test ! -e "$ARM"
mkdir -p "$ARM/source"
export HOME="$ARM/home" XDG_DATA_HOME="$ARM/data" TMPDIR="$ARM/scratch" XDG_CACHE_HOME="$ARM/cache" XDG_CONFIG_HOME="$ARM/config"
mkdir -p "$HOME" "$XDG_DATA_HOME" "$TMPDIR" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME"
git diff --exit-code "$revision" -- content
git archive "$revision" Cargo.lock Cargo.toml build.rs src native examples tests | tar -x -C "$ARM/source"
ln -s "$PWD/content" "$ARM/source/content"
ln -s "$PWD/benchmarks" "$ARM/source/benchmarks"
echo "$revision" > "$ARM/revision"
cd "$ARM/source"
if [[ "$BUILD" != stock ]]; then
    /usr/bin/patch --batch -p1 < "$TOOL/reuse.patch" > "$ARM/patch.log"
    shasum -a 256 "$TOOL/reuse.patch" | cut -d ' ' -f1 > "$ARM/patch.sha"
fi
if [[ "$BUILD" != tests ]]; then
    python3.14 -B "$TOOL/overlay.py"
else
    python3.14 -B "$TOOL/control_overlay.py"
fi
if [[ "${3:-}" == prepare ]]; then exit 0; fi
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" /bin/bash "$TOOL/locked.sh"

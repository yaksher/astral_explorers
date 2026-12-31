#!/bin/bash
# Run in an isolated worktree with the observer patch already applied.
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export OUT="$PWD/dist/23-crash-horizon/${1:?arm}"
case "$1" in stock|trial|chord) ;; *) exit 1;; esac
test -f "$PWD/examples/saturn_crash.rs"
test "$(git rev-parse --show-toplevel)" = "$PWD"
test ! -e "$OUT/saturn_crash"
mkdir -p "$OUT"/{tmp,home,data}
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" RUSTC_WRAPPER=
export HOME="$OUT/home" TMPDIR="$OUT/tmp" XDG_DATA_HOME="$OUT/data"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" /bin/bash -ec '
    touch build.rs native/portrait.h src/lib.rs src/intercraft.rs src/debris.rs examples/saturn_crash.rs
    git rev-parse HEAD > "$OUT/build.log"
    rustc -vV >> "$OUT/build.log"
    cargo build --locked --release --no-default-features --example saturn_crash >> "$OUT/build.log" 2>&1 || { cat "$OUT/build.log"; exit 1; }
    exe="$CARGO_TARGET_DIR/release/examples/saturn_crash"
    for file in build.rs src/lib.rs src/intercraft.rs src/debris.rs examples/saturn_crash.rs; do
        grep -Fq "${PWD// /\\ }/$file" "$exe.d"
    done
    cp "$exe" "$exe.d" "$OUT/"
    shasum -a 256 "$OUT/saturn_crash" >> "$OUT/build.log"
    if [[ "$OUT" != */stock ]]; then
        cargo test --locked --lib --no-default-features --no-run --message-format=json > "$OUT/tests.json" 2>> "$OUT/build.log"
        python3 -B benchmarks/encounters/horizon/pin.py
        shasum -a 256 "$OUT/library-tests" >> "$OUT/build.log"
    fi
    cat "$OUT/build.log"
'

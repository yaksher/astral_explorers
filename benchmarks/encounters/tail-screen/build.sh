#!/bin/bash
# Run at checkout root. Use the common target for *all* crate artifacts.
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" RUSTC_WRAPPER=
base=525f8ccf0a14e21313cb15b7510b9045006962ab
export ROOT="$PWD" D="$PWD/dist/23-tail-screen" B="$PWD/benchmarks/encounters/tail-screen"
mkdir -p "$ROOT/dist"
mkdir "$D"
printf '*\n' > "$D/.gitignore"
mkdir "$D/source" "$D/home" "$D/tmp" "$D/data"
export HOME="$D/home" TMPDIR="$D/tmp" XDG_DATA_HOME="$D/data"
git diff --quiet "$base" -- content benchmarks/air benchmarks/orbit benchmarks/mission/support_cpu.rs \
    benchmarks/rover/course23-304.ktr benchmarks/mission/{impact,avoid,lune}.kmr
git archive "$base" Cargo.toml Cargo.lock build.rs src examples tests native | tar -xf - -C "$D/source"
echo "$base" > "$D/base"
ln -s "$ROOT/content" "$D/source/content"
ln -s "$ROOT/benchmarks" "$D/source/benchmarks"
cd "$D/source"
python3 -B "$B/prepare.py"
shasum -a 256 src/{lib,tail,debris,debris_parallel,intercraft}.rs examples/{saturn_crash,common/markers}.rs > "$D/source.sha256"
cmp "$B/source.sha256" "$D/source.sha256"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" /bin/bash -eu <<'LOCKED'
rustc -Vv > "$D/rustc"
touch build.rs native/portrait.h src/{lib,debris,debris_parallel,tail,intercraft}.rs examples/{saturn_crash,common/markers}.rs
cargo build --offline --locked --profile play --no-default-features --example saturn_crash --message-format=json > "$D/build.json"
python3 -B "$B/pin.py" build
touch src/lib.rs
cargo test --offline --locked --profile play --no-default-features --lib --no-run --message-format=json > "$D/test.json"
python3 -B "$B/pin.py" test
shasum -a 256 "$D/driver" "$D/library-tests" > "$D/pins"
LOCKED

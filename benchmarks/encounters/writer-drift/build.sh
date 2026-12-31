#!/bin/sh
# Run at the checkout root, with a fresh output path below dist/23-writer-drift.
set -eu
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export RUSTC_WRAPPER=
root="$PWD"
out="$root/dist/23-writer-drift/$1"
mkdir "$out"
mkdir "$out/home" "$out/data" "$out/scratch"
export HOME="$out/home" XDG_DATA_HOME="$out/data" XDG_CONFIG_HOME="$out/home" XDG_CACHE_HOME="$out/home" TMPDIR="$out/scratch"
unset ASTRAL_KSP_PARTS ASTRAL_STOCK_PARTS WRITER_WINDOW
python3 -B benchmarks/encounters/writer-drift/overlay.py "$out/source"
cd "$out/source"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" /bin/sh -eu -c '
  touch build.rs native/portrait.h native/host.m src/lib.rs src/main.rs src/mission.rs src/physics_worker.rs src/writer_drift.rs examples/saturn_crash.rs examples/common/markers.rs
  rustc -Vv > ../toolchain.txt
  cargo build --frozen --release --bin astral-explorers --message-format=json-render-diagnostics > ../build.jsonl 2> ../build.log
  python3 -B "$1/check_build.py" ../build.jsonl
  cp "$CARGO_TARGET_DIR/release/astral-explorers" ../writer
  cd ..
  shasum -a 256 writer source/src/main.rs source/src/mission.rs source/src/physics_worker.rs source/src/writer_drift.rs source/content/parts.toml > SHA256SUMS
' sh "$root/benchmarks/encounters/writer-drift"

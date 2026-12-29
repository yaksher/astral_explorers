#!/bin/bash
# Build in an unused private directory outside any shared Cargo target.
set -euo pipefail
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true
unset CARGO_TARGET_DIR
w="$PWD"
d="$w/benchmarks/encounters/high-speed"
mkdir -p "$1"
o=$(cd "$1" && pwd)
py=${PYTHON:-python3}

build_arm() {
  local revision="$1" arm="$2" mode="$3"
  local folder="$o/$arm-$mode" exe=saturn_crash
  mkdir "$folder"
  git archive "$revision" Cargo.toml Cargo.lock build.rs src examples native content tests benchmarks/air benchmarks/orbit benchmarks/mission benchmarks/frame/contract.metal benchmarks/spaceplane benchmarks/rover | tar -xf - -C "$folder"
  if [ "$mode" = small ]; then
      "$py" -B "$d/work/fixture.py" "$folder" "$w/src/intercraft/fast_pair.rs" "$w/src/ground/fast_ground.rs"
      exe=fast_work
  fi
  (cd "$folder" && cargo build --offline --frozen --release --no-default-features --example "$exe" --message-format=json-render-diagnostics > "$o/$arm-$mode.jsonl") >"$o/$arm-$mode.log" 2>&1 || { tail -40 "$o/$arm-$mode.log"; return 1; }
  mkdir -p "$o/bin/$arm"
  cp "$folder/target/release/examples/$exe" "$o/bin/$arm/$exe"
  shasum -a 256 "$o/bin/$arm/$exe"
}

for mode in saturn small; do
  build_arm 4d371a116782c2a6d87f27c48b97ba2ba857f063 stock "$mode"
  build_arm d42d14526582d995769c80b0a7044e46e505966b combined "$mode"
done
mkdir "$o/report"
"$py" -B "$d/combined/measure.py" identity "$o/bin" | tee "$o/report/identity.csv"
rustc -vV > "$o/report/rustc.txt"
"$py" -B "$d/combined/measure.py" trace "$o/report" "$o/bin" > "$o/trace.log"

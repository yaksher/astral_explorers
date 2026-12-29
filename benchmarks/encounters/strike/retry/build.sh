#!/bin/bash
# One fresh release tree per arm. Neither runtime contains shadow hooks.
set -euo pipefail
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true
d=$(cd "$(dirname "$0")" && pwd)
arm="$1"
patch="${2:-}"
base=745014cfc0dc218d7e23eb528278aedfe56a8138
mkdir "$arm"
arm=$(cd "$arm" && pwd)
git archive "$base" Cargo.toml Cargo.lock build.rs src examples native content tests benchmarks/air benchmarks/orbit benchmarks/mission benchmarks/frame/contract.metal benchmarks/spaceplane benchmarks/rover | tar -xf - -C "$arm"
if [ -n "$patch" ]; then
  cp "$patch" "$arm/trial.patch"
  (cd "$arm" && patch --batch -p1 <trial.patch)
  case $(basename "$patch") in
    prefix.patch) manifest="$d/prefix.sha256" ;;
    claim.patch) manifest="$d/claim/claim.sha256" ;;
    *) echo "unknown trial" >&2; exit 1 ;;
  esac
  (cd "$arm" && shasum -a256 -c "$manifest")
fi
python3 -B benchmarks/encounters/high-speed/work/fixture.py "$arm" "$arm/src/intercraft/fast_pair.rs" "$arm/src/ground/fast_ground.rs"
cd "$arm"
shasum -a 256 src/{debris,debris_parallel,flight,intercraft,ground}.rs examples/{saturn_crash,fast_work}.rs >source.sha256
rustc -vV >compiler.txt
export CARGO_TARGET_DIR="$arm/target" CARGO_BUILD_BUILD_DIR="$arm/target"
cargo build -j1 --frozen --offline --release --no-default-features --example saturn_crash --example fast_work --message-format=json-render-diagnostics >artifacts.jsonl 2>build.log
shasum -a 256 -c source.sha256
mkdir bin
cp target/release/examples/{saturn_crash,fast_work} bin/
shasum -a 256 bin/* >binaries.sha256

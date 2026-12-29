#!/bin/bash
set -euo pipefail
d=benchmarks/encounters/profile-crash
root=$(cd "$1" && pwd)
rev=04ffed92d58354c07bd4daaa8f0612dd26bc92c1
export CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER=
export RUSTC_WORKSPACE_WRAPPER="$PWD/$d/wrap.sh" PGO_ROOT="$root" PGO_ARM=$2
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS LLVM_PROFILE_FILE
if [ "$2" = train ]; then
    mkdir "$root/source" "$root/raw"
    git archive "$rev" Cargo.toml Cargo.lock build.rs src examples native/portrait.h content tests \
        benchmarks/air benchmarks/orbit benchmarks/mission benchmarks/frame/contract.metal \
        benchmarks/spaceplane benchmarks/rover | tar -xf - -C "$root/source"
    python3 -B benchmarks/encounters/high-speed/work/fixture.py "$root/source" \
        "$root/source/src/intercraft/fast_pair.rs" "$root/source/src/ground/fast_ground.rs"
    examples=(--example saturn_crash)
else
    [[ "$2" = base || "$2" = trial ]]
    examples=(--example saturn_crash --example fast_work --example mission_replay)
fi
arm="$root/$2"
mkdir "$arm"
ln -s ../source/content "$arm/content"
ln -s ../source/src "$arm/src"
ln -s ../source/examples "$arm/examples"
cd "$root/source"
find . -type f -print0 | LC_ALL=C sort -z | xargs -0 shasum -a 256 > "$arm/source.sha"
cmp "$arm/source.sha" "$root/train/source.sha"
export CARGO_TARGET_DIR="$arm/target"
timeout -k 4 540 cargo build --release --frozen --offline --no-default-features \
    "${examples[@]}" --message-format=json-render-diagnostics > "$arm/build.jsonl" 2> "$arm/build.log"

#!/bin/bash
set -euo pipefail
d=benchmarks/encounters/profile-confirm
root=$(cd "$1" && pwd)
rev=04ffed92d58354c07bd4daaa8f0612dd26bc92c1
export CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER=
export RUSTC_WORKSPACE_WRAPPER="$PWD/$d/wrapper.sh" PGO_ROOT="$root" PGO_ARM=$2
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS LLVM_PROFILE_FILE
if [ "$2" = train ]; then
    mkdir "$root/source" "$root/raw"
    git archive "$rev" Cargo.toml Cargo.lock build.rs src examples native content tools tests benchmarks |
        tar -xf - -C "$root/source"
    targets=(--example saturn_crash)
else
    [[ "$2" = base || "$2" = trial ]]
    targets=(--example saturn_crash --example mission_replay --bin astral-explorers)
fi
arm="$root/$2"
mkdir "$arm"
ln -s ../source/content "$arm/content"
cd "$root/source"
find . -type f -print0 | LC_ALL=C sort -z | xargs -0 shasum -a 256 > "$arm/source.sha"
cmp "$arm/source.sha" "$root/train/source.sha"
df -h .
export CARGO_TARGET_DIR="$arm/target"
timeout -k 4 540 cargo build --release --frozen --offline "${targets[@]}" \
    --message-format=json-render-diagnostics > "$arm/build.jsonl" 2> "$arm/build.log"

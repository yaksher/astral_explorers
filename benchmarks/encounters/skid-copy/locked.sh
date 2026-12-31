#!/bin/bash
set -euo pipefail
[[ "$PWD" == "$ARM/source" ]]
touch build.rs src/lib.rs src/terrain/edits.rs native/portrait.h
if [[ "$BUILD" == observe ]]; then
    touch examples/skid_copy.rs
    cargo build --frozen --profile play --example skid_copy --message-format=json > "$ARM/log.json"
    python3.14 -B "$TOOL/pin.py" skid_copy
elif [[ "$BUILD" == tests ]]; then
    cargo test --frozen --profile play --lib --no-run --message-format=json > "$ARM/log.json"
    python3.14 -B "$TOOL/pin.py" astral_explorers
elif [[ "$BUILD" == release ]]; then
    touch examples/skid_time.rs
    cargo build --frozen --release --example skid_time --message-format=json > "$ARM/log.json"
    python3.14 -B "$TOOL/pin.py" skid_time
else
    exit 2
fi

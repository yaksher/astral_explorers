#!/bin/bash
set -euo pipefail
test "$PWD" = "$ARM/source"
test ! -e "$ARM/pin"
test "$(df -k . | awk 'END {print $4}')" -gt 2097152
find src native examples -type f -exec touch {} +
touch build.rs
if [[ "$BUILD" == tests ]]; then
    cargo test --frozen --profile play --lib --no-run --message-format=json > "$ARM/log.json"
    python3.14 -B "$TOOL/../skid-copy/pin.py" astral_explorers
else
    cargo build --frozen --profile play --example opening_alloc --message-format=json > "$ARM/log.json"
    python3.14 -B "$TOOL/../skid-copy/pin.py" opening_alloc
fi

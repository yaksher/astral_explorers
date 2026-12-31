#!/bin/bash
# Mac host only. Enter GO only on the coordinator's explicit signal.
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
exec /usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" /opt/homebrew/bin/python3.14 -Bu benchmarks/encounters/skid-copy/reserve.py

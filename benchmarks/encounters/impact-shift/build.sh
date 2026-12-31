#!/bin/bash
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
python3 -B benchmarks/encounters/impact-shift/lab.py build "$@"

#!/bin/sh
# Native, offline host checks. No Cargo build. Run from the checkout root.
set -eu
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR WRITER_WINDOW
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export LC_ALL=C
r=benchmarks/encounters/writer-pilot
case "${1:-}" in
    readiness) exec python3 -Bu "$r/host.py" ;;
    verify) exec python3 -Bu "$r/window.py" verify ;;
    reserve) exec /usr/bin/lockf -k -t 0 "$CARGO_TARGET_DIR/astral-flight-round.lock" "$(command -v python3)" -Bu "$r/window.py" reserve ;;
    *) echo 'Use readiness, verify or reserve' >&2; exit 2 ;;
esac

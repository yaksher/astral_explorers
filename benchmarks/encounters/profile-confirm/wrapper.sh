#!/bin/bash
# Log the exact post-wrapper invocation. Cargo queries carry no crate name.
set -euo pipefail
[ "${2:-}" = --crate-name ] || exec "$@"
source=
kind=
previous=
for arg in "$@"; do
    if [ "$previous" = --crate-type ]; then kind=$arg; fi
    case "$arg" in *.rs) source=$arg ;; esac
    previous=$arg
done
case "$3/$kind/$source" in
    astral_explorers/lib/src/lib.rs) key=game ;;
    astral_explorers/bin/src/main.rs) key=desktop ;;
    saturn_crash/bin/examples/saturn_crash.rs) key=saturn_crash ;;
    mission_replay/bin/examples/mission_replay.rs) key=mission_replay ;;
    build_script_build/bin/build.rs) key=build ;;
    *) echo "Unexpected workspace target: $3/$kind/$source" >&2; exit 2 ;;
esac
case "$PGO_ARM/$key" in
    train/game|train/saturn_crash) set -- "$@" "-Cprofile-generate=$PGO_ROOT/raw" ;;
    trial/game) set -- "$@" "-Cprofile-use=$PGO_ROOT/train.profdata" \
        -Cllvm-args=-pgo-warn-missing-function -Cllvm-args=-no-pgo-warn-mismatch=false ;;
esac
set -C
printf '%s\n' "$@" > "$PGO_ROOT/$PGO_ARM/$key.args"
exec "$@"

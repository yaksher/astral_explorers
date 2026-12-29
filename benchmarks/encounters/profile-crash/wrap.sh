#!/bin/bash
# Cargo workspace wrapper. Dependencies and build scripts pass through unchanged.
set -eu
crate=probe
if [ "$2" = --crate-name ]; then crate=$3; fi
case "$PGO_ARM/$crate" in
    train/astral_explorers|train/saturn_crash)
        set -- "$@" "-Cprofile-generate=$PGO_ROOT/raw" ;;
    trial/astral_explorers)
        set -- "$@" "-Cprofile-use=$PGO_ROOT/train.profdata" \
            -Cllvm-args=-pgo-warn-missing-function -Cllvm-args=-no-pgo-warn-mismatch=false ;;
esac
printf '%s\n' "$@" > "$PGO_ROOT/$PGO_ARM/$crate.args"
exec "$@"

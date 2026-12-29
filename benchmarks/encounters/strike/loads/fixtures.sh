#!/bin/bash
# Additional cfg(test) source and compile-time fixtures, for private test exports only.
set -eu -o pipefail
test ! -e "$1/.git"
git archive 745014cfc0dc218d7e23eb528278aedfe56a8138 native benchmarks/mission benchmarks/air \
    benchmarks/rover benchmarks/spaceplane benchmarks/orbit benchmarks/frame/contract.metal | tar -x -C "$1"

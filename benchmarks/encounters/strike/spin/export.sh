#!/bin/bash
# Prepare a fresh isolated source tree. Small and profile include the same stock fixtures.
set -euo pipefail
dst=${1:?fresh directory}
kind=${2:?saturn, small or profile}
here=benchmarks/encounters/strike/spin
mkdir "$dst"
git archive 745014cfc0dc218d7e23eb528278aedfe56a8138 Cargo.toml Cargo.lock build.rs src examples native/portrait.h content tests benchmarks/air benchmarks/orbit benchmarks/mission benchmarks/frame/contract.metal benchmarks/spaceplane benchmarks/rover | tar -xf - -C "$dst"
case $kind in
    saturn) ;;
    small|profile)
        python3 -B benchmarks/encounters/high-speed/work/fixture.py "$dst" "$dst/src/intercraft/fast_pair.rs" "$dst/src/ground/fast_ground.rs"
        if [ "$kind" = profile ]; then
            python3 -B "$here/profile.py" "$dst" > "$dst/fields.csv"
        fi ;;
    *) exit 1 ;;
esac

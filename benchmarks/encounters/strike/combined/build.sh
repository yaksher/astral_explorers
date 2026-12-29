#!/bin/bash
# One isolated export and fresh release target per executable. Run at the repo root.
set -euo pipefail
out=${1:?private output}
rev=$(git rev-parse --verify "${2:?combined revision}^{commit}")
base=745014cfc0dc218d7e23eb528278aedfe56a8138
bed=4348c9c26c0380e5de2738e38110e4daa21a79c1
spin=2bee15fed5e2c72eab6d5deca54d4b0cea08841b
d=benchmarks/encounters/strike/spin
mkdir -p "$out"
# Verify the control replaces exactly the spin changes. Reconstruct the 3-way
# resolution in wall.sh, then compare each combined file with the actual tip.
scratch="$out/source-check"
mkdir "$scratch"
git diff --name-only "$base" "$spin" -- src > "$scratch/files"
printf '%s\n' src/contact.rs src/debris.rs src/ground.rs src/ground/spin.rs | cmp - "$scratch/files"
for f in ground.rs contact.rs debris.rs; do
    git show "$bed:src/$f" > "$scratch/bed-$f"
    for t in "$base" "$spin"; do
        git show "$t:src/$f" | sed 's/let hit = hull\.solve(/let hit = hull.solve_from(/' > "$scratch/$t-$f"
    done
    git merge-file -p "$scratch/bed-$f" "$scratch/$base-$f" "$scratch/$spin-$f" > "$scratch/joint-$f"
    git show "$rev:src/$f" | cmp - "$scratch/joint-$f"
done
git diff --quiet "$spin" "$rev" -- src/ground/spin.rs
git diff --quiet "$base" "$rev" -- src/thermal.rs examples/saturn_crash.rs benchmarks/encounters/high-speed/work
printf '%s\n' "$base" "$rev" "$bed" "$spin" > "$scratch/revisions"
for arm in ${ARMS:-base wall final}; do
    for kind in saturn small; do
        p="$out/$arm-$kind"
        if [ "$arm" = base ]; then
            bash "$d/export.sh" "$p" "$kind"
        else
            mkdir "$p"
            git archive "$rev" Cargo.toml Cargo.lock build.rs src examples native/portrait.h content tests benchmarks/air benchmarks/orbit benchmarks/mission benchmarks/frame/contract.metal benchmarks/spaceplane benchmarks/rover |
                tar -xf - -C "$p"
            if [ "$arm" = wall ]; then
                git archive "$bed" src/ground.rs src/contact.rs src/debris.rs | tar -xf - -C "$p"
                mv "$p/src/ground/spin.rs" "$scratch/$kind-spin.rs"
            else
                test "$arm" = final
            fi
            if [ "$kind" = small ]; then
                python3 -B benchmarks/encounters/high-speed/work/fixture.py "$p" "$p/src/intercraft/fast_pair.rs" "$p/src/ground/fast_ground.rs"
            fi
        fi
        name=saturn_crash
        if [ "$kind" = small ]; then name=fast_work; fi
        bash "$d/build.sh" "$p" "$name" > "$out/$arm-$kind.log" 2>&1
    done
done

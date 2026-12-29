#!/bin/bash
# Optional compatibility check on a disposable export with a separate rim-response patch.
# Pass the unmodified base-small directory, a fresh output directory and the wall patch.
set -euo pipefail
base=$(cd "$1" && pwd)
x=$2
patch_file=$(cd "$(dirname "$3")" && pwd)/$(basename "$3")
d=benchmarks/encounters/strike/spin
mkdir "$x"
mkdir "$x/spin"
git archive "${4:-da99c757e98f0ca870d13290200e7152faed7723}" src/ground.rs src/ground/spin.rs src/contact.rs src/debris.rs | tar -xf - -C "$x/spin"
shasum -a 256 "$patch_file" > "$x/wall.sha"
for arm in base-small trial-small shadow; do
    p="$x/$arm"
    bash "$d/export.sh" "$p" small
    mkdir -p "$p/src/contact"
    (cd "$p"; patch -p1 -f -F 0 < "$patch_file")
    if [ "$arm" = base-small ]; then continue; fi
    for src in contact.rs debris.rs ground.rs; do
        # A one-line overlap in contact_step. Normalize only the solve
        # spelling for the merge. Preserve the new rim argument.
        for tree in "$base" "$x/spin"; do
            sed 's/let hit = hull\.solve(/let hit = hull.solve_from(/' "$tree/src/$src" > "$p/$(basename "$tree")-$src"
        done
        git merge-file -p "$p/src/$src" "$p/$(basename "$base")-$src" "$p/spin-$src" > "$p/merged"
        mv "$p/merged" "$p/src/$src"
    done
    cp "$x/spin/src/ground/spin.rs" "$p/src/ground/spin.rs"
    if [ "$arm" = shadow ]; then
        python3 -B "$d/profile.py" "$p" shadow > "$p/fields.csv"
    fi
done

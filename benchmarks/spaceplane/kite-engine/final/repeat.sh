#!/bin/bash
# From the checkout root. Absolute read-only pins and previous 281eab45 export.
set -euo pipefail
: "${OLD:?}" "${LADDER:?}" "${OBSERVER:?}" "${PREVIOUS_APP:?}" "${FINAL_APP:?}"
here="$PWD/benchmarks/spaceplane/kite-engine"
kite="$here/../heavy-flight"
mkdir -p dist/31-kite-final
run="$(mktemp -d "$PWD/dist/31-kite-final/repeat.XXXXXXXX")"
printf '*\n' > "$run/.gitignore"
echo "Kite comparison $run"
unset ASTRAL_EXPLORERS_PROFILE ASTRAL_EXPLORERS_PRESENT
export HOME="$run/home" TMPDIR="$run/tmp" XDG_DATA_HOME="$run/data"
export XDG_CONFIG_HOME="$run/data" XDG_CACHE_HOME="$run/data"
mkdir "$HOME" "$TMPDIR" "$run/data" "$run/source" "$run/historical" "$run/cross"
trap 'rm -rf "$run/source" "$run/home" "$run/tmp" "$run/data"' EXIT
git archive ef21a49a8f51f9d3f4b03acd3db73134aa58fbb4 content/parts.toml | tar -x -C "$run/source"
(
    cd "$run/source"
    export ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
    mkdir examples
    cp "$kite/kite.craft" examples/
    cp "$kite/cases.txt" examples/kite-cases.txt
    shasum -a 256 "$LADDER" "$OBSERVER" "$PREVIOUS_APP" "$FINAL_APP" "$ASTRAL_STOCK_PARTS" \
        | cut -d' ' -f1 | cmp - "$here/final/pins.txt"
    function ladder {
        LADDER_CASES="$1" LADDER_OUT="$run/$2" "$LADDER" --ignored --nocapture --test-threads=1
    }
    ladder "$kite/cases.txt" original
    ladder "$here/revised.txt" revised-ladder
    sed 's/kite 3455 /kite 3464 /' "$here/revised.txt" > "$run/full.txt"
    sed 's/kite 3455 /kite 3466 /' "$here/revised.txt" > "$run/stop.txt"
    ladder "$run/full.txt" full-ladder
    ladder "$run/stop.txt" stop-ladder
    ladder "$here/final/nearby.txt" nearby-ladder
    ladder "$here/final/flare.txt" flare-ladder
    ladder "$here/final/flare3.txt" flare3-ladder
    "$OBSERVER" "$run/measured" > "$run/measured.log"
    "$OBSERVER" "$run/revised" "$here/revised.txt" > "$run/revised.log"
    "$OBSERVER" "$run/flare" "$here/final/flare.txt" > "$run/flare.log"
    "$OBSERVER" "$run/flare3" "$here/final/flare3.txt" > "$run/flare3.log"

    for t in 1200 1502 1750 2360 2460 2461 3464; do
        tape="$OLD/revised/revised.kmr"
        if [[ "$t" = 1502 ]]; then tape="$OLD/measured/gentle.kmr"; fi
        for side in historical cross; do
            app="$PREVIOUS_APP"
            if [[ "$side" = cross ]]; then app="$FINAL_APP"; fi
            dest="$run/$side/at-$t"
            "$app" --capture "$dest.png" recording "$tape" --tick "$t" --save-flight "$dest"
        done
        PYTHONPATH="$here/final" python3 -B - "$run" "$t" <<'PY'
import sys
from pathlib import Path
from verify import checkpoint
root, t = Path(sys.argv[1]), sys.argv[2]
(root / f"old-{t}.kss").write_bytes(checkpoint(root / "historical" / f"at-{t}" / "1.kms"))
PY
    done
    "$OBSERVER" --compare "$run/measured/gentle.kmr" "$run/crash" 1502 > "$run/crash.log"
    "$OBSERVER" --compare "$run/revised/revised.kmr" "$run/landing" 1200 1750 2360 2460 2461 3464 3466 > "$run/landing.log"
)
python3 -B "$here/final/verify.py" "$OLD" "$run" "$run/tables"
for file in "$run/tables/"*.csv; do cmp "$file" "$here/final/${file##*/}"; done
(cd "$run" && shasum -a 256 -c "$here/final/traces.txt")

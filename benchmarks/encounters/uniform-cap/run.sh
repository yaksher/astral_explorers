#!/bin/bash
set -euo pipefail
d="$PWD/dist/20-uniform-cap"
(cd "$d" && shasum -a 256 -c pin.sha256)
export ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
unset ASTRAL_KSP_PARTS ASTRAL_EXPLORERS_PROFILE FAST_TIME
export HOME="$d/private/home" TMPDIR="$d/private/tmp" XDG_DATA_HOME="$d/private/data" XDG_CONFIG_HOME="$d/private/config" XDG_CACHE_HOME="$d/private/cache"
mkdir -p "$HOME" "$TMPDIR" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME"
for n in 1 4; do
    export CAP_OUT="$d/workers-$n" ASTRAL_PHYSICS_THREADS="$n"
    mkdir "$CAP_OUT"
    "$d/observer" --test-threads=1 t05_turning_caps_only_clear t05_only_a_loaded_slider \
        rotating_rim_witness_on_a_flat_cap t04_tilted_cap_planes_agree \
        t04_sliding_cap_transfers_spin t04_sliding_cap_releases_a_tilted_rim > "$d/tests-$n.log"
    grep -q 'test result: ok. 6 passed;' "$d/tests-$n.log"
    "$d/observer" --ignored --test-threads=1 flight::intercraft::rim_probe:: > "$d/export-$n.log"
    grep -q 'test result: ok. 1 passed;' "$d/export-$n.log"
done
diff -qr "$d/workers-1" "$d/workers-4"

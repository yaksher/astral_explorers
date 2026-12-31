#!/bin/bash
# Run the pinned test harness on fresh, private scenarios. No wall-clock measurements.
set -euo pipefail
d="$PWD/dist/20-support-span"
(cd "$d" && shasum -a 256 -c pin.sha256)
export ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
unset ASTRAL_KSP_PARTS ASTRAL_EXPLORERS_PROFILE FAST_TIME
export HOME="$d/private/home" TMPDIR="$d/private/tmp" XDG_DATA_HOME="$d/private/data" XDG_CONFIG_HOME="$d/private/config" XDG_CACHE_HOME="$d/private/cache"
mkdir -p "$HOME" "$TMPDIR" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME"
for n in 1 4; do
    export SPAN_OUT="$d/workers-$n" ASTRAL_PHYSICS_THREADS="$n"
    mkdir "$SPAN_OUT"
    "$d/observer" --test-threads=1 t05_turning_caps_only_clear t05_only_a_loaded_slider \
        t05_new_contact_on_the_same_assembly t02_reversal_with_linearly_increasing \
        t02_cubic_sweep_with_reversing t02_thrust_reverses_a_rocket > "$d/tests-$n.log"
    grep -q 'test result: ok. 6 passed;' "$d/tests-$n.log"
    "$d/observer" --ignored --test-threads=1 flight::intercraft::span:: > "$d/export-$n.log"
    grep -q 'test result: ok. 2 passed;' "$d/export-$n.log"
done
diff -qr "$d/workers-1" "$d/workers-4"

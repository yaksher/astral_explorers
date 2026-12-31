#!/bin/sh
# From the matching checkout root. The three sibling evidence directories are read-only.
set -eu
: "${AIR:?path to dist/23-air-check}" "${GEAR:?path to dist/23-gear-check}" "${SPEAR:?path to dist/31-spear-rotation}"
out=${1:?fresh output directory}
here=benchmarks/spaceplane/load-ladder/spool
verify_pin() {
    got=$(shasum -a 256 "$1")
    test "${got%% *}" = "$2" || { echo "Unexpected input $1" >&2; exit 1; }
}
pin="$AIR/pin/full-load_ladder-test"
old="$GEAR/pin/full-load_ladder-test"
reader="$SPEAR/pin/reader"
verify_pin "$pin" 07544b15d2b743a495d8238a0e4123189d7dc9dd931a275542d221bd3c50ade2
verify_pin "$old" ac1bd04af9ae028254e7a36e93d2b9e330099288a1658d6ceef86206c054aed2
verify_pin "$reader" ad5c48256b426efacb1012d25d09651335d6cf1c2b4e454b26ef63342cf9c094
verify_pin tests/load_ladder.rs 8afcd375753b2ef44c0295f42e3ec8185916e5e23b9303176ec7a39c7777818e
verify_pin content/parts.toml e6f16280ffd143a72a45e9aafc369beb53d8c952c7f17da04083b1a37786d7fc
git diff --exit-code 281eab45 -- examples/wren-trainer.craft examples/aileron-jet.craft examples/sonic-jet.craft
mkdir "$out"
git show c2b07ca5:content/parts.toml > "$out/gear.toml"
verify_pin "$out/gear.toml" 165d6d688fb002314dfc89d7a9fe12de88d2ed3d7dc74dd5af1f6d6520232cbc
out=$(cd "$out" && pwd)
export RUST_MIN_STACK=16777216 ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
export HOME="$out/home" TMPDIR="$out/tmp" XDG_DATA_HOME="$out/data" XDG_CONFIG_HOME="$out/config"
export XDG_CACHE_HOME="$out/cache" XDG_STATE_HOME="$out/state"
mkdir "$HOME" "$TMPDIR" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$XDG_STATE_HOME"
unset ASTRAL_KSP_PARTS ASTRAL_EXPLORERS_PROFILE ASTRAL_EXPLORERS_RECORD_FRAME ASTRAL_PHYSICS_THREADS
fly_ladder() {
    LADDER_CASES="$here/$1.txt" LADDER_OUT="$out/$2" "$3" --ignored --nocapture --test-threads=1 > "$out/$2.log" 2>&1
}
(export ASTRAL_STOCK_PARTS="$out/gear.toml"; fly_ladder prefixes gear "$old")
fly_ladder prefixes cold "$pin"
fly_ladder slopes slopes "$pin"
for arm in revised clearance; do
    fly_ladder "$arm" "$arm" "$pin"
    fly_ladder "$arm" "repeat-$arm" "$pin"
    diff -qr "$out/$arm" "$out/repeat-$arm"
done
if fly_ladder neighbors neighbors "$pin"; then
    echo "Expected two failed neighbor guards" >&2
    exit 1
fi
grep -Fx 'ordinary flight regressions: {"delay63-mild", "delay66-mild"}' "$out/neighbors.log"
python3 -B "$here/check.py" "$AIR/cases" "$out" --reader "$reader"

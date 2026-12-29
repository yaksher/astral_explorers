#!/bin/bash
# From the patched source root. All application outputs stay in a new directory.
set -euo pipefail
root=$PWD
controls=$(cd "$1" && pwd)
out=$2
mkdir "$out"
out=$(cd "$out" && pwd)
bin=$root/target/play/astral-explorers
shasum -a 256 "$bin" "$root/content/parts.toml" > "$out/identity.txt"
for speed in 500 250; do
    tape=$controls/strike-$speed.kmr
    case $speed in
        500) expected=9ade8733c2856fb20256e24e8d673aa9a7ad80748b08ec08927b4c524182b9bc ;;
        250) expected=df64b746f9b2d7b42666b94056b20d98dc6604afb36b7ee13d915ae81df4b3e4 ;;
    esac
    echo "$expected  $tape" | shasum -a 256 -c -
    for arm in stock trial; do
        dest=$out/$speed-$arm
        mkdir -p "$dest/home" "$dest/tmp"
        cd "$dest"
        env -i HOME="$dest/home" CFFIXED_USER_HOME="$dest/home" TMPDIR="$dest/tmp/" \
            ASTRAL_PHYSICS_THREADS=4 ASTRAL_STOCK_PARTS="$root/content/parts.toml" \
            ASTRAL_KSP_PARTS='' ASTRAL_EXPLORERS_PANEL=1 ASTRAL_EXPLORERS_PROFILE=181 \
            ASTRAL_EXPLORERS_PROFILE_CPU=1 SHORE_ARM="$arm" \
            "$bin" --capture unused.png timeline "$tape" 0 steps.csv \
            2>checks.log | gzip -n -1 >events.gz
        cat checks.log
        test "$(wc -l < steps.csv)" -eq 212
        test ! -f unused.png
    done
done

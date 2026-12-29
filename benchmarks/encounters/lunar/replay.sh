#!/bin/bash
# $1 is an absolute app executable, $2 contains the KFR frames, $3 is a fresh output.
set -euo pipefail
exe=$1
src=$2
out=$3
mkdir "$out"
mkdir "$out/home" "$out/tmp"
export HOME="$out/home" TMPDIR="$out/tmp" ASTRAL_KSP_PARTS=
for tag in 1501 1504 1601 1604; do
    cmp "$src/$tag-shown.kfr" "$src/$tag-restored.kfr"
    for mode in shown hidden restored prehidden; do
        "$exe" --replay-frame "$src/$tag-$mode.kfr" "$out/$tag-$mode.png"
    done
    cmp "$out/$tag-shown.png" "$out/$tag-restored.png"
    if cmp -s "$out/$tag-hidden.png" "$out/$tag-shown.png"; then exit 1; fi
    for ext in png kfr; do
        dir=$out
        if [ "$ext" = kfr ]; then dir=$src; fi
        if cmp -s "$dir/$tag-hidden.$ext" "$dir/$tag-prehidden.$ext"; then
            echo "$tag $ext same for hiding before and after impact"
        else
            echo "$tag $ext differs across independent camera histories"
        fi
    done
done
(cd "$out" && shasum -a 256 *.png > images.sha256)

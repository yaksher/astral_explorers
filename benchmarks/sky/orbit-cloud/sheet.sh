#!/bin/sh
# Assemble three sets of orbit-grid captures without rescaling the pixels.
set -eu
if [ "$#" -ne 4 ]; then
    echo "Usage: $0 STOCK CLOUDS COMBINED FILE.png" >&2
    exit 2
fi
for pair in 'free 420x134+16+397' 'orbit 420x240+950+245' 'orbit-panel 420x240+2380+740' 'nadir 420x236+61+237' 'globe 420x269+530+367'; do
    camera=${pair% *}
    crop=${pair#* }
    magick "$1/$camera.png" "$2/$camera.png" "$3/$camera.png" \
        -crop "$crop" +repage -bordercolor '#131921' -border 2 +append miff:-
done | magick miff:- -append -strip "$4"

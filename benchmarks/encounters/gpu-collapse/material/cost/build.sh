#!/bin/sh
set -eu
cd "$(dirname "$0")"
dest=../../../../../target/metal-material-cost
mkdir -p "$dest"
python3 -B cases.py > "$dest/cases.txt"
xcrun clang++ -std=c++17 -O2 -fobjc-arc -Wall -Wextra -Werror -framework Metal -framework Foundation \
    time.mm -o "$dest/time-axial"

#!/bin/sh
set -eu
cd "$(dirname "$0")"
dest=../../../../target/metal-material
mkdir -p "$dest"
xcrun clang++ -std=c++17 -O2 -fobjc-arc -Wall -Wextra -Werror -framework Metal -framework Foundation \
    dispatch.mm -o "$dest/axial"
python3 -B audit.py --cases > "$dest/cases.txt"

#!/bin/sh
set -eu
cd "$(dirname "$0")"
dir=../../../target/gpu-collapse
mkdir -p "$dir"
xcrun clang++ -std=c++17 -O3 -ffp-contract=off -Wall -Wextra -Werror -fobjc-arc \
    -framework Foundation -framework Metal main.mm -o "$dir/solver"
cp advance.h "$dir/advance.h"

#!/bin/sh
# Run from the repository root on the reference Mac. All products stay
# under a new directory so successive trials use distinct image paths.
set -eu
src=benchmarks/restart/thermal
out="${1:?pass a fresh output directory}"
mkdir "$out"
out="$(cd "$out" && pwd -P)"
rustfmt --edition 2024 --config skip_children=true --check "$src"/*.rs
/usr/bin/cc -std=c11 -Wall -Wextra -Werror -O2 -c "$src/mac.c" -o "$out/mac.o"
rustc --edition=2024 --crate-name heat_compare -Dwarnings -Copt-level=1 \
    -Clink-arg="$out/mac.o" "$src/compare.rs" -o "$out/compare"
/usr/bin/codesign --verify "$out/compare"
"$out/compare" --check "$out/rejections"
export ASTRAL_HEAT_EDIT="$out/rejections/module_1_valid.rs"
for file in compare worker; do
    clippy-driver --edition=2024 -Dwarnings -Wclippy::undocumented_unsafe_blocks \
        --emit=metadata "$src/$file.rs" -o "$out/$file.rmeta"
done
clippy-driver --edition=2024 -Dwarnings -Wclippy::undocumented_unsafe_blocks \
    --emit=metadata -Cpanic=abort --crate-type=cdylib "$src/module.rs" -o "$out/module.rmeta"

#!/bin/sh
# Headless build and fixture closure only. No changes to the active checkout.
set -eu
base=281eab455b4d7a83822b51fb85ede5012cae47a7
out="$PWD/dist/22-ramp-hinge"
test ! -e "$out/work"
mkdir -p "$out/work" "$out/home" "$out/xdg" "$out/scratch"
test -f "$out/.gitignore" || printf '*\n' > "$out/.gitignore"
git archive "$base" -- Cargo.toml Cargo.lock build.rs native src examples tests \
    content/parts.toml content/rocks.toml content/suit.toml \
    'content/terrain/*.tile' 'content/terrain/*.dem' 'content/terrain/*.sea' 'content/terrain/*.chroma' \
    'benchmarks/air/*.craft' 'benchmarks/spaceplane/panels/*.craft' \
    'benchmarks/orbit/*.csv' 'benchmarks/mission/*.kmr' benchmarks/mission/support_cpu.rs \
    benchmarks/rover/course23-304.ktr benchmarks/spaceplane/load-ladder/cases.txt \
    | tar -xf - -C "$out/work"
cd "$out/work"
echo 'e6f16280ffd143a72a45e9aafc369beb53d8c952c7f17da04083b1a37786d7fc  content/parts.toml
8afcd375753b2ef44c0295f42e3ec8185916e5e23b9303176ec7a39c7777818e  tests/load_ladder.rs' | shasum -a 256 -c -

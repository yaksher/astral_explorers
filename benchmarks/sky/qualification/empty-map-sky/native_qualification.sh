#!/usr/bin/env bash
# Source-linked diagnostic only. Never changes ordinary build or runtime flags.
set -euo pipefail
if [[ $# != 2 || ( $2 != quality && $2 != timing ) ]]; then
    echo "usage: $0 OUTPUT_DIRECTORY quality|timing" >&2; exit 1
fi
BASE=$(cd "$(dirname "$0")/../../../.." && pwd)
SRC="$BASE/benchmarks/sky/qualification/empty-map-sky"
mkdir -p "$1"
OUT=$(cd "$1" && pwd)
MODE=$2
: "${ASTRAL_DEPS_ROOT:?native installation include root}"
: "${ASTRAL_DEPS_LIBDIR:?native library directory}"
: "${ASTRAL_EMPTY_SKY_RLIB:?exact baseline-source astral_explorers rlib}"
: "${ASTRAL_EMPTY_SKY_RELEASE_DEPS:?matching Rust dependency directory}"
: "${ASTRAL_EMPTY_SKY_NATIVE_OUT:?matching native build output directory}"
export VK_DRIVER_FILES="$ASTRAL_DEPS_ROOT/share/vulkan/icd.d/lvp_icd.json"
export VK_ICD_FILENAMES="$VK_DRIVER_FILES"
export VK_LAYER_PATH="$ASTRAL_DEPS_ROOT/share/vulkan/explicit_layer.d"
export VK_INSTANCE_LAYERS=VK_LAYER_KHRONOS_validation
export SDL_VIDEODRIVER=offscreen LP_NUM_THREADS=1 ASTRAL_EXPLORERS_VULKAN_DEBUG=1
export XDG_CACHE_HOME="$OUT/cache"
unset SDL_VULKAN_LIBRARY
mkdir -p "$XDG_CACHE_HOME"
vulkaninfo --summary > "$OUT/device.log" 2>&1
python3 - "$OUT/device.log" <<'PY'
import re, pathlib, sys
s=pathlib.Path(sys.argv[1]).read_text()
required=['deviceType         = PHYSICAL_DEVICE_TYPE_CPU','driverID           = DRIVER_ID_MESA_LLVMPIPE',
          'deviceName         = llvmpipe (LLVM 19.1.7, 256 bits)',
          'driverInfo         = Mesa 25.0.7-2+deb13u1 (LLVM 19.1.7)',
          'apiVersion         = 1.4.305','VK_LAYER_KHRONOS_validation Khronos Validation Layer 1.4.309']
if re.findall(r'^GPU\d+:',s,re.M)!=['GPU0:'] or not all(x in s for x in required):
    raise SystemExit('Uncertified or ambiguous backend: diagnostic activation forbidden; ordinary renderer unchanged.')
print('exact sole qualified CPU device and validation layer')
PY
mkdir -p "$OUT/src"
cp "$BASE/src/landscape.rs" "$BASE/src/trees.rs" "$OUT/src/"
cp "$SRC/native_packets.rs" "$OUT/packets.rs"
rustc --edition 2024 --crate-name neutral_sky_packets -Copt-level=3 -Ccodegen-units=1 -Clto=off \
    -L "dependency=$ASTRAL_EMPTY_SKY_RELEASE_DEPS" -L "native=$ASTRAL_EMPTY_SKY_NATIVE_OUT" \
    -L "native=$ASTRAL_DEPS_LIBDIR" --extern "astral_explorers=$ASTRAL_EMPTY_SKY_RLIB" \
    "$OUT/packets.rs" -o "$OUT/packets"
"$OUT/packets" > "$OUT/packets.bin" 2> "$OUT/packets.log"
python3 -B "$BASE/tools/vulkan_shaders.py" "$OUT/spirv" glslangValidator
cc -O3 -std=c11 -I "$OUT/spirv" -I "$ASTRAL_DEPS_ROOT/include" \
    -I "$ASTRAL_DEPS_ROOT/include/freetype2" -I "$ASTRAL_DEPS_ROOT/include/libpng16" \
    "$SRC/native_probe.c" -L "$ASTRAL_DEPS_LIBDIR" -Wl,-rpath,"$ASTRAL_DEPS_LIBDIR" \
    -lSDL3 -lfreetype -lpng16 -lm -o "$OUT/native-probe"
cd "$OUT"
if [[ $MODE == quality ]]; then
    for msaa in 1 4; do
        export ASTRAL_EXPLORERS_VULKAN_MSAA=$msaa
        ./native-probe --sole-qualified-llvmpipe quality > "quality-$msaa.log" 2>&1
        for name in moon saturn-resized; do
            cmp "baseline-$name.png" "candidate-$name.png"
            mv "baseline-$name.png" "baseline-$name-$msaa.png"
            mv "candidate-$name.png" "candidate-$name-$msaa.png"
        done
        cat "quality-$msaa.log"
    done
else
    export ASTRAL_EXPLORERS_VULKAN_MSAA=1
    ./native-probe --sole-qualified-llvmpipe timing > timing.log 2>&1
    cat timing.log
fi

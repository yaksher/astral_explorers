# Exact Vulkan UI glyph atlas preparation and packed bitmap safety

Base `7fc60da58b79fd9738d5936f333e719ac1de7570`. Native FreeType startup font
atlas only. No font metrics/layout or packet ABI change, no other texture,
shader, terrain, control, simulation or geometry change. Metal's native font
path is untouched.

## Correct bitmap coverage and bounded preparation

The old nested glyph loop treated each glyph pixel as one byte and indexed
`bitmap.pitch*y+x`. FreeType's documented `FT_Bitmap` pitch is the signed
step down a row, and legitimate bitmap fonts use packed one-, two- or
four-bit coverage. Those formats can have width greater than absolute
pitch. The old expression could read beyond packed row/storage bounds;
negative pitch also cannot safely use an unsigned pixel-index expression.
A real, original neutral [BDF fixture](../neutral-mono-48.bdf) at the actual
48 px setting opens successfully and produces `FT_PIXEL_MODE_MONO`, width
13, rows 8, pitch 2. The old one-byte-per-pixel premise is therefore false
on an actual supported FreeType path, not merely a theoretical malformed
font. The old unsafe loop was not run on this packed font.

The [bitmap helper](../../../../native/vulkan/font_bitmap.h) clips each
bitmap once to its existing 64×72 cell. Ordinary eight-bit grayscale
uses exact row copies (including padding and signed pitch), while MONO,
GRAY2 and GRAY4 expand MSB-first coverage into 0–255 bytes. Check the
required row length, pitch and offset arithmetic before reading. Empty
bitmap cells remain empty. Unsupported bitmap modes or invalid row
layouts keep the glyph's existing advance and blank coverage, with one
warning per affected font; no color/LCD font-specific appearance is
claimed. The 1024×1728 R8 atlas, 285 attempted characters, FreeType's
48 px rasterization, offsets, all glyph advances and sampler are unchanged.

The normal startup path then creates one fresh 1,769,472-byte upload
transfer buffer, maps it, clears it, and writes the atlas directly into
that mapped memory. It unmaps and issues the same complete R8 upload and
releases the transfer under the existing SDL lifetime contract. This
removes the extra full-size CPU atlas allocation and full-atlas CPU gather
copy, not the GPU upload itself. If the initial transfer creation or map
fails, retry the original heap-atlas/full-upload mechanism with the safe
bitmap raster. Font load failure unmaps/releases the staging resource and
returns failure (as previously). No retained atlas cache, texture cycling
or assumed prior GPU completion.

## Exact validation and actual inputs

The [pure bitmap fixture](../font_bitmap_test.c) checks clipped grayscale,
negative-pitch logical row order, clipped monochrome across bytes,
GRAY2/GRAY4 expansion, neighbor-cell isolation, insufficient pitch,
unsupported mode and extreme coordinates. Passed optimized `-O3 -DNDEBUG`
and AddressSanitizer/UndefinedBehaviorSanitizer (`detect_leaks=0` because
LeakSanitizer cannot operate under this container's ptrace environment;
no leak-sanitizer claim). The real BDF fixture above also renders through
actual FreeType and the actual native atlas: all 104 authored `A` bits
match their full-alpha/zero coverage in the GPU readback, with exact heap
and direct output/advances. No legacy out-of-bounds code is exercised on
that fixture.

The [native driver](../font_atlas_driver.c) includes the production host
and extracts the exact legacy `font()` function from the stated base
using [the build helper](../../../../tools/build_font_atlas_probe.py).
Three arms: 0 unmodified old per-pixel heap atlas; 1 clipped-row/packed-safe
heap atlas; 2 candidate raster directly into fresh upload staging. Every
ordinary-font timing sample compares all 1,769,472 actual GPU atlas bytes
and all 384 advance float words against arm 0. Also inject first transfer
allocation failure and first transfer map failure, verify the exact heap
fallback bytes/advances and release counts, and verify the missing-font
error leaves no texture and releases the mapped stage. [Clean native
validation log](validation.log).

Use the default Linux DejaVu Sans / Sans Bold / Sans Mono and a second
actual alternate grayscale set (DejaVu Serif / Serif Bold / Sans Mono
Oblique), using `ASTRAL_FONT_*` exactly as the desktop host does. [Font,
shader/SDL and fixture SHA-256 provenance](input-hashes.txt). The generated
shader header was produced on exact current main plus independent
Rust editor-only changes; no native shader modifications between it and
this font candidate. The actual neutral editor KFR9 input originates from
the previously verified single decorative-column seam capture (CLI commit
`71151d2d4a00d85b25f01e26687ed56c89b3827f`, SHA-256
`9e9f87f6673e4d631a3178a00b68d4f7e77b3a5f005b34acd66198f5ae24249a`).
It is fixture provenance, not an exact-base/candidate standalone CLI.

The native full `render()` UI-only control constructs the current
renderer, renders the actual neutral indoor shapes/glyphs, then replaces
its direct atlas with the exact previous font function and renders the
same bytes. All other records (model, scenery, thumbnails, effects, etc.)
are excluded from this neutral fixture. Complete BGRA image bytes and
advance words match at requested [1×](ui-1x.log) and [4×](ui-4x.log) MSAA,
actual counts confirmed. Linux SDL 3.4.22 software Vulkan validation clean.
No candidate Cargo CLI/replay build, native Windows/macOS, physical GPU
or non-grayscale custom font appearance qualification beyond the measured
packed fixture.

## Local startup cost

Linux x86-64 cloud VM, SDL 3.4.22 Vulkan llvmpipe/Mesa 25.0.7, LLVM 19.1.7,
one software worker, CPU 6 affinity, direct C `-O3`. Five AB/C order-rotated
blocks, 3 excluded warmups and 48 retained samples/block/arm, 240 retained
samples per arm per process. Two independent default-font runs and one
alternate-font run; **2,160 retained samples**, plus 135 warmups, all exact
atlas and advance readbacks. Thread CPU and monotonic wall timing covers
only the actual `font()` startup encoding, including FreeType raster,
application allocation/map, copy and upload preparation; excludes GPU
readback, fence wait, full renderer startup and display. OS file cache is
warm. GNU link wrappers count actual application host `malloc/calloc`
requests and SDL texture/transfer/upload calls, not allocations internal
to FreeType, SDL, or driver RSS.

| Input | Arm | CPU p50 / p95 µs | Wall p50 / p95 µs |
|---|---|---:|---:|
| [Default 1](default-1.csv) | Original | 2635.9 / 3652.0 | 2664.9 / 3700.0 |
| | Safe heap | 2388.7 / 3447.4 | 2418.3 / 3490.3 |
| | Direct | 2367.0 / 3211.0 | 2392.5 / 3294.5 |
| [Default 2](default-2.csv) | Original | 2570.8 / 3962.6 | 2602.1 / 3995.4 |
| | Safe heap | 2319.5 / 3019.4 | 2343.4 / 3047.2 |
| | Direct | 2269.3 / 2943.7 | 2293.9 / 2971.2 |
| [Alternate](alternate.csv) | Original | 2818.2 / 4689.2 | 2855.9 / 4717.5 |
| | Safe heap | 2545.8 / 4331.5 | 2575.4 / 4367.6 |
| | Direct | 2533.7 / 4454.6 | 2558.8 / 4583.4 |

Combined local startup CPU median improves 10–12%, every one of 15 block
medians improves over the original, and all three pooled CPU/wall p95s
improve. Row clipping accounts for most of the time improvement. Direct
staging adds a small/mixed incremental timing gain vs safe heap, but
eliminates one separate application allocation/copy of exactly 1,769,472
bytes each call (one host atlas allocation→zero; every arm still creates
one SDL upload transfer, one texture and one complete 1,769,472-byte
upload). No end-to-end startup, FPS, interactive rendering or physical
GPU speedup claimed. The resource and bitmap robustness gains are local.

## Reproduce

Generate the exact-base legacy function into an include directory and use
current matching generated Vulkan shader bytes, with the verified SDL3,
FreeType/libpng/zlib dependencies:

```sh
python3 tools/build_font_atlas_probe.py target/font-probe/old_font.inc
cc -std=c11 -O3 -DNDEBUG -I"$DEPS/include/freetype2" \
  benchmarks/spaceplane/hotpaths/font_bitmap_test.c -o target/font-bitmap-test
./target/font-bitmap-test
cc -std=gnu11 -O3 -ffunction-sections -fdata-sections \
  -Wl,--gc-sections -Wl,--wrap=malloc -Wl,--wrap=calloc \
  -Wl,--wrap=SDL_CreateGPUTransferBuffer -Wl,--wrap=SDL_MapGPUTransferBuffer \
  -Wl,--wrap=SDL_ReleaseGPUTransferBuffer -Wl,--wrap=SDL_CreateGPUTexture \
  -Wl,--wrap=SDL_UploadToGPUTexture \
  -Itarget/font-probe -I"$SHADER_DIR" -I"$DEPS/include" \
  -I"$DEPS/include/freetype2" -I"$DEPS/include/libpng16" \
  benchmarks/spaceplane/hotpaths/font_atlas_driver.c \
  -L"$DEPS_LIB" -lSDL3 -lfreetype -lpng16 -lz -lm \
  -o target/font-atlas-driver
export SDL_VIDEODRIVER=offscreen SDL_AUDIODRIVER=dummy LP_NUM_THREADS=1
unset ASTRAL_FONT_REGULAR ASTRAL_FONT_BOLD ASTRAL_FONT_MONO
ASTRAL_EXPLORERS_VULKAN_DEBUG=1 taskset -c 6 target/font-atlas-driver 1 \
  benchmarks/spaceplane/hotpaths/neutral-mono-48.bdf
for run in default-1 default-2; do
  taskset -c 6 target/font-atlas-driver 48 - > "$run.csv"
done
ASTRAL_FONT_REGULAR=/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf \
ASTRAL_FONT_BOLD=/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf \
ASTRAL_FONT_MONO=/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Oblique.ttf \
  taskset -c 6 target/font-atlas-driver 48 - > alternate.csv
for msaa in 1 4; do
  ASTRAL_EXPLORERS_VULKAN_DEBUG=1 ASTRAL_EXPLORERS_VULKAN_MSAA=$msaa \
    taskset -c 6 target/font-atlas-driver ui target/art-seam/native/single-off.kfr
done
```

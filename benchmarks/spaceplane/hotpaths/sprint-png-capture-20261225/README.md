# Eliminate duplicate lossless native PNG compression

Exact incremental base `b139c24a8ff8466c0c0bfdafe3de5df0cecb1cf5`
(previous bounded changing-scenery native upload arena).
This is a **capture/replay-output latency** improvement, not an
interactive FPS, terrain, physics or GPU-execution improvement.

## Where time remains

The [actual native CLI attribution](../png_capture_profile.py) replays
the exact integrated stock ascent 2s and moving-map yaw 42° KFRs.
Each process verifies six identical 1440×900, 1× raw native frames;
the final PNG matches the previous exact capture. Linux SDL Vulkan,
Mesa 25.0.7 llvmpipe / LLVM 19.1.7, one software worker, CPU6 pinned.
No discrete GPU or native Windows/Metal timing.

The existing `png_save` calls simplified libpng's
`png_image_write_to_memory` twice: once with a null buffer to measure
the compressed size, once to actually write it. The
[intercepted baseline calls](png_encode.csv) expose the first call as
a second full compression rather than cheap length arithmetic:

| Actual replay | PNG bytes | Null-buffer size, CPU ms | Actual encode, CPU ms |
|---|---:|---:|---:|
| Stock ascent 2s | 1,009,044 | 293.67 | 341.87 |
| Map yaw 42° | 761,820 | 159.84 | 175.57 |

The same [actual command-pass diagnostic](render_pass.csv) measures
host-thread command encoding, not raster time or fence waits. After
discarding the first two frames, observed draw-command pass p50/p95
is 52/106 µs in ascent (31 draws) and 29/150 µs in map (five
draws). There are 33 and four byte-identical subsequent uniform pushes
within the same stage/slot and command, covering 3,344 and 1,120 bytes
respectively. These counts alone do not establish a material gain;
no uniform, pipeline, draw order, shader or texture-binding change is
adopted. Copy-pass CPU remains larger in these replay observations.
The draw times and PNG measurements cover different scopes and are
not estimates of physical GPU/frame speed.

## Exact bounded one-encode path

For ordinary native PNG captures, use libpng's documented
`PNG_IMAGE_PNG_SIZE_MAX` compressed-stream bound if it is no larger
than **16 MiB** and the dimensions are within the existing capture
limit. The 1440×900 output needs one 5,922,808-byte allocation
request, versus the original exact compressed-size allocation
of roughly 0.7–1.0 MB in these scenes. This is a temporary **requested
allocation** bound, not a claim about committed pages or RSS.
Only the actual encoded size is written using the same SDL open,
write and close path; no change in format, compression settings,
color conversion, pixel data or PNG chunks.

The original exact-size two-encode path remains for oversized images,
unsupported sizing macro, speculative malloc failure, or the
documented too-small return (with a fresh libpng image context).
An actual encoding error still fails before opening/truncating
the output. The speculative buffer is freed before fallback;
high-resolution outputs are not forced into that allocation.
This leaves the same file/path handling on Linux and Windows.

## Matched writer benchmark

The [native C driver](../png_capture_driver.c) includes the actual
production host writer and the original b139c24 function in one
optimized binary. It decodes the verified stock PNGs as original
BGRA fixture pixels and requires **complete PNG bytes** equal to the
original capture after every A and B write, including all warmups.
GNU linker wrappers count libpng calls. Timing includes the same
SDL file output, excludes fixture decode and comparison. Linux CPU6,
all pairs alternate AB/BA, three blocks, two warmup pairs/block.

The five actual baseline images and source KFRs are from the
[previous integrated capture check](../sprint-moving-arena-20261225/README.md).
Initial six retained pairs/block/scene (90 total) and independent
12 pairs/block for ascent2 and map2 (72 total).
[Raw main](pairs.csv) and [raw confirmation](confirm.csv):
**162 retained A/B pairs**, plus 42 warmup pairs, with every byte
matching, A always two encodes / one null query, B exactly one
encode / zero null queries.

Nearest-rank p50/p95 host-thread CPU milliseconds:

| Actual 1440×900 capture | PNG bytes | A | B |
|---|---:|---:|---:|
| Ascent 1s | 928,606 | 510.31/556.46 | 254.17/283.70 |
| Ascent 2s | 1,009,044 | 588.52/650.78 | 287.98/328.69 |
| Ascent 3s | 980,239 | 552.15/630.03 | 275.90/322.79 |
| Map yaw 20° | 707,929 | 314.22/382.49 | 152.54/195.34 |
| Map yaw 42° | 761,820 | 320.77/337.17 | 161.83/185.31 |
| Independent ascent 2s | 1,009,044 | 545.18/588.10 | 279.28/304.76 |
| Independent map yaw 42° | 761,820 | 318.13/371.06 | 160.75/188.45 |

Every block median improved. Confirmation median reductions are
48.8% and 49.5%; confirmation wall p50/p95 ascent
545.48/590.66 → 279.56/329.70 ms; map 319.35/371.12 →
160.92/193.53 ms. No interactive frame latency is inferred.

The [untimed controls](controls.txt) check that speculative allocation
failure and a simulated documented capacity miss fall back to real
libpng compression with byte-identical output, zero-width invalid
images preserve an existing output, `/dev/full` reports failure,
and a synthetic tiled 2048² stock-pixel image exceeds the cap
and uses the original two-pass path with exact output. This last
case is a correctness control, not a representative workload.

## Reproduction

From the repository root with SDL3, libpng, Vulkan and the generated
release shader header available (include/library paths below are
the environment's installed development paths):

```sh
cc -std=gnu11 -O3 -ffunction-sections -fdata-sections \
  -Wl,--gc-sections,--wrap=malloc,--wrap=png_image_write_to_memory \
  -I"$SHADER_DIR" -I"$DEPS/include" -I"$DEPS/include/freetype2" \
  -I"$DEPS/include/libpng16" \
  benchmarks/spaceplane/hotpaths/png_capture_driver.c \
  -L"$DEPS_LIB" -lSDL3 -lfreetype -lpng16 -lz -lm -o target/png-driver
taskset -c 6 target/png-driver 0 target/A.png target/B.png ascent2.png
taskset -c 6 target/png-driver 6 target/A.png target/B.png \
  ascent1.png ascent2.png ascent3.png map1.png map2.png > pairs.csv
taskset -c 6 target/png-driver 12 target/A.png target/B.png \
  map2.png ascent2.png > confirm.csv
```

For actual CLI attribution, separately compile
`png_capture_profile.c` (libpng header) and `render_pass_profile.c`
(SDL3 header) with `cc -std=gnu11 -O2 -shared -fPIC ... -ldl`
as `png_profile.so` and `render_profile.so`. Then run:

```sh
SDL_VIDEODRIVER=offscreen LP_NUM_THREADS=1 taskset -c 6 \
  python3 benchmarks/spaceplane/hotpaths/png_capture_profile.py \
  RELEASE_CLI STOCK_CAPTURE_DIR OUTDIR png_profile.so render_profile.so \
  --case ascent2 --case map2 --frames 6
```

Set the Vulkan ICD/layer environment for the available driver.
Use the same capture resolution, stock records, MSAA and configuration
for all comparisons. The full profile does not time the GPU draw
execution, PNG file write, or physics; the paired writer separately
times encode plus file write.

## Actual release entry point and verification

Both desktop CLIs are ordinary
`cargo build --release --frozen --features civilian-profile --bin astral-explorers`
builds (same release settings, native libpng and SDL), baseline
`b139c24` binary SHA-256
`4121bc17369e3377b96d5cbc35dc942f6d5f05dab7bef0b9855fa6fa50723ee3`,
candidate
`e53c628196e6f67af68c97c351d1c2668c24e34d58a2eee81d3eabc0872fbba4`.
The candidate [release build](build.txt) completed in 1m54s.

The actual `--capture` entry point at requested 1× produced identical
[full KFR and PNG pairs](exact-captures.csv) for each of the five
stock scenes, plus an independent 4× ascent 2s pair. Set
`ASTRAL_EXPLORERS_RECORD_FRAME` and use the
[stock capture runner](../scenery_stage_native_pairs.py) in both
checkouts. Vulkan validation enabled. The 4× pair used
`--capture OUTPUT.png flight 2` with
`ASTRAL_EXPLORERS_VULKAN_MSAA=4`.

Actual `--replay-frame` entry point repeated six frames per process
for ascent2 and map2, verified every raw frame internally, and
produced the [same PNG bytes](exact-replays.csv).
The [candidate native profiler](candidate-png-encode.csv) observes
one actual libpng encode with no size pass (273.17/157.63 ms CPU);
this small native proxy confirms the eliminated call, not a
separately paired latency statistic. The
[draw-command profile](candidate-render-pass.csv) also retained all
render/copy/compute pass, draw, pipeline and uniform counts in each
corresponding sample. The paired driver above is the stronger
latency evidence.

The independent requested 1×/4× [Vulkan depth/HUD/orientation fixture](fixture.txt)
and [three SDL offscreen window submissions](window.txt) passed,
with no validation/assertion diagnostic. `cargo fmt --check` passed.
No full monolithic unit suite, native Windows/MSVC, Metal or
physical GPU/display qualification is claimed. Only native PNG
output code changes; no simulation, packet layout, capture geometry,
shader or interactive renderer code changed.

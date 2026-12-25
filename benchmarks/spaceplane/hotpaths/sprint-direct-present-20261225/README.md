# Format-matched direct native swapchain target

Exact incremental base `f1849dc5e8dea5c8a9e0ab351a76582b2e60a36e`,
the previous sparse thumbnail texture revision optimization.
Native Vulkan window presentation only: no shader, packet, KFR,
terrain, editor, simulation or control changes.

## The redundant transfer

The Vulkan window previously always rendered into (or at 4×
resolved into) its own BGRA8 UNORM color image and then
nearest-blitted the whole image to the acquired swapchain.
The actual source and destination sizes are the same. At
1440×900, the intermediate color image represents
**5,184,000 bytes** of one-sample texels; the extra full-image
blit reads and writes that logical image. These are logical
image sizes, not a claim about physical GPU-bus traffic or RSS.

An initial actual SDL offscreen Vulkan probe found the
acquired format is the existing color pipeline's
`SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM`. Both actual direct
1× clear/store and direct 4× clear/resolve submissions worked.
See [initial probe](initial-swap-probe.txt) (shader cache was
disabled due to the read-only default cache directory in this
small preflight; not part of measured runs).

## Safe direct path and fallback

After acquiring the window image, query its actual SDL
swapchain format. Only when **exactly BGRA8 UNORM**, use that
image as the single-sample color target or 4× resolve
destination. The same existing graphics pipelines, clear
values, draw order, sample count and depth target apply.
The multisample/depth buffers retain their ordinary cycle
behavior. The acquired swapchain image is write-only, tied to
its acquiring command, never read, sampled, cycled, retained or
released by the application. SDL submits/presents it exactly as
before.

An unequal or unknown format keeps the original intermediate
target and blit, including any conversion. The opt-in
`ASTRAL_EXPLORERS_FORCE_PRESENT_BLIT=1` control also preserves
that path. The intermediate target is allocated only when
needed; a same-size change from direct to fallback allocates
it, and a change back releases it using SDL's normal queued
resource lifetime. A resize still recreates the needed
multisample/depth/optional color targets. Existing null/minimized
acquire, callback failure and submit handling is unchanged.
Capture and replay always use their original readable
offscreen target. No direct swapchain readback is attempted.

## Raw output and pending resource lifetime

The [direct native test driver](../direct_present_driver.c)
uses the real rendering function and trusted actual stock
KFRs with PNG pixels produced by the release CLI
([source digests](source-digests.csv)). The old render-then-blit
and direct-render/resolve variants each write into a **normal
readable BGRA8 UNORM texture** of the actual output dimensions.
Each actual GPU readback must exactly equal the original CLI
PNG-decoded BGRA pixels. The old blit command is submitted
before the direct variant retires the application's old
intermediate color texture, exercising pending-read lifetime.
The test also checks same-size fallback reallocation, resized
direct target allocation and strict format gate (force, RGBA
and sRGB all reject direct).

Five full actual packet pairs matched every raw pixel:
[1× ascent, map, stock bay hover](full-1.txt) and
[4× ascent, stock bay hover](full-4.txt).
Linux SDL Vulkan validation enabled, no error. These normal
textures are an exact-format output surrogate, not a claim
that the actual write-only swapchain was read.

## Isolated actual full-image transfer cost

Using the real SDL Vulkan driver, upload the original
1440×900 stock rendered PNG pixels once to an immutable
BGRA8 image. A records the original same-size nearest blit
and then downloads the destination; B directly downloads
the image which already contains the output. Both use the
same GPU, format, dimensions, readback byte count and fence
protocol. Strictly retire each variant before the next.
The test checks every downloaded byte against the actual
source after every sample and warmup. Timing includes the
command acquire/encode/submit/fence, excludes PNG decode,
initial source upload and post-wait CPU byte comparison.
This isolates the extra full-image transfer, not rendering,
swapchain acquisition, scanout or full FPS.

Linux SDL Vulkan, Mesa 25.0.7 llvmpipe / LLVM 19.1.7,
one software worker pinned to CPU6. Three blocks, six warm
pairs/block, alternating AB/BA. Main 24 retained pairs/block
for three actual images; independent 48 retained pairs/block
for ascent and bay. [Raw main](pairs.csv) and
[raw confirmation](confirm.csv): **504 retained exact A/B
pairs**, 90 warmup pairs. Additional [Vulkan validation
run](validation.txt) also passed.

Nearest-rank p50/p95 host CPU and wall µs:

| Actual source | A encode CPU | B encode CPU | A total wall | B total wall |
|---|---:|---:|---:|---:|
| Ascent 2s | 11.06/22.39 | 7.58/13.68 | 616.12/867.25 | 305.37/387.26 |
| Map yaw 42° | 10.45/18.97 | 6.63/38.44 | 616.13/1373.46 | 316.46/613.78 |
| Bay hover | 10.23/17.00 | 8.18/12.30 | 681.91/794.41 | 312.47/387.03 |
| Independent bay | 10.14/16.84 | 7.70/13.72 | 631.47/765.53 | 298.86/405.20 |
| Independent ascent | 5.90/14.89 | 3.96/8.97 | 461.15/788.39 | 228.47/348.05 |

All block wall medians improve. Independent A actual blit
API host CPU median is 3.37 µs (bay) and 2.12 µs (ascent);
B has no such call. The full isolated fence-completion
path saves ~0.23–0.37 ms local median on this software
driver; CPU encode tails are mixed in the map case.
No physical GPU timing, overall frame/FPS gain or RSS
reduction is asserted.

## Reproduction

Build the driver with the existing native shader header, SDL3,
libpng and Vulkan development dependencies:

```sh
cc -std=gnu11 -O3 -ffunction-sections -fdata-sections \
  -Wl,--gc-sections -Wl,--wrap=malloc \
  -Wl,--wrap=SDL_CreateGPUTexture -Wl,--wrap=SDL_UploadToGPUTexture \
  -Wl,--wrap=SDL_GenerateMipmapsForGPUTexture \
  -I"$SHADER_DIR" -I"$DEPS/include" -I"$DEPS/include/freetype2" \
  -I"$DEPS/include/libpng16" \
  benchmarks/spaceplane/hotpaths/direct_present_driver.c \
  -L"$DEPS_LIB" -lSDL3 -lfreetype -lpng16 -lz -lm \
  -o target/direct-present-driver
```

Use the installed actual Vulkan ICD and appropriate validation
layer, `SDL_VIDEODRIVER=offscreen`, `LP_NUM_THREADS=1`.
Only use the trusted verified captures; the fixture reader is
not a substitute for the production Rust KFR decoder.

```sh
ASTRAL_EXPLORERS_VULKAN_MSAA=1 ASTRAL_EXPLORERS_VULKAN_DEBUG=1 \
  taskset -c 6 target/direct-present-driver full \
  ascent2.kfr ascent2.png map2.kfr map2.png bay-hover.kfr bay-hover.png
ASTRAL_EXPLORERS_VULKAN_MSAA=4 ASTRAL_EXPLORERS_VULKAN_DEBUG=1 \
  taskset -c 6 target/direct-present-driver full \
  ascent4.kfr ascent4.png bay-hover4.kfr bay-hover4.png
taskset -c 6 target/direct-present-driver blit 24 \
  ascent2.png map2.png bay-hover.png > pairs.csv
taskset -c 6 target/direct-present-driver blit 48 \
  bay-hover.png ascent2.png > confirm.csv
```

## Actual game entry point, swapchain and scope

Both ordinary desktop binaries built with
`cargo build --release --frozen --features civilian-profile --bin astral-explorers`.
Exact base binary SHA-256
`9cff95876b78183a7899f81ad9b9f94abf10f60ec880e8f6da0e3669f4fa01d7`;
candidate
`9542d006b6f858a704c6222f5d373feb13fcc3a5cb50bafea3f0a5adb643add3`.
The candidate [release build](build.log) completed in 2m06s.

Actual candidate game window smoke with Vulkan validation,
at both 1× and 4×, three successive acquired images per
variant. The Linux [present-path interposer](../present_path_profile.c)
observed the real acquired target and direct render pass or
resolve, without reading it. [Actual observed counters](actual-present-counts.csv):

| Requested samples | Force old blit (A) | Default compatible direct (B) |
|---|---|---|
| 1× | 1 swap blit/frame; 0 direct stores/resolves | 1 direct store/frame; 0 swap blits |
| 4× | 1 swap blit/frame; 0 direct stores/resolves | 1 direct resolve/frame; 0 swap blits |

All 12 submissions succeeded, with format BGRA8 UNORM and
zero bad swapchain references/cycle flags or Vulkan validation
diagnostics. Raw output logs include the existing host wall
smoke trace at [1× A](window-1-A.log), [1× B](window-1-B.log),
[4× A](window-4-A.log), [4× B](window-4-B.log).
Only three frames per process: broad software window timings
are noisy/mixed and are **not** a paired FPS result.
The separate same-format normal texture tests above establish
exact pixels; the actual swapchain is write-only and not
read back. No physical display output or physical GPU tested.

For the actual smoke, compile the interposer using the SDL
header and `cc -std=gnu11 -O2 -shared -fPIC ... -ldl`.
Set `LD_PRELOAD=PATH/present_profile.so`,
`ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES=3`,
`ASTRAL_EXPLORERS_VULKAN_WINDOW_TIMINGS=1`,
`ASTRAL_EXPLORERS_VULKAN_DEBUG=1` and
`ASTRAL_EXPLORERS_VULKAN_MSAA=1` or 4; set the force-blit
control only in A. The [tiny independent actual swapchain
probe](../swapchain_target_probe.c) also passed acquired
1× clear/store at 320×240 and 4× clear/resolve after
offscreen resize to 640×360 ([log](swap-probe.txt)).
This is offscreen SDL resize coverage, not physical display
resize/focus/minimize qualification.

The real `--capture` entry point produced
[exact full KFR and PNG bytes](actual-captures.csv) for 1×
stock ascent2 and 4× bay hover .15; the real
`--replay-frame` [verified three identical raw frames](replay.log)
and the same ascent PNG. Independent requested 1×/4×
[Vulkan depth/HUD/orientation fixture](fixture.log) and
`cargo fmt --check` passed. No monolithic Rust suite,
native Windows/MSVC, Metal, physical GPU or display
performance qualification claimed.

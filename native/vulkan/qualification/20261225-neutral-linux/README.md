# Neutral Linux Vulkan qualification subset

Exact base `ea7852bbdcdee78aead43853814970c9fd14ae5e`.
No flight, vehicle physics, propulsion, controls or game simulation
tests were run for this subset.

## Available platform

- Linux x86-64, kernel 6.18.64; Rust/Cargo 1.95.0.
- SDL3 headers: 3.2.10.
- Vulkan loader instance version 1.4.309; selected physical device
  Vulkan API 1.4.305, type **CPU**, llvmpipe (LLVM 19.1.7, 256-bit),
  Mesa 25.0.7-2+deb13u1. [Vulkan device/layer summary](vulkaninfo.txt).
- Khronos validation layer 1.4.309 available and enabled for tests.
- SDL offscreen backend. No `DISPLAY`/`WAYLAND_DISPLAY`, no
  `/dev/dri` or `/sys/class/drm`. No physical display or discrete
  GPU accessible, no native Windows OS/MSVC. No physical focus,
  minimize/restore or input qualification. Metal not available.

Ordinary release
`cargo build --release --frozen --bin astral-explorers`
[passed](build.log) in 2m12s. Binary SHA-256
`6536ef22da06c77d6f9ecbb8af8275aebf74d8740402fba4bc39974751503ec1`.
The independent neutral C host driver was compiled against the
same build's generated `out/vulkan/shader_bytes.h`, SDL3, libpng
and FreeType. Driver SHA-256
`3726f9e1c4bcf0e8e097d302d9d971892005ef0dec8ef56a8b32169b82d5440e`.

## Results

| Neutral graphics check | Requested 1× | Requested 4× |
|---|---|---|
| Production CLI independent 64×64 synthetic depth/HUD/orientation KFR replay, two byte-identical raw repeats | Pass | Pass |
| Native neutral HUD capture, three byte-identical raw repeats and asymmetric pixel/mirror oracle | Pass | Pass |
| Actual SDL offscreen window resize after submissions, four acquired/submitted frames; synthetic focus callback | Pass, no validation errors | **Fails Vulkan validation**, despite four correct lifecycle counters |
| Actual physical display, real WM focus/minimize/restore | Not available | Not available |
| Discrete physical GPU, Windows/MSVC | Not available | Not available |

[CLI fixture log](replay.log), [neutral capture 1×](capture-1.log),
[neutral capture 4×](capture-4.log).
Neutral KFR same-file/hardlink and truncated-record controls
[reject safely](guard-same-file.log) [without creating the invalid
output](guard-truncated.log) or changing the original input.

Fixture SHA-256 `ffbf399a4b63cdf7b8f69fe4a2f15cc45cb087a538f8bd30a8aebeab1cfed06f`.
Replay PNG hashes (not expected to match between different sample counts):
1× `5be3405d70b1bed8a779fa30a748ec9578acf59267ff172de55e0224d5e44730`,
4× `4506f6af1fb13747f787b025480aa697d226a086b5f252dbfdb4022cd80549b3`.
Native neutral capture PNG hashes:
1× `1ab4763ba6ad87f04c4165bcfb304979d2d91197ff8c53494dc0e560a7a85118`,
4× `ea70445eb699e8a28d4d00ffc4244300709a7c1628a03baa76c1525574a3b506`.

## Reproduced validation blocker

[1× lifecycle log](window-1.log) has zero validation errors. The
actual SDL window acquired and submitted sizes 1080×720,
1280×800, 1080×720, 1080×720; the neutral callback received
one *injected* focus-loss event. The 4× run
[original](window-4.log) and [independent repeat](window-4-repeat.log)
both submit all four images and see the expected dimensions and
synthetic callback, but each logs **20 Vulkan validation errors**:
10 `VUID-vkCmdCopyImage-srcOffset-00147` and 10
`VUID-vkCmdCopyImage-dstOffset-00153`. Copies report depth extent
96 at 3D mip levels whose depths are 48, 24, 12, 6, 3 or 1.
Errors appear in the 4× resize lifecycle run after the second
resize. The driver process' callback status is successful but
the validation criterion is failed; no full qualification.

The application-side explicit `bake_volume` copy loop passes
the per-level `side` as the 3D copy depth. These logs alone do
not identify the failing internal copy caller; a separate
generic graphics-only reproducer should isolate a mipmapped
3D texture and repeated resized color/depth/MSAA allocations,
then determine whether a backend copy/relocation path is
responsible before changing production rendering. No fix or
shader change is made in this qualification patch.

## Reproduce only the neutral subset

Follow the [neutral graphics-only procedure](../../README.md#neutral-graphics-only-qualification-subset)
using the exact release generated shader header and installed
library paths. Run only `--fixture-only` in the production CLI,
not the stock gameplay test list. Compile
`tools/vulkan_neutral_window.c` with the three GNU linker
wrappers described there, enable Vulkan validation and capture
each run's stdout and stderr. Set the SDL offscreen backend,
the available Vulkan ICD/layer paths, and run both requested
sample counts:

```sh
for msaa in 1 4; do
  ASTRAL_EXPLORERS_VULKAN_MSAA="$msaa" ASTRAL_EXPLORERS_VULKAN_DEBUG=1 \
    ASTRAL_EXPLORERS_VERIFY_CAPTURE=3 \
    target/vulkan-neutral-window "neutral-$msaa.png" >"capture-$msaa.log" 2>&1
  ASTRAL_EXPLORERS_VULKAN_MSAA="$msaa" ASTRAL_EXPLORERS_VULKAN_DEBUG=1 \
    ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES=4 \
    timeout 60 target/vulkan-neutral-window >"window-$msaa.log" 2>&1
done
# Validation output can report an error even when the child exits 0.
if grep -E 'Validation Error|Assertion failure' capture-*.log window-*.log; then
  exit 1
fi
```

The 4× window run is currently expected to fail the log check
on this exact SDL/software Vulkan configuration. This is not a
waiver of that validation requirement.

**Tracker 04 remains partial.** Real Windows/MSVC execution,
discrete GPU, physical display and real focus/minimize/restore
are still outstanding, along with the reproduced 4× validation
blocker.

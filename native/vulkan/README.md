# Vulkan desktop adapter

The Rust presenter and KFR v25 contract are shared with Metal. The C adapter
uses SDL3's GPU API with the driver name `vulkan` and SPIR-V as the only
accepted shader format. It does not create or modify simulation state.

## Rendering

`tools/vulkan_shaders.py` translates the existing Metal shader algorithms
into HLSL and invokes glslang at build time. The executable embeds each
compute, vertex and fragment entry point plus the volume mipmap shader.
The default Mac build uses the original Metal sources. Both that build
and the headless build work without Vulkan libraries or shader tools.

The translator is a deliberately narrow source transformation for the
repository's current shader language subset, not a general MSL compiler.
It handles the stage resource annotations, packed packet reads, aggregate
returns, matrix orientation, sampling and storage writes. SDL_GPU reserves
sets 0/1 for vertex resources/uniforms and 2/3 for fragment resources/uniforms;
compute uses sets 0/1/2 for sampled inputs, storage outputs and uniforms.
The stage descriptors are declared by `host.c`. ByteAddressBuffers preserve
the Rust vertex and pose strides without requiring scalar block layout.
The generator writes reviewable HLSL and SPIR-V in Cargo's OUT_DIR.

The Vulkan host retains mesh/index and texture-page revisions, copies Rust
packet slices before returning from each draw, and lets SDL retire cycled
resources after their last GPU use. Both hosts first project nearby sunlit
craft into a single-sample RG16Float shadow map with MAX blending. The
[shadow check](../../tools/test_craft_shadows.py) exercises the same frame
on either backend. The main pass draws terrain and trees, reverse-depth
sky, craft and subdraws, effects, navball,
interleaved thumbnail/HUD shapes and glyphs. A window with an acquired
BGRA8 UNORM swapchain renders or resolves directly into it. Other formats
retain the same offscreen nearest blit; capture/replay retain their
readable offscreen target. Set `ASTRAL_EXPLORERS_FORCE_PRESENT_BLIT=1`
for the original window presentation path. The sky is generated at a
reduced resolution and cached against the same scene words as Metal; replay
forces fresh sky computation. Startup computes atmospheric/ground/cloud/
tree/weather fields. SDL 3.2's 3D mip builder is avoided with separate
one-level compute outputs and explicit depth-correct volume copies; 2D
and cube mipmaps use SDL's builder. The host computes the entire volume
mip chain before it copies any level into the sampled texture.

The [terrain color maps](../../content/terrain/reflectance.md) arrive with
spherical mip levels. The host uploads those levels directly and binds the
selected globe at fragment sampler 6 with horizontal wrap and vertical clamp.
The 1 × 1 fallback selects the procedural palette.
[SDL 3.4's Vulkan backend](https://github.com/libsdl-org/SDL/blob/release-3.4.x/src/gpu/vulkan/SDL_gpu_vulkan.c)
requests 2D views for 3D images while disabling that feature on portability
devices. On macOS, each Z slice occupies a layer of a 2D array instead.
[The volume sampler](volume.hlsl)
interpolates across slices at each level, then blends the two levels.
Linux and Windows retain native 3D textures.

The 96³ ground field has two independent noise channels. On startup
[SDL checks RG8 support](https://wiki.libsdl.org/SDL3/SDL_GPUTextureSupportsFormat)
for the target texture type with both sampling and compute writes.
The [portable fallback](https://wiki.libsdl.org/SDL3/SDL_GPUTextureFormat)
is RGBA8. The bake, seven intermediate mip images and final sampled texture
all use the selected format. Set `ASTRAL_EXPLORERS_VULKAN_REPORT=1` to see it.
The [shader builder](../../tools/vulkan_shaders.py) specializes the single
storage image of each ground kernel for both UNORM formats. Its checks
prevent a generator change from silently binding a mismatched storage view.
The [Khronos SPIR-V header](https://github.com/KhronosGroup/SPIRV-Headers/blob/main/include/spirv/unified1/spirv.hpp)
defines the image formats and the extended storage format capability.

MSAA is 4x if the selected adapter supports both color and depth formats,
otherwise 1x. SDL 3.2 does not expose Metal's alpha-to-coverage/alpha-to-one
combination, so billboard edges use alpha blending in both modes. Other startup
fields use RGBA32 float storage for portable Vulkan image binding. Metal uses
narrower types. Font rasterization uses FreeType and platform fonts rather
than CoreText. These differences mean cross-backend PNGs are not expected
to be bit-identical. A KFR includes glyph UVs but not the producing atlas;
compare identical font configurations for reliable image comparison.

Known gaps: Windows executable cross-build is not Windows runtime
qualification; actual hardware presentation, resizing/focus/minimization,
audio devices, LAN between different systems and performance budgets
need native-host checks. Vulkan live shader reload and the existing Metal
frame profiler are not implemented. SDL's 3.2 shader generator and RGB
format choices have not been benchmarked against the original Metal
resource sizes. MSVC build instructions are supplied but cross-checked
only with Windows GNU so far.

## SDL version and dependency selection

**Recommended qualification version: SDL 3.4.22.** The existing adapter
can build with older SDL3 releases; no new version gate or automatic
dependency download is imposed. SDL 3.2.10 reproduced a Vulkan 4×
offscreen resize validation failure when the allocator relocates
mipmapped 3D textures. The incorrect copy depth also exists in the
upstream 3.2.30 and 3.4.20 source; it is corrected in 3.4.22.
See the [neutral defect isolation](qualification/volume-copy-isolation-prepared/README.md)
and [3.4.22 confirmation](qualification/sdl3422-neutral-linux/README.md):
all eight standalone modes and four native resize checks passed on
Linux llvmpipe, with exact mip words, capture PNGs and neutral replays.
Older packages remain a build compatibility option, not a qualified
4× lifecycle fallback. Keep the existing explicit depth-correct
mipmap builder and macOS array-volume path.

There is no SDL dependency in Cargo.lock: Cargo locks Rust crates, not
the native SDK. `build.rs` uses pkg-config on Linux/macOS unless
`ASTRAL_DEPS_ROOT` is set; custom SDKs and Windows use that SDK and
`ASTRAL_DEPS_LIBDIR` (defaults to its `lib` directory). The current
build does not lock a package-manager registry or installed native
library. For a reproducible isolated POSIX SDK, obtain the official
[3.4.22 release source](https://github.com/libsdl-org/SDL/releases/tag/release-3.4.22),
verify its digest before unpacking, and use CMake with the intended
platform video/audio dependencies installed. Example for Linux,
from the directory containing the release archive:

```sh
printf '%s  %s\n' \
  60311d7eb782ba4db8dcf29c01c25e04071973a464a31dd96016dcdbe3ec9427 \
  SDL3-3.4.22.tar.gz | sha256sum -c -
tar -xzf SDL3-3.4.22.tar.gz
prefix="$PWD/sdl-3.4.22-prefix"
cmake -S SDL3-3.4.22 -B sdl-build -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_INSTALL_PREFIX="$prefix" -DCMAKE_INSTALL_LIBDIR=lib \
  -DSDL_SHARED=ON -DSDL_STATIC=OFF -DSDL_TEST_LIBRARY=OFF -DSDL_TESTS=OFF \
  -DSDL_EXAMPLES=OFF -DSDL_VULKAN=ON
cmake --build sdl-build --parallel
cmake --install sdl-build
export PKG_CONFIG_PATH="$prefix/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
export LD_LIBRARY_PATH="$prefix/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
pkg-config --modversion sdl3  # expect 3.4.22
```

From the game checkout, unset `ASTRAL_DEPS_ROOT` and
`ASTRAL_DEPS_LIBDIR` for this pkg-config route; rebuild in a fresh
Cargo target directory and inspect `ldd` on the executable to ensure
that the runtime has not selected the system SDL. Run the neutral
qualification checks below with the same library path. The isolated
offscreen build actually tested used the more restrictive flags and
verification procedure in the [confirmation report](qualification/sdl3422-neutral-linux/README.md);
the full desktop CMake build above needs platform-specific dependencies.

- **macOS:** the default Metal executable does not use SDL. The optional
  Vulkan build uses SDL via pkg-config; verify the Homebrew version or
  use a verified 3.4.22 SDK, checking `otool -L` and the loaded library.
  The tracker records SDL 3.4.22 with MoltenVK on M3 Max.
- **Windows/MSVC:** classic vcpkg is not a lock. The official
  [registry commit `b16320d6606c9262dfa04b051be7fa16ebefd4ec`](https://github.com/microsoft/vcpkg/commit/b16320d6606c9262dfa04b051be7fa16ebefd4ec)
  has a [baseline of SDL 3.4.22#0](https://github.com/microsoft/vcpkg/blob/b16320d6606c9262dfa04b051be7fa16ebefd4ec/versions/baseline.json).
  Use that exact registry checkout in a separate SDK and explicitly
  choose `sdl3[vulkan]:x64-windows`; its
  [port recipe](https://github.com/microsoft/vcpkg/blob/b16320d6606c9262dfa04b051be7fa16ebefd4ec/ports/sdl3/portfile.cmake)
  maps the optional Vulkan feature to SDL's build flag, so plain
  `sdl3:x64-windows` is insufficient at that pin. Retain FreeType
  and libpng from the same triplet, record `git rev-parse HEAD`
  and `vcpkg list`, then use the README's SDK and PATH settings.
  A future manifest can use this builtin-baseline, the Vulkan
  feature, and an explicit SDL 3.4.22 override; it still needs
  actual Windows build/run verification. The registry metadata
  was checked but packages were not built here. Alternatively use
  the matching official VC development archive with FreeType/libpng
  in one dependency prefix and corresponding runtime DLLs.
- **Windows GNU:** use the same release via the matching MinGW SDK, not
  the MSVC import library. The [release metadata](https://api.github.com/repos/libsdl-org/SDL/releases/tags/release-3.4.22)
  provides the asset SHA-256 values below (release metadata only; Windows archives not downloaded
  or run here). Keep headers, import libraries and loaded DLLs matched.

| Official 3.4.22 asset | SHA-256 |
|---|---|
| Source tar.gz | `60311d7eb782ba4db8dcf29c01c25e04071973a464a31dd96016dcdbe3ec9427` |
| SDL3-devel-3.4.22-VC.zip | `8e2abf2c6a0d91593b1cc9af6da5368f916da7fc8defae1bb1921247ba30954b` |
| SDL3-devel-3.4.22-mingw.tar.gz | `ae41d22d9ce52214e9d691415caaa1205d9e3eedd0a903a87b0202dba73975c0` |
| SDL3-3.4.22-win32-x64.zip | `274a51d063f1e66dc4a529af80e52e5f9de382be3f045b84f0560d76b277f417` |

Record the compiled SDL header version (`SDL_VERSION`), loaded
`SDL_GetVersion()` (3.4.22 is 3004022), loaded path, SDK/package
hashes and actual device/display for release qualification; merely
linking an SDK does not establish the DLL selected at runtime.
The tested Linux shared-library swap and header compilation provide
focused compatibility evidence, not a native MSVC/discrete-GPU or
full desktop platform qualification. Keep tracker 04 open.

### Record the selected device

Set `ASTRAL_EXPLORERS_VULKAN_REPORT=1` in the environment of
`tools/test_vulkan.py` and pass `--window`. The host reports the SDL
header and runtime versions, loaded library path, selected GPU, driver
strings, video backend and requested sample count to stderr alongside
the actual MSAA setting. The window process adds the display name,
mode dimensions, pixel density and refresh rate. The fixture keeps
stdout for raw pixels. The test script prints the diagnostic lines.

Use the reported path to hash the loaded library. On Windows the
lookup expects the documented SDL3.dll deployment. The optional device
properties require SDL 3.4 or newer at runtime. Missing fields read
`unavailable`. Record the GPU type independently and include OS and
compiler details. A reported refresh rate is a display setting,
independent of the presentation rate achieved by the game.

## Test on macOS with MoltenVK

Install the macOS Vulkan SDK with MoltenVK, `glslangValidator` and the
Khronos validation layer. Install Python 3 and the SDL3 build dependencies.
These commands assume the SDK's system-wide installation in `/usr/local`.
Adjust the driver path for a local SDK installation. Check that
`vulkaninfo` lists the Apple GPU and MoltenVK.

```sh
brew install sdl3 freetype libpng pkg-config
export VK_DRIVER_FILES=/usr/local/share/vulkan/icd.d/MoltenVK_icd.json
vulkaninfo --summary
cargo build --locked --release --features vulkan
python3 tools/test_vulkan.py target/release/astral-explorers --window
cargo test --locked --features vulkan --all-targets
```

The feature selects SDL3 with Vulkan for the Mac desktop executable.
It uses the usual Mac save directory and loads Arial, Arial Bold and Menlo
from the system fonts. Use `cargo run --locked --release --features vulkan`
to open the game. Build without the feature to return to AppKit and Metal.

## Reproduce on Linux and Windows

Build from the project root as described in the main README. For Linux
software Vulkan on a machine without a display, set
`SDL_VIDEODRIVER=offscreen`, select Mesa lavapipe if needed, and install
Khronos validation layers. On a Linux or Windows display machine omit
the offscreen driver setting.

```sh
cargo build --locked
python3 tools/test_vulkan.py target/debug/astral-explorers --window
cargo test --locked --bin astral-explorers
cargo test --locked --no-default-features --lib
```

On Windows append `.exe` to the executable path and use `python` if
`python3` is unavailable. The Vulkan test constructs a tiny independent
KFR for reversed depth and HUD ordering, guards against file overwrite
through a hard link or a bad record, and compares real stock bay,
flight, map and paired-track captures to two fresh-process replay frames. The
optional window smoke test exercises three actual swapchain submissions
and exits without requiring a click. It is not physical display validation
when running under SDL's offscreen driver.

### Window resize, minimize and focus

On a windowed desktop, replace `--window` with `--lifecycle resize`.
This repeats the stock checks and runs a four-submission test at
each of 1× and 4×. The first image establishes the original logical
size and swapchain dimensions. The host requests an 80-point width
change and the original size in turn. It waits for SDL resize events
and compares every acquired size with the current window in pixels.
After submission three it requests minimization. Require both the SDL
event and minimized flag, a suspended loop, restoration and a fourth
submission at the original size. The test prints each transition.

Use `--lifecycle focus` for the stricter run. Keep the game in the
foreground and click its title bar if the window manager needs help
granting keyboard focus. This run requires focus before minimization,
a real focus-loss event through the input callback, and focus regained
after restoration. An incomplete sequence fails after 45 seconds.
Neither mode injects events. The resize run records observed focus
events but leaves focus qualification open. Both modes enable the
[device report](#record-the-selected-device). Do not interpret their
window timings as steady-state rendering costs.

Set `ASTRAL_EXPLORERS_VULKAN_DEBUG=1` to request SDL and Vulkan validation.
The test script requests it automatically and fails on Vulkan validation
errors. `ASTRAL_EXPLORERS_VULKAN_MSAA=1` forces 1x. Existing KFR
capture/replay, full panel captures, repeat checks, raw BGRA and
first-frame RSS reporting work through their original CLI options.

For per-frame CPU-side submit, fence wait and byte-verified readback wall times, see the [civilian profiling procedure](../../benchmarks/spaceplane/README.md). These are not GPU timestamps.

### Neutral graphics-only qualification subset

For the independent geometry/HUD replay oracle without game or flight
scenes, run only:

```sh
cargo build --release --locked
python3 tools/test_vulkan.py target/release/astral-explorers --fixture-only
```

The fixture is a synthetic 64 × 64 KFR with two colored triangles and
asymmetric HUD marks. It requests both 1× and 4× MSAA, verifies repeated
raw frame readbacks and checks depth, HUD and image orientation.
Do not omit `--fixture-only` for this deliberately restricted subset.

The separate [neutral native host driver](../../tools/vulkan_neutral_window.c)
uses the actual `kl_run_with_assets` adapter with a single HUD rectangle, no game
or simulation callback. It supports repeated capture with an independent
asymmetric pixel oracle and an SDL window lifecycle check. Its linker
wrappers are for Linux GNU toolchains; it is not the Windows/MSVC
qualification executable. Build it against the shader header generated
by the same exact release build, using the installed SDL3, libpng and
FreeType development headers/libraries. For example:

```sh
cc -std=gnu11 -O2 -ffunction-sections -fdata-sections \
  -Wl,--gc-sections -Wl,--wrap=SDL_CreateWindow \
  -Wl,--wrap=SDL_WaitAndAcquireGPUSwapchainTexture \
  -Wl,--wrap=SDL_SubmitGPUCommandBuffer \
  -I"$SHADER_DIR" -I"$DEPS/include" -I"$DEPS/include/freetype2" \
  -I"$DEPS/include/libpng16" tools/vulkan_neutral_window.c \
  -L"$DEPS_LIB" -lSDL3 -lfreetype -lpng16 -lz -lm -o target/vulkan-neutral-window
SDL_VIDEODRIVER=offscreen ASTRAL_EXPLORERS_VULKAN_DEBUG=1 \
  ASTRAL_EXPLORERS_VERIFY_CAPTURE=3 ASTRAL_EXPLORERS_VULKAN_MSAA=1 \
  target/vulkan-neutral-window target/neutral.png
SDL_VIDEODRIVER=offscreen ASTRAL_EXPLORERS_VULKAN_DEBUG=1 \
  ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES=4 ASTRAL_EXPLORERS_VULKAN_MSAA=1 \
  target/vulkan-neutral-window
```

Repeat at requested 4×. Set the desired available Vulkan ICD and
validation layer paths. Record the OS, compiler, GPU/device type, driver,
display backend, requested/actual sample count, raw/capture/replay
results and any validation messages. The Linux offscreen lifecycle
check requests 1080 × 720 → 1280 × 800 → 1080 × 720 after submissions,
and injects one synthetic SDL focus-loss event to check the neutral
callback path. This is not an actual window-manager focus or physical
display test. Offscreen success does not qualify real minimize/restore,
physical input, a discrete GPU, or native Windows/MSVC.

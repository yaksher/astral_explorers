# Vulkan desktop adapter

The Rust presenter and KFR v6 contract are shared with Metal. The C adapter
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
resources after their last GPU use. It follows the Metal scene order:
terrain/trees, reverse-depth sky, craft and subdraws, effects, navball,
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
[SDL 3.4's Vulkan backend](https://github.com/libsdl-org/SDL/blob/release-3.4.x/src/gpu/vulkan/SDL_gpu_vulkan.c)
requests 2D views for 3D images while disabling that feature on portability
devices. On macOS, each Z slice occupies a layer of a 2D array instead.
[The volume sampler](volume.hlsl)
interpolates across slices at each level, then blends the two levels.
Linux and Windows retain native 3D textures.

MSAA is 4x if the selected adapter supports both color and depth formats,
otherwise 1x. SDL 3.2 does not expose Metal's alpha-to-coverage/alpha-to-one
combination, so billboard edges use alpha blending in both modes. Computed
fields use RGBA32 float storage for portable Vulkan image binding; Metal uses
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

Set `ASTRAL_EXPLORERS_VULKAN_DEBUG=1` to request SDL and Vulkan validation.
The test script requests it automatically and fails on Vulkan validation
errors. `ASTRAL_EXPLORERS_VULKAN_MSAA=1` forces 1x. Existing KFR
capture/replay, full panel captures, repeat checks, raw BGRA and
first-frame RSS reporting work through their original CLI options.

For per-frame CPU-side submit, fence wait and byte-verified readback wall times, see the [civilian profiling procedure](../../benchmarks/spaceplane/README.md). These are not GPU timestamps.

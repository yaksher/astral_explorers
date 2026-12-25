# Generic 3D mip-copy isolation: backend reproduction

**Neutral isolation completed. No production fix.**
The neutral qualification at `ea7852b` reproduced 20 Vulkan
validation messages in each of two 4× offscreen resize runs:
3D copy extent 96 at smaller mip depths. The 1× lifecycle and
neutral 1×/4× capture/replay tests were clean. See the
[actual neutral qualification](../20261225-neutral-linux/README.md).
The existing host's explicit 3D bake copy sends per-level
`side`, not base depth. The two diagnostics below isolate
the failure beyond the application copy loop.

Two independent diagnostics were run:

- [Actual app copy trace](../../../../tools/vulkan_volume_copy_trace.c)
  logs the SDL copy arguments and submit boundaries in the
  actual neutral host reproduction. Compare the observed depth
  and mip arguments to the validation messages. This does not
  log internal Vulkan backend calls.
- [Generic standalone volume probe](../../../../tools/vulkan_volume_copy_probe.c)
  creates two neutral 96³ RGBA32F mipmapped 3D textures,
  with deterministic distinct constant words per mip. Compare
  direct mip uploads versus explicit correctly side-sized copy
  from one-level source textures. Retain both volumes through
  ordinary 1×/4× offscreen color/depth target resizes and clear/
  resolve/blit submissions, then verify every raw mip word
  before and after resizing. No shaders, assets, terrain,
  vehicle, game or simulation code in this probe.

Build with the current SDL3 development headers/library and
validation layer, with the same available ICD and offscreen
environment as the neutral qualification. Example:

```sh
cc -std=gnu11 -O2 -I"$DEPS/include" tools/vulkan_volume_copy_probe.c \
  -L"$DEPS_LIB" -lSDL3 -o target/vulkan-volume-probe
cc -std=gnu11 -O2 -shared -fPIC -I"$DEPS/include" \
  tools/vulkan_volume_copy_trace.c -ldl -o target/vulkan-volume-trace.so
```

Run the actual neutral lifecycle with the trace interposer
(`LD_PRELOAD`), requested 4×, validation enabled and smoke frame
count four; compare to the already known exact reproduction.
Then run the generic modes `copy 1 1`, `copy 4 1`,
`direct 1 1`, `direct 4 1` with the same SDL Vulkan driver.
The final argument bounds resize rounds to 1–4. Check *both*
raw mip equality and validation logs; a process exit of zero
does not waive a validation error. Additional bounded resize
rounds may distinguish intermittent allocator pressure.

## Results on the same available software driver

Compiled the standalone probe and trace with the system C compiler
against SDL 3.2.10 and Mesa 25.0.7 llvmpipe (LLVM 19.1.7);
Khronos validation enabled. The driver only uses neutral textures,
clear/resolve/blit, resize and GPU readback. No game or shaders.

| Standalone path | Requested MSAA | Exit | Validation messages | Before/after mip words |
|---|---:|---:|---:|---|
| [Explicit correct copies](copy-1.log) | 1× | 0 | 0 | exact all levels |
| [Explicit correct copies](copy-4.log) | 4× | 0 | 20 | exact all levels |
| [Direct per-mip upload](direct-1.log) | 1× | 0 | 0 | exact all levels |
| [Direct per-mip upload](direct-4.log) | 4× | 0 | 20 | exact all levels |

The direct upload version never calls
`SDL_CopyGPUTextureToTexture`. Nevertheless the 4× run emits the
same ten source and ten destination VkCmdCopyImage extent
validation errors as the explicit-copy run and earlier neutral host
reproduction: depth 96 overruns the smaller mip's depth. Both modes
acquire/submit 1080×720 → 1280×800 → 1080×720 → 1080×720.
Even though the observed mip readbacks happen to be exact, Vulkan
validation is failed; that is not a safety waiver.

The [actual neutral host app trace](actual-host-trace.log) provides a
separate check: all 14 application-side SDL texture copies are at
startup and use exactly the correct extents 96,48,24,12,6,3,1 for
each of the two volumes, with cycling false. The copy count remains
14 after setup and all four actual window submits. The 4× window
still emits 20 matching validation errors. No wrong application
copy extent was observed.

This isolates the defect to the SDL Vulkan backend's handling of
resident mipmapped 3D images under the resized 4× target workload,
independently of the game's bake shader and explicit copy loop.
## Version-matched upstream source corroboration

In the official [SDL 3.2.10 Vulkan backend](https://github.com/libsdl-org/SDL/blob/release-3.2.10/src/gpu/vulkan/SDL_gpu_vulkan.c#L9867-L9887),
`VULKAN_INTERNAL_DefragmentMemory` scales the image copy width and
height by the source mip but uses the unscaled base volume depth at
every mip. [VULKAN_Submit](https://github.com/libsdl-org/SDL/blob/release-3.2.10/src/gpu/vulkan/SDL_gpu_vulkan.c#L9709-L9715)
invokes that routine during qualifying presentation submissions with
allocations queued for relocation. This precisely accounts for the
observed erroneous depth 96 at the five smaller affected levels in
each of the two resident volumes. The standalone direct-upload
reproduction and the application's correct copy arguments support
the source diagnosis; no internal dynamic call stack was collected.

The same source defect remains in [3.2.30](https://github.com/libsdl-org/SDL/blob/release-3.2.30/src/gpu/vulkan/SDL_gpu_vulkan.c#L10006)
and [3.4.20](https://github.com/libsdl-org/SDL/blob/release-3.4.20/src/gpu/vulkan/SDL_gpu_vulkan.c#L10194).
The official [3.4.22 release](https://github.com/libsdl-org/SDL/blob/release-3.4.22/src/gpu/vulkan/SDL_gpu_vulkan.c#L10202)
now scales 3D depth by the mip and clamps it to at least one;
non-volume depth remains one. That release is source-checked,
not built or run here. First test the standalone neutral probe and
actual neutral lifecycle against a supported SDL release containing
this correction (and retain the original probes as regressions).
A dependency change is not part of this evidence commit.

No production graphics changes, physical GPU, Windows/MSVC or
full tracker 04 qualification claim.

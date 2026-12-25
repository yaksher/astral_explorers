# Native empty-sky test-only integration

**Receipt clarification:** the original fixture below omitted the background
clip rectangle; [the corrected full-view qualification](FULL_VIEW_CORRECTION.md)
passes exact full star/ring/terrain frame comparisons at both sample counts.
The original timing is limited to its incomplete-background fixture, not
a representative full-viewport result.

Follow-up to the [field/sample qualification and proof](README.md). No ordinary
release activation. `native/vulkan/host.c` includes the experiment only under
`ASTRAL_EMPTY_SKY_EXPERIMENT` and not the development-shader macro. The ordinary
`kl_run` does **not** call the initializer, and there is no user environment
switch. SDL3.2.10 identifies the backend only as `vulkan`, not the physical
device/driver revision; the source-linked qualification launcher verifies the
sole available exact qualified software CPU Vulkan device and pins its ICD,
then explicitly certifies the private initializer. For an ordinary application
or an uncertified/ambiguous backend, keep the original full-field path. Do not
interpret this diagnostic as a portable backend capability test.

## Resource and fallback behavior

- `empty_sky_experiment.h` implements the same conservative chart-only C guard
  as the prior Python probe, finite bounded inputs, strict padded-plane
  inequality and actual Earth shader-depth override. It selects no new
  atmosphere, introduces no Scene words and changes no physics/terrain.
- A certified source-linked driver may initialize three 1×1 Vulkan textures
  (same RGBA32F format and sampler/storage use as full fields). Use the original
  shader's inside-sphere constant path once. Publish readiness only after a
  successful fence wait. The fields are immutable thereafter. Any optional
  resource/command failure releases partial resources and leaves the standard
  full-field path. An uncertified init disables the experiment.
- Select the three immutable references locally per native draw only if ready,
  enabled, non-forced and guard-positive. Full sky dimensions, Scene cache key
  and validity remain untouched. Returning to a prior full view can use its
  still-valid full fields; resizing while empty never creates a new full field
  until a nonempty draw arrives. All existing scenery consumers receive the
  selected references. Forced/replay, development shaders, unsupported/invalid
  scenes and ordinary builds retain the original path. Teardown releases the
  diagnostic resources after the renderer is idle.
- The test-only `native_probe.c` uses the actual production `setup`, `targets`,
  `render`, sky shader and selected native texture references. It explicitly
  injects failure creating the second tiny field and verifies no partial
  resource/enablement and a successful full-field fallback draw. No Game,
  simulation, input, physical display or trajectory/control state is involved.

## Exact native visual verification

At source base `4e660edcfc1531e5226d099940eec57502ec855e` plus the qualification
and conditional host experiment, generate six frozen epoch-zero neutral map
terrain/Scene packets from the actual `Landscape::draw_system` and
`Sky::submit_map` (Rust `native_packets.rs`, no Game). IDs refer to the same
fixed camera fixtures in the preceding scene qualification. Moon 288/290 and
Mercury 864 satisfy the guard; Moon 298 is ambiguous, Saturn 4896 and Earth 0
are normal fallback. Geometry quality angle 0.35°, map 1440×900 logical
coordinates, actual 2,528–2,920 rendered patches per scene. Raw exact packet
SHA-256 `7850d7b5b9a241de6d3c7723eee5787bb27f253b48c3bb951083f77aa79283ee`.

Linux x86-64, SDL offscreen, pinned single CPU llvmpipe (Mesa
25.0.7-2+deb13u1 LLVM19.1.7, Vulkan API1.4.305), Khronos validation 1.4.309,
`LP_NUM_THREADS=1` and CPU4. Exact production sky shader SPIR-V SHA-256
`7fc2e53ae1a724d854904abd9440f75ed682f2f88573f462bb3586e02bcc5c30`.
The source-linked driver matched nine full BGRA frames at **each** 1× and 4×
MSAA. Four 1440×900 and five 1080×675 readbacks per mode (same logical size,
resized physical target). Sequence: Earth full → Moon empty → identical Earth
cached full → Mercury empty → resize while empty → Saturn normal on resized
field → ambiguous Moon fallback → forced full → Moon empty again. Cache
stamps/dimensions were asserted preserved through empty selections and updated
when required on return to ordinary path. Uncertified init and injected
second tiny allocation failure both left no partial resources and gave a
successful ordinary-path draw. No Vulkan validation error reported in either
quality run or timing log. Four saved PNG pairs also `cmp` byte-identical;
neutral Moon globe and resized Saturn globe visually reviewed. Exact hashes
and logs: [SHA-256](native-sha256.txt), [1×](quality-1.log), [4×](quality-4.log).
These are actual complete offscreen scenery draws, not the earlier individual
field probe. The desktop CLI, physical display, Metal and other GPUs were not
run or certified.

## Bounded paired timing (software renderer only)

Same actual host and fixed scenic geometry packets in one native process.
1× MSAA at 1440×900, startup initialization excluded. Warm each mode; three
alternating paired blocks of 12 frames per mode per workload. `positive`
changes Moon/Mercury Scene every frame, all 36 candidate draws choose immutable
fields. `mixed` changes positive and ordinary scenes (21/36 candidate draws
use the immutable fields). Both modes reset the normal sky-valid flag before
each sequence, and use identical packets, native transfer path and texture
readback. Thread CPU includes actual host render/encode/copy/submit/fence/map
calls, wall includes waiting for completion; PNG encoding and image comparison
are excluded. No GPU timestamp measurement. Median of run-level p50/p95 in ms:

| Workload | Original thread CPU | Experiment thread CPU | Original wall | Experiment wall |
|---|---:|---:|---:|---:|
| Positive scene changes | 1.697 / 26.012 | 4.760 / 37.907 | 809.083 / 1043.389 | 689.030 / 989.892 |
| Mixed scene changes | 1.674 / 6.223 | 1.697 / 2.426 | 816.434 / 1129.836 | 781.051 / 1105.486 |

Positive-only paired wall medians: 809.08→683.77, 763.62→689.03,
897.18→768.59 ms. Mixed: 851.72→807.73, 806.74→781.05, 816.43→762.07 ms.
The software-renderer wall median decreases 14.8% and 4.3%, respectively,
with all three pairs improving in both workloads. Thread CPU varies sharply;
positive median-of-runs is materially worse and mixed nearly flat. Pooled
positive thread CPU p50/p95 1.646/26.012→1.860/37.907 ms; mixed
1.754/7.639→1.783/6.356 ms. **No CPU speedup claim.** Raw
[timing log](timing.log). These slow CPU-rendered offscreen timings do not
predict hardware GPU performance, FPS, power or physical presentation. The
experiment remains compile-test-gated and ordinary release remains off.
Consider ordinary activation only after reliable physical-device certification,
backend-specific numerical/resource validation, full actual CLI captures and
representative hardware timing demonstrating a useful effect.

## Reproduction

Use [native_qualification.sh](native_qualification.sh) from a compatible
Linux development environment after setting `ASTRAL_DEPS_ROOT`,
`ASTRAL_DEPS_LIBDIR`, `ASTRAL_EMPTY_SKY_RLIB` (the exact baseline-source
library), `ASTRAL_EMPTY_SKY_RELEASE_DEPS`, and `ASTRAL_EMPTY_SKY_NATIVE_OUT`
(native dependency search path). It stages the frozen packet source, builds
only the source-linked C diagnostic with the original production shader set,
checks the sole exact llvmpipe ICD/driver/validation layer and refuses an
uncertified backend. `taskset -c 4 native_qualification.sh OUT quality` and
`taskset -c 4 native_qualification.sh OUT timing` reproduce the two independent
bounded runs. Actual run reused the already-generated baseline shader header
(the sky SPIR-V hash above matches the original converter qualification).
Raw scene/geometry packets and PNGs retained separately with listed hashes;
no 42 MB binary fixture or compiled native test is duplicated in the repo.

# Bounded native upload arena for changing scenery

Exact integrated base `72e4b44d62ab64f36109bf1fc3eb435982c9b7b3`
(upstream `c10334c` with earlier primary performance passes).
Previous fixed-view native residency and packed generic uploads are
already present. This experiment targets **changed** scenery epochs,
not the already optimized exact completed reuse. No terrain generation,
mesh, tree selection, packet producer, editor, shader, dynamics or
control changes.

## Initial changing-payload profile

The prior fixed-view native residency eliminated repeated exact
scenery uploads. A moving camera/flight view still supplies new
camera-relative scenery bytes each time. The old changed path
created, mapped, copied and released each independent scenery
transfer buffer at every upload.

A narrow native SDL test against the exact common source alternated
the real previous verified stock KFR scenery batches (map, orbit,
pad, one-second ascent) with a different output revision each draw.
It checked every uploaded destination byte using actual Vulkan
buffer download and fences. This initial [profile](initial-native-rows.csv.gz)
is exploratory, 180 retained per scene, host thread CPU.

| Stock payload | Actual changing bytes | Old copy-pass p50/p95 (µs) |
|---|---:|---:|
| Map | 642,816 | 208.47 / 361.31 |
| Orbit | 2,247,264 | 729.12 / 1,267.10 |
| Pad | 4,011,552 | 1,318.40 / 2,119.28 |
| Ascent | 4,029,760 | 1,483.39 / 2,245.40 |

This is upload-only CPU with real driver allocations/copies, not
physical GPU execution, scanout or overall FPS.

## Candidate and retention bound

The native renderer owns at most one application staging arena for
changed scenery. Its capacity rounds up to a power of two (minimum
64 KiB, maximum **8 MiB**) and grows only when necessary. The exact
old destination buffers and their capacity/cycle policy are
unchanged. Each changed frame maps the arena with SDL's **cycle**
flag and writes every referenced byte of the terrain/tree/sprite
ranges before issuing the same destination upload regions. This
allows queued old readers to retain their backing allocations.
The aggregate source offsets and sizes are checked for four-byte
alignment and bounded size.

An empty scenery frame, oversized/unaligned payload, failed
preparation/mapping, or renderer cleanup releases the arena. After
120 consecutive exact-reuse callbacks it also releases the idle
CPU staging arena, not the still-resident GPU destination buffers.
The fallback is the original fresh per-range upload path; no
quality or geometry fallback. During high-water growth SDL may
retain the old backing until commands retire, and cycling may
retain driver-owned backing stores. The stated cap is application
arena capacity, not driver allocator/RSS usage. Stock exploratory
payloads retained one 4 MiB arena. No permanent extra GPU
destination buffers.

The earlier rejected experiment retained several small generic
per-slot staging buffers with ambiguous broad timing. This is one
bounded arena for the large changing scenery group, motivated and
accepted only by direct real-driver paired evidence. Short exploratory
[serial](exploratory-1.csv.gz) and [queued](exploratory-3.csv.gz)
pairs on the prior stock records verified feasibility; they are not
included in the final integrated-capture timing statistics below.

## Lifetime and edge checks

The pure [layout/cap check](../scenery_stage_test.c) passed aligned
offsets, empty/oversized and overflow fallback, and the bounded
high-water rule. The updated [actual driver lifetime test](../scenery_residency_driver.c)
uses the same production host function and exact stock KFR bytes.
[Fourteen queued destination readbacks](queued-lifetime.txt) passed
with Vulkan validation, including growth while old readers may
still be pending, exact reuse, changed cycling, empty-frame release,
count invalidation, forced upload, long-idle staging release without
losing resident data, and a synthetic >8 MiB opaque storage control
that forces the original fresh upload and then correct smaller
arena recreation. No shader interprets the opaque control bytes.

```sh
cc -std=c11 -O2 -Wall -Wextra -Werror \
  benchmarks/spaceplane/hotpaths/scenery_stage_test.c -o target/scenery-stage-test
target/scenery-stage-test
```

Linux SDL Vulkan / Mesa 25.0.7 llvmpipe LLVM 19.1.7, one software
worker, logical CPU6 pinned. GPU resource and byte checks use a
real driver, not physical hardware qualification.

## Matched actual changing-payload driver timings

The integrated baseline CLI from the common checkout and final
candidate both produced the same full [KFR and PNG bytes](actual-integrated-capture-sha256.txt)
for five actual 1440×900 1× MSAA stock captures, with validation
enabled: flight at 1, 2 and 3 seconds of ordinary ascent, and map
at 1500 seconds with yaw 20° versus 42° (same tilt 38°, zoom 4).
These are different real camera/flight outputs; the test alternates
these original captured byte arrays, assigning a changed revision
on every iteration. No artificial dynamics or terrain generation.
[Release binary hashes](release-sha256.txt) identify the exact common
baseline supplied by the other worker and one final integrated
candidate build (same release civilian-profile configuration).

[Direct driver harness](../moving_scenery_upload_driver.c) uses the
actual native upload function, CRC-checked original KFR scenery
arrays and separate destination buffers for A (forced original
fresh staging) and B (arena). A/B order alternates on each pair.
Each destination range is downloaded and bit-compared against the
original input after its own fence. Depth 1 waits each readback
before the next upload; depth 3 allows up to three pending
commands per variant, cycling the real upload/destination backing
storage while readers may still be queued. Both time the actual
native copy-pass CPU and actual submit call CPU separately, with
equal readback work and no shader/raster execution.

```sh
# Compile the actual host C source from this candidate and configured native deps.
cc -std=gnu11 -O3 -ffunction-sections -fdata-sections -Wl,--gc-sections \
  -I"$SHADER_DIR" -I"$ASTRAL_DEPS_ROOT/include" \
  -I"$ASTRAL_DEPS_ROOT/include/freetype2" -I"$ASTRAL_DEPS_ROOT/include/libpng16" \
  benchmarks/spaceplane/hotpaths/moving_scenery_upload_driver.c \
  -L"$ASTRAL_DEPS_LIBDIR" -lSDL3 -lfreetype -lpng16 -lz -lm \
  -o target/moving-scenery-driver
for depth in 1 3; do
  ASTRAL_SCENERY_QUEUE_DEPTH="$depth" taskset -c 6 target/moving-scenery-driver \
    120 ascent1.kfr ascent2.kfr ascent3.kfr map1.kfr map2.kfr
done
ASTRAL_SCENERY_QUEUE_DEPTH=3 taskset -c 6 target/moving-scenery-driver \
  240 ascent1.kfr ascent2.kfr ascent3.kfr map1.kfr map2.kfr
```

Three blocks per run, 30 warmup cycles per block, 120 retained
pairs/case/block, then independent depth-three confirmation with
240. [Depth 1 raw](final-1.csv.gz), [depth 3 raw](final-3.csv.gz),
[depth 3 confirmation raw](confirm-3.csv.gz): **7,200 retained
A/B pairs** in all, exact destination readback for every variant
including warmups. [Independent depth-three validation run](validation-depth3.txt)
also passed every byte comparison. Actual integrated mixed sequence
reaches the bounded 8 MiB application arena, not a driver RSS claim.

Copy-pass CPU nearest-rank p50/p95 (µs), separate from submit:

| Actual capture | Bytes | Depth 1 A → B | Depth 3 A → B | Confirmation depth 3 A → B |
|---|---:|---:|---:|---:|
| Ascent 1s | 4,029,760 | 1361.89/1645.04 → 351.73/464.12 | 1537.62/1785.93 → 406.63/563.64 | 1504.85/1874.15 → 396.61/578.55 |
| Ascent 2s | 4,219,360 | 1565.99/2021.47 → 371.24/479.40 | 1616.23/1936.53 → 401.76/572.31 | 1558.03/1911.08 → 403.95/588.33 |
| Ascent 3s | 4,395,744 | 1682.47/2009.94 → 390.05/485.29 | 1677.57/1947.28 → 429.59/559.62 | 1634.29/2029.93 → 430.68/624.36 |
| Map yaw 20° | 1,254,528 | 495.05/609.46 → 103.71/145.86 | 501.85/578.86 → 113.98/165.06 | 462.17/593.91 → 115.77/176.49 |
| Map yaw 42° | 1,231,200 | 434.35/531.62 → 91.52/140.33 | 475.10/585.92 → 99.67/167.59 | 438.51/575.09 → 100.17/170.47 |

Submission CPU alone is mixed. To check that work is not merely
shifted to submission, the confirmation's **per-sample sum** of
copy-pass and submit CPU (not the sum of independently rounded
medians), p50/p95 µs:

| Actual capture | A | B |
|---|---:|---:|
| Ascent 1s | 1543.07 / 1949.03 | 523.08 / 822.37 |
| Ascent 2s | 1655.56 / 2160.04 | 518.38 / 829.34 |
| Ascent 3s | 1715.32 / 2238.36 | 529.87 / 924.50 |
| Map yaw 20° | 513.42 / 831.70 | 141.10 / 396.17 |
| Map yaw 42° | 457.62 / 616.46 | 127.98 / 280.61 |

The actual queued changing-payload copy medians improve roughly
74–77%, and copy+submit medians 66–73%. About 1.0–1.2 ms combined
host CPU saved for the larger stock ascent batches. These are
real driver copy-path measurements, not FPS or overall frame time.

## Actual full renderer replay proxy

The default KFR replay path still uploads **every** scenery region
on each frame; it does not use fixed-view residency. The
`ASTRAL_EXPLORERS_FORCE_FRESH_SCENERY_STAGING=1` control retains the
original independent fresh staging. Both A and B use the same final
release and retain the previous packed generic upload path, and
render the same actual immutable stock recording. Repeated readback
checks every pixel and final PNG. This is a full native renderer
**full-upload proxy**, not actual changing producer views; the
alternating actual changed-record test above supplies the latter.

```sh
# Exact common baseline and candidate normal stock entry points.
python3 benchmarks/spaceplane/hotpaths/scenery_stage_native_pairs.py capture BEFORE ORIGINAL
python3 benchmarks/spaceplane/hotpaths/scenery_stage_native_pairs.py capture AFTER CANDIDATE
python3 benchmarks/spaceplane/hotpaths/scenery_stage_native_pairs.py compare ORIGINAL CANDIDATE
cc -O2 -shared -fPIC -I"$ASTRAL_DEPS_ROOT/include" \
  benchmarks/spaceplane/hotpaths/copy_pass_profile.c -o target/copy-pass.so -ldl
taskset -c 6 python3 benchmarks/spaceplane/hotpaths/scenery_stage_native_pairs.py replay \
  AFTER ORIGINAL OUT target/copy-pass.so --frames 4
```

AB/BA/AB, four readbacks per process, first two warmups omitted,
six retained per variant/scene. [Raw actual native rows](native-replay-proxy.csv.gz)
include upload region/byte counts, which were identical A/B on
every frame. The interposer measures host-thread copy-pass CPU
and command-buffer acquire-through-submit CPU, not fence waits
or GPU execution. Pooled p50/p95, µs:

| Stock replay | Fresh copy pass | Arena copy pass | Fresh acquire→submit | Arena acquire→submit |
|---|---:|---:|---:|---:|
| Ascent 2s | 4415.23 / 5848.03 | 708.52 / 962.84 | 5410.64 / 6522.84 | 947.34 / 1245.31 |
| Map yaw 42° | 672.74 / 786.64 | 302.23 / 344.36 | 859.63 / 1484.59 | 474.78 / 611.87 |

All three paired block copy medians favor the arena. Baseline
ascent times vary substantially across fresh software renderer
processes; these small-sample medians are secondary evidence, not
an extrapolated frame-rate result. The larger alternating
actual-payload driver runs are the primary measurement.

A separate validation-enabled transfer API count run performs
two exact native replay readbacks per scene, including setup.
[Raw API counts](native-transfer-counts.csv):

| Stock replay | Create/release A → B | Map A → B |
|---|---:|---:|
| Ascent 2s | 13 → 10 | 14 → 12 |
| Map yaw 42° | 8 → 7 | 9 → 9 |

These are caller-visible SDL API counts, not driver allocation
counts, and the interposer's per-call timings are not used as
speedup evidence. The arena still submits **all** original
destination bytes, fully rewriting referenced staging ranges on
each changed/uploaded frame.

In addition to the five actual matched 1× captures, the normal
stock ascent2 **4× MSAA** baseline/candidate capture pair matched
complete [KFR and PNG bytes](ascent-4x-sha256.txt). The actual
[1×/4× Vulkan depth/HUD/orientation fixture](vulkan-fixture.txt),
two-repeat validation-enabled native full-upload replays from the
original stock captures, and three [offscreen native window
submissions](vulkan-window.txt) passed. The release build reused
the prior local target and the exact common baseline executable
supplied by the editor worker; no duplicate heavy baseline build.
Formatting and narrow C tests passed. No terrain generation,
native ABI, KFR schema or Metal code change. No monolithic
desktop suite, physical GPU/display, Windows/MSVC or Metal
runtime qualification is claimed.

# Fresh packed nonterrain transfer experiment

Exact base `78f4dda4d6e8ba8881cfa1ea470e674d99c5c039`.
Linux x86-64, release Rust 1.95.0, SDL Vulkan/Mesa 25.0.7 llvmpipe
(LLVM 19.1.7), CPU renderer, one software worker; shared host and
logical CPU 6 pinned. Neither copy-pass CPU nor serial verified
readback timing is a physical GPU, scanout or FPS measure.

## Actual native copy-pass profile

[Linux diagnostic interposer](../copy_pass_profile.c) attributes the
host-thread CPU and wall interval of a real buffer-upload copy pass
and command-buffer acquire-through-submit CPU. The serial replay path
identifies each frame by its real readback command, so setup texture
passes and fence wait are excluded from copy CPU. It counts submitted
buffer upload regions and bytes. The interposer does not suppress or
change any GPU operation. Clock/interposition overhead exists;
both variants use the same instrumentation. Separate transfer API
counts use the existing count interposer, not the timed probe.

The initial [real stock packet rows](initial-native-rows.csv) are six
sequential 1× MSAA readbacks per scene (first two warmups). The
baseline p50/p95 values in µs:

| Scene | Warm upload regions | Warm bytes | Copy-pass thread CPU | Acquire-through-submit thread CPU |
|---|---:|---:|---:|---:|
| Fixed pad | 4 | 4,259,748 | 2,150 / 2,256 | 2,642 / 12,674 |
| Orbital pilot | 4 | 2,525,608 | 1,238 / 3,562 | 1,637 / 4,090 |
| One-second ascent | 5 | 4,307,156 | 2,018 / 2,933 | 2,375 / 3,649 |
| Map | 3 | 914,904 | 510 / 563 | 804 / 1,210 |
| Bay (generic UI control) | 2 | 235,596 | 209 / 341 | 413 / 665 |

Most large uploaded bytes in stock flight are terrain and scenery.
The [record payload totals](initial-packet-bytes.csv) show 230–272 KiB
of generic shape/glyph/active pose bytes per frame in these cases.
The candidate does not optimize terrain traversal, quality, terrain
or tree transfer behavior, forecasts, geometry, or UI layout.

## Candidate

Instead of the earlier rejected persistent per-slot staging reuse,
pack the independent nonterrain shape/letter/effect/active-pose
storage upload slices into **one fresh** per-frame SDL transfer
allocation. Map/unmap once, copy every complete byte range into
a checked aligned staging offset, and issue the original destination
buffer upload for each range with unchanged cycle flag. Destination
buffers and capacities remain separate. No extra staging is retained
by application code between frames. Texture pages, model/index
revision policy, terrain, trees and sprites keep the old upload
path. No shader, frame format, simulation or native Metal change.

An empty/single range, unrepresentable aggregate size/alignment,
or transfer allocation/map failure retains the old independent
upload path. The narrow layout test checks offsets, gaps/empty ranges,
alignment and aggregate integer overflow:
```sh
cc -std=c11 -O2 -Wall -Wextra -Werror \
  benchmarks/spaceplane/hotpaths/packed_upload_test.c -o target/packed-upload-test
target/packed-upload-test
```


## Focused real-driver transfer measurement

The full native replay timing series was [abandoned](discarded-pressure.txt)
under shared-host memory/CPU pressure rather than treating large timing
outliers as a performance result. All five actual capture pairs had
already been verified byte-identical. The direct generic upload path is
small enough to compare in a focused SDL Vulkan driver test without the
large raster workload.

[Driver benchmark](../packed_upload_driver.c) directly includes the
native host's actual upload functions and checks KFR v6 magic,
CRC, batch sizes, and actual active pose span. It uses the unmodified
shape, glyph, effect and active-pose byte ranges from the five **actual
stock captures** ([source hashes](source-capture-sha256.txt)).
The ordinary test captures carry no active effect records; the
narrow aligned-layout check covers a fourth nonempty range
independently. No terrain, sky, or vehicle/body dynamics data is
altered or simulated by the harness.

A real SDL Vulkan GPU device is shared by two independent destination
buffer sets, and the old separate transfer routine is compared with
the packed routine in AB/BA order alternating each pair. Both use
actual storage-buffer destinations, submit, wait, and then compare
**every uploaded destination byte** downloaded from the device against
the capture source. The copy-pass CPU timer includes actual allocation,
mapping, copies, and uploads, but not readback, submission/fence wait or
rasterization. Submission call CPU is reported separately (both
variants also encode identical readbacks). The reference has the same
unmodified separate upload implementation for each generic range;
this is an isolated comparison, not the interleaved terrain/full-frame
copy-pass timing.

```sh
# Compile against the release build's generated shader header and
# configured SDL/Freetype/PNG libraries (host code is included directly;
# unused rendering functions/arrays are removed by linker GC).
cc -std=gnu11 -O3 -ffunction-sections -fdata-sections -Wl,--gc-sections \
  -I"$SHADER_DIR" -I"$ASTRAL_DEPS_ROOT/include" \
  -I"$ASTRAL_DEPS_ROOT/include/freetype2" -I"$ASTRAL_DEPS_ROOT/include/libpng16" \
  benchmarks/spaceplane/hotpaths/packed_upload_driver.c \
  -L"$ASTRAL_DEPS_LIBDIR" -lSDL3 -lfreetype -lpng16 -lz -lm \
  -o target/packed-upload-driver
taskset -c 6 target/packed-upload-driver 120 pad.kfr coast.kfr ascent.kfr map.kfr bay.kfr
taskset -c 6 target/packed-upload-driver 240 pad.kfr coast.kfr ascent.kfr map.kfr bay.kfr
```

[Initial](driver-pairs.csv.gz) and [confirmation](driver-confirmation.csv.gz):
three fresh label-payload blocks per case, 30 warmups per block,
120 then 240 retained pairs per block. Real device byte readback
comparison passed for every iteration, including additional successive
different stock payloads without resetting destination buffers.
A separate [validation-enabled run](driver-validation.txt) also passed
all destination readbacks without validation errors.

Nearest-rank pooled thread CPU p50/p95 (µs):

| Stock payload | Initial separate | Initial packed | Confirmation separate | Confirmation packed |
|---|---:|---:|---:|---:|
| Pad | 41.191 / 71.306 | 39.348 / 60.630 | 39.699 / 58.327 | 37.135 / 54.030 |
| Coast | 52.227 / 84.876 | 43.274 / 72.036 | 51.386 / 69.042 | 41.521 / 58.247 |
| Ascent | 51.326 / 101.470 | 42.543 / 74.680 | 50.284 / 68.020 | 40.961 / 57.726 |
| Map | 44.185 / 86.729 | 42.793 / 74.590 | 42.814 / 58.837 | 40.580 / 42.483 |
| Bay | 40.410 / 75.692 | 39.198 / 71.536 | 37.495 / 53.479 | 35.252 / 39.429 |

The local coast and ascent copy-pass medians improve about 17–19%
(roughly 9–10 µs) in every block, and the other generic payloads
have smaller reductions (roughly 2 µs in confirmation). Pooled
copy CPU tails improve. Submission call CPU is mixed: confirmation
medians vary only about ±0.35 µs; some submit p95s worsen. The data
do not establish a broad submission latency or frame-rate gain.

The final driver harness additionally checks an opaque fourth storage
range (arbitrary bytes, no shader interprets them) together with active
stock shape/glyph/pose ranges, and the real single-range fallback. It
reserves another 112 download bytes for those untimed controls and
[passed with Vulkan validation](driver-edge-validation.txt). The
pooled timing files above precede these extra untimed controls; the
production upload functions and measured stock copy operations are
unchanged.

## Actual native output and transfer calls

All five actual stock 1440×900 `--capture` pairs at 1× MSAA matched
whole KFR and PNG bytes (pad, orbital pilot, ascent, map, bay generic
UI control). Candidate captures requested validation. Twice-repeated
native readbacks from each original stock KFR matched the original
PNG and one another in **both** builds with validation enabled.
These are independent full actual renderer checks, distinct from
the upload-only timed harness.

The separate existing API interposer measured [total counts](native-transfer-counts.csv)
including setup and two verified readback frames per actual scene:

| Scene | Create/release A → B | Map A → B |
|---|---:|---:|
| Pad | 15 → 13 | 16 → 14 |
| Coast | 15 → 11 | 16 → 12 |
| Ascent | 17 → 13 | 18 → 14 |
| Map | 10 → 8 | 11 → 9 |
| Bay | 12 → 10 | 13 → 11 |

These are application-visible SDL transfer API calls, not Vulkan
driver allocation counts. The number and bytes of destination uploads
are unchanged; packing reduces staging alloc/map/unmap/release
turnover without a long-lived extra allocation. The API-count
interposer's per-call timings are not used as speedup evidence.

The candidate also passed the independent 1×/4×
[Vulkan depth/HUD/orientation fixture](vulkan-fixture.txt), byte-identical
[4× MSAA stock orbital pilot captures](coast-4x-sha256.txt) against the
baseline, and three [actual offscreen window smoke submissions](vulkan-window.txt)
with no validation errors reported. The narrow layout test, both release
builds and `cargo fmt --check` passed. No dynamics or solver code was
changed; no physical GPU/display, native Windows/MSVC or Metal runtime
qualification was attempted.

For a future full native copy-pass latency comparison on an otherwise
idle host, preserve one baseline KFR/PNG per scene with the initial
case names, then use:

```sh
cc -O2 -shared -fPIC -I"$ASTRAL_DEPS_ROOT/include" \
  benchmarks/spaceplane/hotpaths/copy_pass_profile.c -o target/copy-pass.so -ldl
taskset -c 6 python3 benchmarks/spaceplane/hotpaths/packed_upload_pairs.py \
  BEFORE AFTER ORIGINAL OUT target/copy-pass.so --frames 6
```

This runner checks whole capture/replay bytes, per-frame upload region
counts, payload bytes and complete timing rows; it was stopped in the
first block in this run due to environmental pressure and is not used
to claim any full-frame speedup.

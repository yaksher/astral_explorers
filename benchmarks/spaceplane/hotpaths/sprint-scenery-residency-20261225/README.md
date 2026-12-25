# Native residency of exact completed scenery packets

Incremental base `e99b359f9f6876f7f74c6a8f97ad5ccce58e332e`, the
previous verified fresh packed-upload pass on upstream
`78f4dda4d6e8ba8881cfa1ea470e674d99c5c039`. This experiment requires
that baseline; the previous glyph assembly optimization is orthogonal
and is not included or credited here. Both upload comparison modes
use the same packed native transfer code.

Existing Landscape already returns its **literal previous completed
terrain/tree/sprite arrays** when the exact view and retained terrain
snapshot match. Vulkan nevertheless stages and transfers all bytes on
every callback. On stock fixed pilot snapshots this is 2.25–4.01 MB
of repeated upload payload. The change does not alter LOD, terrain
samples, projected vertices, tree selection, or the exact reuse
criterion. It adds a producer output generation that advances on
every newly populated output (including partial streamed map frames);
only existing exact completed reuse preserves it.

A tail field in the Rust/C packet conveys this generation. Vulkan
keeps its existing scenery destination buffers resident when the
generation and **all three counts** match the last nonempty upload.
New/changed outputs use the old upload/cycle behavior unchanged.
Empty packets do not overwrite the record of resident buffers.
Scene/camera/shader uniforms still update each frame. No additional
CPU copy of the scenery arrays and no extra persistent GPU resources.
SDL retains the previous backing buffers for queued reads as before
on allocation growth/cycling. On upload failure residency is not
marked successful. The Metal packet layout mirrors the new field
but Metal continues its original upload path; KFR layout is unchanged.
Default verified replay still forces full buffer uploads, including
immutable scenery, to preserve the existing stress test.

## Producer invalidation check

`ASTRAL_EXPLORERS_VERIFY_SCENERY_REVISION=1` with the existing
release `--profile-civilian` diagnostic compares every scalar bit
of the terrain vertices and both instance batches whenever output
generation repeats, including signed zeros. It also verifies the
fixed-view empty gap, exact previous output reuse, and generation
invalidation when resizing/restoring the viewport. The probe
retains a reference copy only in this correctness diagnostic, outside
the ordinary rendering path. Do not use its overall CPU timings as
performance measurements.

[Actual callback observations](producer-revisions.csv.gz), 390
callbacks per view, 30 discarded warmups:

| Workload | Exact repeated generation / 360 warmed frames |
|---|---:|
| Fixed pad pilot | 360 |
| Fixed orbital pilot | 360 |
| Advancing ascent | 0 |
| Fixed orbit, moving map | 0 |
| Advancing ascent map | 0 |

All repeated ranges compare bit-for-bit. Pad and coast both retained
their old exact output across an empty draw and advanced generation
on resize and return even when returning to the original geometry.
Moving camera/flight cases conservatively invalidate each frame;
the optimization promises no transfer skip when output changes.

```sh
cargo build --release --frozen --features civilian-profile --bin astral-explorers
for case in ground-view coast-view ascent map-nav map; do
  ASTRAL_EXPLORERS_VERIFY_SCENERY_REVISION=1 taskset -c 6 \
    target/release/astral-explorers --profile-civilian "$case"
done
```

## Native residency and queued lifetime

The [pure decision test](../scenery_residency_test.c) passes first
upload, exact reuse, forced replay, revision/count invalidation and
empty-gap cases. The [actual SDL driver test](../scenery_residency_driver.c)
includes the same production upload function and reads actual scenery
bytes from four stock KFRs (checked CRC/batch sizes; [source hashes](baseline-capture-sha256.txt)).
It queues exact reuse and a changed larger output before the previous
readers retire, checks each old and new GPU destination byte after
fences, tests an empty gap, capacity reuse and cycling into changed
outputs, the defensive count-mismatch fallback, and forced upload.
[All ten queued readback comparisons](queued-readback.txt) passed
with Vulkan validation.

```sh
cc -std=c11 -O2 -Wall -Wextra -Werror \
  benchmarks/spaceplane/hotpaths/scenery_residency_test.c -o target/scenery-test
target/scenery-test
# Same release generated shader include and SDL/Freetype/PNG build dependencies.
cc -std=gnu11 -O3 -ffunction-sections -fdata-sections -Wl,--gc-sections \
  -I"$SHADER_DIR" -I"$ASTRAL_DEPS_ROOT/include" \
  -I"$ASTRAL_DEPS_ROOT/include/freetype2" -I"$ASTRAL_DEPS_ROOT/include/libpng16" \
  benchmarks/spaceplane/hotpaths/scenery_residency_driver.c \
  -L"$ASTRAL_DEPS_LIBDIR" -lSDL3 -lfreetype -lpng16 -lz -lm \
  -o target/scenery-driver
taskset -c 6 target/scenery-driver map.kfr pad.kfr coast.kfr ascent.kfr
```

Linux SDL Vulkan / Mesa 25.0.7 llvmpipe LLVM 19.1.7, one software
worker. This is real driver data and lifetime verification, not
physical GPU qualification or a GPU throughput measurement.

## Actual native repeated capture CPU

The optional `ASTRAL_EXPLORERS_VERIFY_CAPTURE=5` repeats the real
stock `--capture` callbacks with unchanged input and verifies **all
raw BGRA readbacks**, failing if any pixel changes. Unlike replay,
it exercises the real producer and its output generation. The control
`ASTRAL_EXPLORERS_FORCE_SCENERY_UPLOADS=1` disables residency while
maintaining identical current code, packed generic upload path and
shader work. Existing `ASTRAL_EXPLORERS_VERIFY_REPLAY` keeps its old
meaning and always uploads scenery; these verification modes are
mutually exclusive.

Using the previous pass4 captured 1440×900 1× MSAA stock output as
baseline, the [paired runner](../scenery_residency_pairs.py) checked
every repeated image, final complete KFR bytes, and actual copy-pass
upload region count/byte savings. Both A (force upload) and B
(residency) use the identical final executable and actual game
callbacks. AB/BA/AB, five serial image-verified captures per process,
first two excluded, nine warm observations/variant/scene. The
[copy-pass interposer](../copy_pass_profile.c) measures host-thread
CPU (and logs wall separately) excluding fence completion or GPU
execution; the acquire-through-submit interval starts after the
Rust callback. The tests were pinned to logical CPU6; another worker
held its heavy build throughout the timing window. Other shared
host work and frequency variation remain possible.

```sh
cc -O2 -shared -fPIC -I"$ASTRAL_DEPS_ROOT/include" \
  benchmarks/spaceplane/hotpaths/copy_pass_profile.c -o target/copy-pass.so -ldl
taskset -c 6 python3 benchmarks/spaceplane/hotpaths/scenery_residency_pairs.py \
  BINARY PRIOR_STOCK_CAPTURE_DIR OUT target/copy-pass.so --case pad --case coast --frames 5
```

[Raw matched observations](capture-copy-pairs.csv.gz).
Nearest-rank thread CPU p50/p95, **microseconds**:

| Stock view | Forced copy pass | Resident copy pass | Forced acquire→submit | Resident acquire→submit |
|---|---:|---:|---:|---:|
| Fixed pad | 1,845.78 / 2,427.91 | 138.96 / 305.04 | 2,270.19 / 3,061.78 | 308.07 / 582.22 |
| Fixed orbital pilot | 1,177.88 / 1,815.23 | 140.21 / 273.38 | 1,593.87 / 2,275.52 | 309.97 / 1,078.75 |

Every warmed pad callback avoids 4,011,552 bytes of literal repeated
scenery upload (4→2 total dynamic upload regions, remaining
248,196 generic bytes); orbital pilot avoids 2,247,264 bytes
(4→3 regions, remaining 278,344 bytes). Median copy CPU reductions
**92.5% and 88.1%**, or about 1.71/1.04 ms saved respectively.
Acquire-to-submit medians also decrease. The first callback always
uploads, including initial model state. These large, matched local
gains concern repeated exact fixed-view outputs, not moving frames
or physical display FPS. This is incremental to the previous packed
upload improvement, not double-counting it.

Per-block copy CPU medians (A→B, µs): pad 1971.62→159.12,
1682.05→138.96, 1845.78→101.16; orbit 1204.04→169.61,
1124.69→136.92, 929.44→140.21. All three blocks agree on a large
fixed-view reduction despite the deliberately small native software
replay/capture sample sizes.

## Actual native correctness and default replay policy

The native capture probe, including the measured forced/resident
A/B, verified each repeated raw image and byte-identical complete
KFR+PNG against the original pass4 one-shot capture. The validation
enabled [pad preflight](actual-pad-preflight.txt), [fixed ascent
snapshot](native-ascent.txt) and [fixed map snapshot](native-map.txt)
each verified three actual 1× MSAA captures with equal complete
KFR/PNG. Their identical repeated simulation snapshots permit
residency; this is not a moving-camera/ascent benchmark (the moving
producer probes above reused none). The candidate's final complete
[native capture hashes](native-capture-sha256.txt) match the baseline
capture bytes.

Default [verified replay](native-replay.txt) of the pad record
still uploaded all four warm dynamic/scenery regions and all 4,259,748
bytes on each repeated frame, and the three images matched the
original PNG. Thus the existing repeated upload stress oracle was not
silently replaced by immutable buffer reuse. Independent
[1×/4× depth/HUD/orientation fixtures](native-fixture.txt), [three
actual 4× orbital captures](native-coast4.txt) with byte-identical
complete KFR and PNG to the prior pass, and three [offscreen native
window smoke submissions](native-window.txt) likewise passed
with no validation errors reported.

This change assumes the live Host retains its own Frame and that
its published scenery arrays are generated by Landscape::draw_system.
The only direct whole-array installation path is KFR replay, which
forces full uploads. A packet with an empty scenery group never
overwrites the native residency state. The updated Rust and C size
and offset assertions check the native tail field (Packet size 616
instead of 608); the Metal mirror is updated without changing its
rendering behavior. Release build, narrow C layout/decision checks
and formatting passed. No full monolithic desktop test run or
physical display/GPU/MSVC/Metal runtime qualification is claimed.

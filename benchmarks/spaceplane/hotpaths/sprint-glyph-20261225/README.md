# Generic HUD glyph packet assembly

Base `7d134d178a5d4d0072a1f4008733628ed7d35daa`.
Linux x86-64 shared VM, release Rust 1.95.0, logical CPU 6 pinned for
matched timings, with other workers on isolated cores. Broad samples
use the actual production `--profile-civilian` callbacks. They are
thread CPU/wall packet times, not GPU timing.

The [initial self-PC samples](initial-symbols.txt) from three isolated
fresh-process runs per case show that terrain and fresh forecasts
remain the largest broad costs. Warm fixed flight views are much
smaller. The generic label-to-atlas-triangle pass is inlined into the
host callback, so these exclusive symbol samples are not sufficient
to quantify it separately. The targeted matched measurement below
uses actual stock label sequences to isolate that work.

The prior host regenerated all six atlas vertices for each non-space
byte of every visible label, even when the label had not changed.
Keep the existing glyph batch and one exact stamp per active label
(position and size bits, font, color, and full text). Unchanged label
ranges stay in place. If an edited label has the same emitted glyph
count, overwrite just its range; if the count changes, truncate at
that label and rebuild the suffix. Removal truncates both active
glyphs and stamps. This preserves order, space advances, fallback
for other bytes, all actual metric arithmetic, and KFR layout.
The atlas metrics are installed only once by the host. There is no
second glyph buffer in the ordinary path, texture/bitmap cache,
native API or draw helper change (the opt-in verifier intentionally
has an independent reference buffer). The extra metadata and string storage is proportional to
visible labels (with ordinary vector high-water capacity).

## Reproduction

Build both release executables at the stated base, then with the
candidate, using the same flags. `--profile-civilian` uses production
callbacks with synthetic constant atlas advance metrics for its CPU
diagnostics, not physical GPU presentation.

```sh
cargo build --release --frozen --features civilian-profile --bin astral-explorers
taskset -c 6 python3 benchmarks/spaceplane/hotpaths/view_pairs.py \
  BEFORE AFTER OUT --order AB --order BA --order AB --order BA --order AB
taskset -c 6 cargo test --release --frozen --bin astral-explorers \
  glyph_layout::tests:: -- --test-threads=1
taskset -c 6 cargo test --release --frozen --features civilian-profile --bin astral-explorers \
  glyph_layout_work -- --ignored --nocapture
```

## Production callbacks, initial five paired blocks

AB/BA/AB/BA/AB order, 30 warmup + 360 retained callbacks per case per
variant per fresh process (1,800 observations each). [Raw samples](callback-pairs.csv.gz)
contain both wall and thread CPU clocks. Nearest-rank CPU p50 / p95,
milliseconds:

| Stock view | A | B |
|---|---:|---:|
| Fixed pad | 0.0656 / 0.1164 | 0.0466 / 0.0736 |
| Fixed orbital pilot | 0.0565 / 0.1008 | 0.0633 / 0.0955 |
| Fixed orbit moving map | 1.5852 / 5.9870 | 1.6067 / 6.0833 |
| Advancing ascent | 5.4664 / 8.3594 | 5.2523 / 8.0307 |
| Advancing ascent map | 1.6933 / 3.6659 | 1.7244 / 3.6547 |

The fixed pad p50 and every block's p95 improve, but baseline timing
varies considerably across fresh runs. The full results are mixed
rather than a general speedup, and subtracting these numbers does not
isolate the glyph cost. Stock ascending endpoints (time, altitude,
fuel) exactly match in all runs: [raw endpoints](ends.txt).

## Isolated actual glyph assembly

The optional `ASTRAL_EXPLORERS_PROFILE_GLYPHS=1` probe (only in the
`civilian-profile` build) runs inside Host::draw after actual label
layout. It independently regenerates the old triangles, times that
and the cache separately, alternates within-frame AB/BA order, and
compares the bits of **all** x/y/u/v/color fields on every frame,
including warmups. It prints the two sampled thread CPU times and
the actual label and vertex counts. Do not use the encompassing
callback time in this mode: it deliberately runs both implementations.

```sh
for b in 0 1 2; do
  for scene in ground-view coast-view map-nav ascent map; do
    ASTRAL_EXPLORERS_PROFILE_GLYPHS=1 taskset -c 6 AFTER \
      --profile-civilian "$scene" >"$b-$scene.log"
  done
done
```

Three fresh-process blocks, 390 actual callbacks per block including
30 warmups; 5,850 exact whole-glyph-array comparisons and 5,400
retained paired timings in [raw data](glyph-pairs.csv.gz).
Nearest-rank local thread CPU p50/p95 in **microseconds**:

| Scene | Actual labels | Glyph vertices | A | B |
|---|---:|---:|---:|---:|
| Fixed pad | 72 | 1,878 | 2.233 / 2.514 | 0.491 / 0.641 |
| Fixed orbital pilot | 95 | 2,700 | 3.084 / 3.355 | 0.561 / 0.731 |
| Moving map | 85 | 2,538–2,544 | 3.465 / 5.398 | 0.962 / 2.784 |
| Ascent | 91 | 2,592–2,616 | 5.258 / 8.733 | 3.355 / 5.708 |
| Advancing ascent map | 89 | 2,550–2,574 | 3.615 / 6.160 | 1.653 / 3.415 |

Every per-block p50 and p95 improves in each workload. Median
absolute savings 1.7–2.5 µs, roughly 36–82% of this isolated work;
this does not establish a general packet speedup or FPS improvement.
The pad's original broad apparent gain is far larger than the
measured glyph saving and cannot be attributed wholly to this patch.

## Narrow exact test and full-suite limitation

```sh
rustc --edition 2024 -O benchmarks/spaceplane/hotpaths/glyph_layout_exact.rs \
  -o target/glyph-layout-exact
taskset -c 6 target/glyph-layout-exact
```

The narrow fixture directly includes `src/glyph_layout.rs`, mirrors
its two small data records, and compares all output words against an
independent pre-cache implementation. It passed 20,000 deterministic
mutation sequences including insertion, removal, reordering, changed
length/spacing/font/color, UTF-8 bytes, size changes and signed zero.
[Recorded result](narrow-test.txt).

The monolithic release desktop test build was canceled after around
ten minutes without a linked artifact or diagnostic during shared
host resource pressure (approximately 1 GiB available of 9.7 GiB RAM,
no swap). The stricter unit and feature-gated ignored stock-sequence regression
sources remain in `src/glyph_layout.rs` for the next combined suite.
They are **not** marked as run here. The optimized narrow test, real
production glyph probe and native comparisons are independent
currently executed checks, not substitutes for an unreported full
desktop suite.

## Independent whole-callback confirmation

After the focused probe and with the final probe-capable executable
(the probe disabled), AB/BA/AB, 1,080 samples per variant.
[Raw rows](confirmation-pairs.csv.gz), nearest-rank CPU p50/p95 (ms):

| Scene | A | B |
|---|---:|---:|
| Fixed pad | 0.0494 / 0.1038 | 0.0469 / 0.0974 |
| Fixed orbital pilot | 0.0549 / 0.1038 | 0.0503 / 0.1034 |
| Moving map | 1.4423 / 5.2243 | 1.4443 / 5.4013 |
| Advancing ascent map | 2.0718 / 4.3491 | 1.6112 / 3.3069 |

Fixed-view confirmation gains are small (2.5–4.6 µs median) and
compatible with the direct glyph saving; the pooled p95s improve
slightly. Other views remain mixed. In particular, the moving-map
confirmation p95 improves two blocks and worsens one large-tail
block. No stable broad regression or general frame-rate improvement
is established, and the very large advancing-map variation cannot
be credited to this glyph-only patch. The hard evidence is the local
exact work reduction.

## Actual desktop capture, replay, and window smoke

Linux SDL offscreen with Mesa 25.0.7 llvmpipe (LLVM 19.1.7), one
software renderer worker. Requested Vulkan validation and 4× MSAA.
Eight independent release `--capture` pairs at 1440×900 (KFR and
PNG whole-file comparisons) are [byte-identical](native-capture-results.txt):
pad, orbital pilot, ascent, hovered map, system overview, bay,
tracking station, and 120% UI scale flight. The candidate probe
was enabled, so each native frame independently compared the
actual native font advances and resulting glyph words against
the old calculation before the packet reached Vulkan.

Representative commands, once with each executable (separate file
paths); candidate can additionally use the probe:

```sh
ASTRAL_EXPLORERS_VULKAN_DEBUG=1 ASTRAL_EXPLORERS_VULKAN_MSAA=4 \
ASTRAL_EXPLORERS_RECORD_FRAME=OUT.kfr \
BINARY --capture OUT.png flight 1 --camera free 1.48
```

Other capture arguments: `pad`, `orbit Vale 1`,
`map 1500 20 38 4 665 277`, `map 1500 --focus-body system`,
`bay`, `tracking`, and `flight 1` with
`ASTRAL_EXPLORERS_UI_SCALE=120`.

The candidate fresh `--replay-frame` of the flight capture with
`ASTRAL_EXPLORERS_VERIFY_REPLAY=2` matched both readbacks and the
original PNG. The [1× and 4× native depth/HUD/orientation fixture](vulkan-fixture.txt)
passed. Three [offscreen native window smoke submissions](vulkan-window.txt)
with the probe enabled completed, exercising successive real font
label batches, and no validation errors were reported. These are
software-rendered smoke checks; no physical GPU, scanout, native
Windows/MSVC or interactive physical-input qualification is claimed.

Finally, release `--mission` output matched byte-for-byte
([completed civilian mission](mission.txt): Lune landed at T+22880.5 s,
16.6% fuel, 1.51 m/s contact speed). No dynamics, control, frame-record
schema, terrain, editor-specific UI or native renderer behavior changed.

The retained desktop test sources (including the feature-gated
ignored benchmark) subsequently **typechecked** with
`cargo check --release --frozen --features civilian-profile --tests --bin astral-explorers`
in 42.56 s. `cargo fmt --check` also passed. This metadata-only check
does not claim to have linked or executed the full desktop suite.

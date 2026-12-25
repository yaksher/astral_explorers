# Flight and map rendering: matched path-hover experiment

Base `fd0367d4d12f4af1aaa951d97fda10d9e189d928` (all prior
performance changes merged). Linux x86-64 shared VM, Rust 1.95.0,
release `civilian-profile` executable, thread CPU clock, logical CPU 6;
timed tests on other logical CPUs were isolated but host activity
and shared cache effects are not eliminated.

The [initial self-PC samples](initial-symbols.txt) and
[moving-map-hover samples](initial-hover-symbols.txt) identify
terrain and fresh forecasts as the main remaining broad CPU costs. In
877 sampled hover PCs, 308 were in landscape visit, 245 terrain
noise, 61 terrain sampling, 52 landscape draw; 11 were in adaptive
map curve subdivision and seven in projection sampling. This sampling
includes startup and is not a speedup measurement.

In unplanned orbital map hover, chart drawing and the UI's nearest
path picker both tessellate the same adaptive curve. The candidate
accumulates the exact nearest projection while tracing the route for
drawing, before stroke clipping or shading. No geometry or pick cache
persists across frames. It preserves the original strict nearest
comparison, chord order, near-plane rule, perspective interpolation,
and future time filter. Planned path, snap, active controls and
unprepared paths retain their original picker. It does not modify
forecasts or the flight simulation.

## Full production callbacks

Extend `--profile-civilian map-hover` from the existing yaw-and-zoom
map-navigation input series by sweeping only the pointer through the
map viewport. Both releases use identical diagnostic changes
(`benchmarks/spaceplane/cpu.rs`); the final frame is encoded outside the
timed loop and its length/CRC checked. The stock ascent variants retain
the previously recorded exact time, altitude and fuel comparisons.
Map-hover and map-nav use one fixed, published stock orbital boundary;
the pilot coast and pad use the corresponding fixed pilot views.

```sh
cargo build --release --frozen --features civilian-profile --bin astral-explorers
# Preserve each release executable separately as BEFORE and AFTER.
taskset -c 6 python3 benchmarks/spaceplane/hotpaths/view_pairs.py \
  BEFORE AFTER OUT --order AB --order BA --order AB --order BA --order AB \
  --case map-hover --case map-nav --case coast-view --case ascent --case map --case ground-view
```

360 warmed callback samples per workload and variant per block, five
interleaved blocks, 1,800 observations per variant/workload. These are
thread CPU **packet generation**, not renderer/GPU/presentation timings.
Nearest-rank p50/p95, milliseconds:

| Workload | A p50/p95 | B p50/p95 |
|---|---:|---:|
| Map hover, moving pointer and view | 1.6938 / 6.4158 | 1.6289 / 6.5084 |
| Map navigation, pointer outside | 1.7125 / 6.7520 | 1.7447 / 6.8204 |
| Fixed pilot coast | 0.0556 / 0.0983 | 0.0604 / 0.1093 |
| Ascent | 5.6931 / 8.3133 | 5.5878 / 7.9869 |
| Moving ascent map | 1.8685 / 3.9146 | 1.8603 / 3.5856 |
| Fixed ground pilot | 0.0621 / 0.0920 | 0.0584 / 0.0882 |

[Raw paired observations](callback-pairs.csv.gz) include wall and thread
CPU clocks; [summary](callback-summary.txt) includes exact ending
metadata. Same fixed/view frame lengths and CRCs and ascent state across
all blocks. These broad results are mixed: map hover median improves
3.8%, p95 worsens 1.4%, and non-hover controls also vary. Coast-view
block medians alternate (two lower, three higher), including one
outlier A/B pair. They do not establish an overall FPS improvement.

## Local matched projection cost

```sh
taskset -c 6 cargo test --release --frozen --bin astral-explorers \
  chart:: -- --test-threads=1
taskset -c 6 cargo test --release --frozen --bin astral-explorers \
  hover_projection_work -- --ignored --nocapture
```

48 chart tests passed, one explicitly ignored timing check run
separately. It times the exact stock orbit coast path at 390 moving
perspectives and pointer positions per block, with real world occlusion.
A performs separate complete draw and pick; B combines them. Identical
input, code build and reused allocation capacity, 30 warmups per block,
AB/BA/AB order, 1,080 retained samples per variant. Every returned
pick's point/time/distance bits and every emitted shape vertex compare
equal. The extra chart regressions likewise compare the fused and
separate path on rotating/nonrotating Lune crossings and wrapped
coast arcs.

[Local samples](hover-path-pairs.csv.gz), thread CPU µs, nearest rank:

| Pair block | A p50/p95 | B p50/p95 |
|---|---:|---:|
| AB | 102.712 / 164.213 | 61.171 / 102.141 |
| BA | 103.493 / 164.123 | 62.182 / 100.950 |
| AB | 102.812 / 150.053 | 61.491 / 94.400 |
| Pooled | 103.083 / 160.507 | 61.661 / 99.858 |

The direct path work is consistently reduced by approximately 40% at
median and 38% at p95, without changing the emitted shape or result.
This focused benchmark excludes other chart drawing, terrain, forecast
generation and native submission. The measured whole callback results
above are mixed; the direct reduction is not a general frame-rate
claim. The pure fixed pilot flight and pad views never call the new
picker.

## Desktop output checks

On this Linux host, Mesa 25.0.7 llvmpipe / LLVM 19.1.7 is a Vulkan
**software CPU renderer**. The 1440×900 release CLI's actual
`--capture` entry point produced seven byte-for-byte KFR and PNG
comparisons with A and B at 4× MSAA. Example:

```sh
ASTRAL_EXPLORERS_VULKAN_DEBUG=1 ASTRAL_EXPLORERS_VULKAN_MSAA=4 \
  ASTRAL_EXPLORERS_RECORD_FRAME=OUT.kfr BINARY --capture OUT.png \
  map 1500 20 38 4 665 277
```

Map hover at (665,277) was inspected and shows the same orange
coast-line ring and `+ NODE` countdown in both builds. This comparison
actually activates path hover, rather than only showing an empty
cursor. Other scenes:

- `map 1 47 38 4 650 360`
- `map 1500 20 38 4 650 360` (no hover ring)
- `map 1500 20 38 4 650 360 --right-click`
- `map 2000 0 0 0.038 650 360 --node 2400 15 0 0 --focus-body lune --rotating-frame`
- `map 1500 --focus-body system`
- `flight 1 --camera free 1.48`

[Byte lengths and SHA-256](capture-results.txt) were taken after
explicit whole-file equality comparisons. A fresh candidate
`--replay-frame` of the coast capture with
`ASTRAL_EXPLORERS_VERIFY_REPLAY=2` matched both readbacks and original
PNG. `tools/test_vulkan.py AFTER --fixture-only` passed repeat
depth/HUD/orientation checks at both 1× and 4× MSAA; validation was
requested and no validation errors reported. No physical GPU,
display, MSVC or interactive physical input was qualified.

The focused improvement removes one adaptive draw traversal in the
eligible UI case; terrain, flight forecasts, physics, shader pipelines,
native submission and KFR layout are unchanged. Further work on
terrain or prediction caching requires separate measurements and
correctness criteria rather than extrapolating this result.

The release `--mission` output also matches byte-for-byte. The
[recorded completed civilian mission](mission.txt) lands at T+22883.4 s
with 16.7% fuel, 1.51 m/s contact speed. No solver or flight behavior
was altered.

### Independent callback confirmation

After the native and mission checks, the committed `view_pairs.py`
runner was exercised on the same release binaries, AB then BA, 720
samples/variant/workload. [Raw confirmation rows](confirmation-pairs.csv.gz)
match all final length/CRC checks. Thread CPU p50/p95 (ms):

| Workload | A p50/p95 | B p50/p95 |
|---|---:|---:|
| Map hover | 1.6975 / 6.3665 | 1.7030 / 6.3305 |
| Map navigation | 1.6658 / 7.1424 | 1.6038 / 6.4081 |
| Fixed pilot coast | 0.0781 / 0.1084 | 0.0778 / 0.1058 |

No consistent broad regression is apparent in these controls; neither
set establishes a meaningful end-to-end hover speedup.

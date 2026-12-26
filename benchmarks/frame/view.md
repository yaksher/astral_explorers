# VIEW with launch and orbit cameras

The [fixture](../../examples/view_workload.rs) starts with an ordinary
full-panel KFR. It measures the [flight frustum](../../src/visibility.rs)
on a fixed population, then writes the retained draws to a replayable
frame. Culling and rendering have separate clocks.

## Reproduce the matrix

Run on macOS with Metal. Use a fresh output directory. The fixture
creates new files and refuses to replace existing cases.

```sh
export RUSTC_WRAPPER=
cargo test --frozen --bin astral-explorers visibility_tests
cargo test --frozen --example view_workload
cargo build --frozen --release --bin astral-explorers --example view_workload
bin=target/release/astral-explorers
d=target/view
mkdir -p "$d/base"
ASTRAL_EXPLORERS_PANEL=1 ASTRAL_EXPLORERS_RECORD_FRAME="$d/launch.kfr" \
  "$bin" --capture "$d/launch.png" flight 45
ASTRAL_EXPLORERS_PANEL=1 ASTRAL_EXPLORERS_RECORD_FRAME="$d/orbit.kfr" \
  "$bin" --capture "$d/orbit.png" orbit Earth 0 --camera free 1.48
for name in launch orbit; do
  target/release/examples/view_workload "$d/$name.kfr" "$d/matrix" >"$d/$name.csv" || exit 1
done
for f in "$d"/matrix/*.kfr "$d"/launch.kfr "$d"/orbit.kfr; do
  name=$(basename "$f" .kfr)
  MTL_DEBUG_LAYER=1 ASTRAL_EXPLORERS_VERIFY_REPLAY=2 \
    "$bin" --replay-frame "$f" "$d/base/$name.png" || exit 1
done
cmp "$d/launch.png" "$d/base/launch.png"
cmp "$d/orbit.png" "$d/base/orbit.png"
clang -fobjc-arc -O2 -framework Foundation -framework CoreGraphics -framework ImageIO \
  benchmarks/frame/view_pixels.m -o "$d/view-pixels"
"$d/view-pixels" "$d/base"
```

Use the [paired driver](README.md#paired-frame-replays) with
`--replay target/view/matrix/launch-65536-95.kfr`, for example,
to measure rendering of a retained list. Both builds must accept
the same KFR version. Regenerate frames after a format change.

## Population and timing

Each candidate has one position and bounding radius in camera-relative
metres. Use the captured axes, principal point and focal length. The
camera uses the UI-scaled canvas from scene slots 0 and 1. In these
captures it was about 1608 × 1039 units inside a 1728 × 1117 point
window. Generating the grid in window points would put the right and
bottom cells beyond the projected edges.
The population is a grid in projection, at depths from 2 to 4.5 m.
One flat-shaded octahedron supplies all 24-index draws. A permutation
with multiplier `0x9e3779b1` and offset 23 interleaves the requested
number of visible objects with misses on all four edges, behind the
camera and below the size threshold. Round the target to the nearest
whole instance. Check the exact retained IDs in original order. The
visibility fraction counts frustum survivors before depth or UI occlusion.

The timed section selects IDs into a reused vector. Discard 30 passes,
then report nearest-rank percentiles for 120 more passes in microseconds,
using both thread CPU and elapsed time. The CPU clock includes reading
the wall clock. Generation, pose assembly, scene extraction, file I/O
and rendering are outside this interval. After selection, append the
draw records, validate the encoded frame and check all fields after
decoding it. The CSV checksum is the KFR trailer.

## Full-panel run

The [launch](view-launch.csv) and [orbit](view-orbit.csv) results use
KFR v25 from `7fad51c1` with the fixture and the canvas correction,
Rust 1.95.0 release, Apple
M3 Max and macOS 27.2.1. The original captures had no secondary draws.
All twelve frames retained the prescribed IDs. At 95% in the larger
population, median CPU time was 168 µs for both views.
Launch CPU p95 was 218 µs. Other jobs shared the machine. These short
runs check the workload.

Metal API validation reported two identical 3456 × 2234 readbacks at
4× MSAA for each populated and original frame. The originals also
matched their captures byte for byte. The [pixel check](view_pixels.m)
compares decoded RGBA values against each unpopulated view.

| Candidates | Visibility | Retained | Changed pixels, launch | Changed pixels, orbit |
|---:|---:|---:|---:|---:|
| 2,048 | 1% | 20 | 388 | 364 |
| 2,048 | 50% | 1,024 | 17,808 | 17,629 |
| 2,048 | 95% | 1,946 | 33,744 | 33,173 |
| 65,536 | 1% | 655 | 11,317 | 11,093 |
| 65,536 | 50% | 32,768 | 572,203 | 559,422 |
| 65,536 | 95% | 62,259 | 1,087,192 | 1,062,192 |

The camera test reverses the view and restores it without replacing the
population or output buffer. The full [VIEW gate](../../design/validation.md#frame-budget)
still needs live camera cuts with terrain streaming, competing compute
and an active FLEET simulation. A frozen replay cannot measure those costs.

## Rigid Metal draws

The [Metal host](../../native/host.m) combines consecutive draws of
the same index range while each hull has zero private pose records.
The 92 scene floats and at most 77 transforms of 12 floats fit in
4,064 bytes. The [vertex shader](../../native/pipeline.metal) reads
these transforms at instance IDs 14 and up. The main ship uses zero,
and stage hover uses 1–13. A private pose block or changed index range
ends a run. Both the shadow pass and camera keep the original order.
The KFR and the Vulkan host use the original individual draws.

Build two release executables with the same KFR layout. Set `BEFORE`
and `AFTER` to those paths and use the [matrix above](#reproduce-the-matrix).

```sh
MTL_DEBUG_LAYER=1 python3 -B tools/test_rigid_draws.py "$AFTER" --reference "$BEFORE"
MTL_DEBUG_LAYER=1 python3 -B tools/test_craft_shadows.py "$AFTER"
MTL_DEBUG_LAYER=1 python3 -B tools/test_emitter_light.py "$AFTER"
set --
for f in target/view/matrix/*.kfr; do set -- "$@" --replay "$f"; done
python3 -B benchmarks/frame/compare.py pairs.csv.gz --compare "$BEFORE" "$AFTER" \
  "$@" --pairs 30 --frames 360 --seed 481 --cpu
python3 -B benchmarks/frame/compare.py benchmarks/frame/metal-rigid-25.csv.gz
python3 -B benchmarks/frame/compare.py orbit.csv.gz --compare "$BEFORE" "$AFTER" \
  --replay target/view/matrix/orbit-2048-50.kfr --pairs 60 --frames 360 --seed 482 --cpu
python3 -B benchmarks/frame/compare.py benchmarks/frame/metal-rigid-orbit-25.csv.gz
```

The [additional fixture](../../tools/test_rigid_draws.py) compares
shared ranges with alternating copies that force individual draws.
It varies axes, scale, color, count, and private member motion over
runs of 1–155 hulls. Both paths and the reference returned identical
512 × 512 BGRA images. Removing the hulls changed 48,860 pixels,
disabling shadows changed 36,805, straightening the members changed
2,203 and turning off stage hover changed 26,892. Shadows were
disabled in both original full-panel cameras.

The [full-panel series](metal-rigid-25.csv.gz) compares the release
game from `b00bea12` with the same game plus the two native changes.
The scaled input generator came from `d3d79fb5`. The M3 Max used
macOS 27.2.1 (26B131), 36 GiB, Rust 1.95.0, thermal state 1, low
power off, 3456 × 2234 color and depth and 4× MSAA. Other CPU jobs
shared the machine. Each build ran 30 fresh processes per case,
each discarding 30 frames before measuring 360 (10,800 warm frames
per case). Order was balanced by case and shuffled across cases.
All 360 pairs matched the final PNG and per-frame patch counts.
The clock covers callback through GPU completion with a single frame
in flight. The [paired report](README.md#paired-frame-replays) uses
nearest ranks and 10,000 whole-pair resamples with seed 733.

| View | Candidates | Visible | Pooled p95, ms | Paired p95 change [95% interval] | Paired p99 change [95% interval] |
|---|---:|---:|---:|---:|---:|
| Launch | 2,048 | 1% | 6.786 → 7.065 | +0.21% [−0.76, +0.70] | +0.11% [−5.62, +2.89] |
| Launch | 2,048 | 50% | 6.832 → 6.601 | −2.48% [−3.11, −1.99] | −1.05% [−2.68, +0.85] |
| Launch | 2,048 | 95% | 7.399 → 6.861 | −4.25% [−4.91, −2.47] | −3.97% [−9.59, −1.87] |
| Launch | 65,536 | 1% | 7.173 → 6.739 | −3.06% [−4.69, −1.03] | −4.11% [−7.73, +0.23] |
| Launch | 65,536 | 50% | 15.808 → 7.978 | −45.80% [−49.58, −37.46] | −46.32% [−51.36, −37.36] |
| Launch | 65,536 | 95% | 31.821 → 9.135 | −59.61% [−63.94, −49.67] | −57.18% [−70.38, −44.98] |
| Orbit | 2,048 | 1% | 3.091 → 2.959 | −0.51% [−3.73, +0.34] | −4.54% [−11.46, +0.17] |
| Orbit | 2,048 | 50% | 3.317 → 3.049 | −3.67% [−6.34, −1.28] | −3.93% [−6.55, +9.20] |
| Orbit | 2,048 | 95% | 4.323 → 2.998 | −16.86% [−33.37, −8.28] | −24.69% [−38.66, −6.03] |
| Orbit | 65,536 | 1% | 3.691 → 3.198 | −2.66% [−4.83, −0.46] | −2.17% [−9.35, +1.58] |
| Orbit | 65,536 | 50% | 15.911 → 4.551 | −73.59% [−75.99, −69.74] | −72.84% [−76.36, −66.77] |
| Orbit | 65,536 | 95% | 26.275 → 5.238 | −76.99% [−78.88, −73.46] | −76.38% [−80.16, −73.92] |

The 2,048-candidate half-visible orbit case had an upper p99 bound
above +5%. A [separate 60-pair run](metal-rigid-orbit-25.csv.gz)
with seed 482 matched every image and patch count. Pooled p95 moved
from 4.210 to 3.608 ms. Paired p95 changed −8.05% [−10.87, −5.12]
and p99 changed −1.68% [−11.08, +4.26]. These intervals describe
individual cases and the second run was selected after the first.

The largest dense cases submitted 62,259 identical-range hulls in 809
draws. Paired submission CPU p95 fell 90.26% in launch and 91.15%
in orbit. The large changes require repeated geometry. The 20-draw
cases showed little change. These replays exclude frame generation,
display cadence and live simulation.

## Repeated secondary hulls

[The hull workload](../../src/hull_workload.rs) starts with one pilot
and 10 or 1,000 single-tank render proxies, half ahead of the camera.
It reverses the view every four frames and removes or returns the last
tank every eight. It times model updates, culling, pose construction
and draw extraction, including all rebuilds. Proxies already exist at
the start of the clock. Simulation, submission and GPU work are separate.

```sh
cargo test --frozen --bin astral-explorers repeated_hulls
cargo test --frozen --release --bin astral-explorers retained_hull_workload -- --ignored --nocapture
python3 -B benchmarks/frame/hull_pairs.py "$BEFORE" "$AFTER" pairs.csv.gz
python3 -B benchmarks/frame/hull_pairs.py benchmarks/frame/hulls-25.csv.gz
```

Set `BEFORE` and `AFTER` to the two release **test executables** printed
by Cargo. The [recorded series](hulls-25.csv.gz) used `d3d79fb5` with
this fixture on both sides and the shared-geometry change on the second.
Both builds contained the same in-progress Metal batching code. The
fixture makes no graphics calls. Run on an M3 Max, macOS 27.2.1, Rust
1.95.0, with other jobs including the Metal replay running concurrently.

The [driver](hull_pairs.py) balances 30 process pairs with seed 235000.
Discard the first 16 of 368 frames per population, leaving 10,560 warm
frames per side, including 1,320 rebuilds. Pooled percentiles use nearest
ranks. Paired changes are medians of the within-pair changes at the stated
percentile. The 95% intervals resample whole pairs 10,000 times with
seed 733. A zero denominator leaves the relative fields blank.

| Tanks | Clock | Pooled p95, ms | Paired p95 change [95% interval] | Paired p99 change [95% interval] |
|---:|---|---:|---:|---:|
| 10 | CPU | 0.384 → 0.292 | −36.51% [−40.99, −36.19] | −34.80% [−39.24, −30.10] |
| 10 | Wall | 0.384 → 0.292 | −36.53% [−41.02, −36.22] | −34.90% [−38.69, −29.65] |
| 1,000 | CPU | 18.639 → 0.344 | −98.06% [−98.16, −97.96] | −98.09% [−98.33, −97.86] |
| 1,000 | Wall | 21.893 → 0.358 | −98.39% [−98.67, −98.18] | −98.45% [−99.12, −98.26] |

At 1,000 tanks the peak vertex and index payload fell from 110,883,624
to 1,553,064 bytes, counting 40 bytes per vertex and four per index.
This excludes capacity, textures and driver allocations. The driver
also splits frames with and without rebuilds. Between rebuilds CPU p95
fell 42.24% [31.70, 54.11] at 1,000 tanks. At ten tanks the comparable
change was inconclusive at +3.04% [−11.26, +11.31] around 2 µs.

## Live companion hulls

Use the same cameras and roster changes as in the retained-hull test,
this time with each companion in a real `Flight`. The fixture adds or
removes ships and positions them before starting the clock. It measures
the full `Model::flight` and `draw_hulls` calls, including extraction
of the other ships. Simulation, GPU submission and display are separate.

```sh
cargo test --frozen --bin astral-explorers live_peer_translation
cargo test --frozen --release --bin astral-explorers live_hull_workload -- --ignored --nocapture
python3 -B -m unittest discover -s benchmarks/frame -p test_hull_pairs.py
python3 -B benchmarks/frame/hull_pairs.py --live "$BEFORE" "$AFTER" live.csv.gz
python3 -B benchmarks/frame/hull_pairs.py benchmarks/frame/live-hulls-25.csv.gz
```

The [live series](live-hulls-25.csv.gz) used the same release test
method, machine, seeds and sample counts as the retained series. Both
executables included the workload and Metal draw changes on `102a44f9`.
The first rebuilt every private drawing from `passive_image`. The
second kept the previous drawing for a matching rigid, single-part
ship when only its position, velocity, clock or reference body changed.
The heat, orientation, mass, center of mass and geometry checks are
inside the timed interval. Every pair agreed on draws, rebuilds and
mesh sizes. The largest mesh had 30,487 vertices and 88,464 indices.

| Ships | Clock | Pooled p95, ms | Paired p95 change [95% interval] | Paired p99 change [95% interval] |
|---:|---|---:|---:|---:|
| 10 | CPU | 0.191 → 0.183 | −5.01% [−6.06, −3.39] | −4.47% [−10.20, +1.00] |
| 10 | Wall | 0.191 → 0.183 | −5.21% [−5.99, −3.11] | −11.65% [−22.67, −2.43] |
| 1,000 | CPU | 3.473 → 0.721 | −81.55% [−87.49, −74.40] | −72.91% [−77.33, −68.28] |
| 1,000 | Wall | 33.609 → 1.017 | −96.15% [−98.07, −95.40] | −86.46% [−94.22, −78.21] |

Other builds and replay jobs shared the machine, especially during
this run. The large gap between CPU and wall time at 1,000 ships makes
CPU the more useful comparison here. At that population CPU p95 fell
78.23% on rebuild frames and 84.28% between rebuilds. Rotating,
articulated and multi-part companions still take the full extraction
path. The benchmark holds the fleet still between roster changes.

# Generic editor UI primitive CPU pass

**Done** · Profile exact UI drawing primitives after the sixth-pass
parked-scene change. No simulation, craft or native packet changes.

Base `cdd121cff49109de0ac8c68147b5f662e6343285`.

## Profile and selected path

The sixth-pass large-editor profile in
[editor-static/profile-summary.txt](../editor-static/profile-summary.txt)
continued to sample `Canvas::quad` (36.42% exclusive sampled CPU in the
large mass-marker case, including cold setup); generic static primitive
emission therefore warranted another look. Prior exact ring-direction
reuse did not avoid the complete per-segment line/quad transform.

A narrow exploratory standalone probe of the existing primitive source
(with stub frame storage, 64 sets of mixed controls/rings/ellipses,
60 static and four moving, plus occasional transformed draws over
2,500 iterations) compared identity-transform arithmetic, bulk ellipse
fans and exact geometry retention. Three repeated process timings favored
retention: median 99.08 ms baseline, 87.05 ms identity quad, 83.96 ms bulk
fan, 67.52 ms retained shapes. The exploratory cache preceded the exact
reserve bound below; the narrow timings are not actual editor callback
or presentation measurements. A separate extracted primitive oracle
checked 768 distinct geometry/scale/color/transform keys and repeated
emission against fresh bit patterns.

The candidate opts in only the normal workbench UI, with one bounded
per-thread set of 256 direct-mapped entries. Ellipses and rings up to
radius 25 reuse complete ordered output vertices only on exact matching
of all eleven key words: primitive kind, four geometry values, color,
four transform values and scale. Collisions run the original primitive
and replace the slot. Each ellipse emits exactly 72 vertices; cached
rings emit up to 378, so retained output is bounded to 96,768 vertices
(about 1.16 MB plus fixed metadata). Slots reuse storage; no unbounded
history, no changes to line arithmetic, tessellation, triangle order,
packet format, inputs or layout. Flight and special assembly previews
retain the original path.

## Reproduction

The sixth-pass exact release test binary already includes
`civilian_editor_ui_frames` from the earlier
[generic UI diagnostic](../editor-ui/README.md). Compare that identical
ordinary release callback in fresh alternating process pairs:

```sh
cargo test --release --locked --no-run --bin astral-explorers
taskset -c 3 <test-binary> civilian_editor_ui_frames --ignored --nocapture --test-threads=1
python3 benchmarks/editor-ui/compare.py base1.log opt1.log base2.log opt2.log base3.log opt3.log --raw samples.csv.gz --ends end-states.csv
```

Six scenarios: stock VAB, stock hangar, 48-stage scroll, 514-member
mass-marker view, 98+96 parked assembly and filtered catalogue. 24 warm,
360 measured frames, current-thread CPU and wall records. Every scene,
UI vertex and text bit/draw record and revision contributes to the
same existing digest; the craft must remain unchanged. No GPU submission
or presentation in these measured intervals.

## Paired release results

Linux x86-64, Rust 1.95 ordinary optimized release test binary, 120%
UI scale, 1340×850 logical viewport and CPU 3 pinned, without concurrent
heavy builds/timings. Five fresh alternating process pairs; all six
workloads matched exact digest, work count and frame count in every pair.
Current-thread CPU, median of run medians and nearest-rank p95s, µs:

| Scenario | Baseline p50 / p95 | Candidate p50 / p95 | Median speedup |
|---|---:|---:|---:|
| Stock VAB | 39.92 / 63.58 | 40.85 / 69.37 | 0.98× |
| Stock hangar | 31.09 / 80.51 | 26.84 / 42.47 | 1.16× |
| Stage rack scroll | 42.81 / 94.61 | 37.87 / 58.85 | 1.13× |
| Mass marker | 87.94 / 137.29 | 84.09 / 124.80 | 1.05× |
| Parked assembly | 39.26 / 56.88 | 36.22 / 50.40 | 1.08× |
| Filtered catalogue | 35.55 / 51.36 | 31.79 / 47.11 | 1.12× |

The stock VAB was noisy in the six-case runs. To check the potential
regression, ten additional fresh stock-only process pairs reversed
execution order on alternating pairs. The exact work/digest still
matched in all 20 processes; median p50/p95 40.47/74.68 to 36.89/72.00 µs
(1.10× median, 8 of 10 paired medians improved; two noisy pairs did not).
These additional controls support a small stock gain rather than a
reliable regression. [Stock controls](stock-controls.csv).

Three further fresh pairs of the sixth-pass
[`civilian_static_assembly_frames` diagnostic](../editor-static/README.md)
matched all eight complete callback and final hull digests. This adds
busy large layouts and moving-camera controls without redesigning them:

| Scenario | Baseline p50 / p95 µs | Candidate p50 / p95 µs |
|---|---:|---:|
| Stock VAB | 40.11 / 74.44 | 36.18 / 52.26 |
| Stock hangar | 30.02 / 56.77 | 26.74 / 41.23 |
| Small parked | 29.81 / 54.21 | 26.67 / 39.79 |
| Large parked stack | 103.90 / 150.81 | 106.67 / 138.17 |
| Same stack, camera orbit | 84.61 / 157.74 | 81.09 / 145.75 |
| Many separate pieces | 40.40 / 66.92 | 37.48 / 61.59 |
| Braced parked | 51.28 / 78.36 | 50.97 / 97.56 |
| Very large mass marker | 145.13 / 191.83 | 146.06 / 236.68 |

The larger assembly controls remain essentially neutral/noisy; the
measured saving is a few microseconds of common UI work, not a general
assembly complexity or frame-rate improvement. No improved tail claim is
made for noisy large views.

[Primary raw timings](samples.csv.gz) · [primary end states](end-states.csv)
· [static raw timings](static-samples.csv.gz) · [static exact end states](static-ends.csv).

All three release primitive regression tests passed, including fresh
vertex bit comparison through 768 changing/collision keys, repeated
hits, signed zeros and uncached large rings. A test also replaces the
fresh generator with a panic-on-call closure after warming an exact key,
verifying the original result is actually reused.

The full release desktop suite reported 344 passed, 25 ignored, one
baseline-reproduced failure (`countdowns_use_reachable_events_and_recompute_during_ascent`,
`trajectory.rs:485`, missing `LUNE ENTRY`). The sixth-pass baseline
already reported exactly that failure; no trajectory test or physics
behavior changed.

Native production CLI (`cargo build --release --locked --features
civilian-profile --bin astral-explorers`), Linux SDL offscreen/software
Vulkan at 120% UI scale: stock VAB, hangar, struts and welds captures
matched the exact sixth-pass KFR and PNG bytes. Each candidate KFR
replayed in a fresh candidate process to the same PNG. The existing
`civilian_parked_native_capture` diagnostic warms the actual native
callback before capturing a braced parked craft; its complete 43 MiB
KFR and PNG also matched sixth-pass bytes, and fresh production replay
matched. [Capture hashes](native-sha256.txt).

No discrete GPU, physical display/input, macOS or Windows timing or
qualification is claimed.

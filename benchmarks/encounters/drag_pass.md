# Two tanks braking in air

The [encounter fixture](../../src/drag_pass.rs) measures first load
against independent steps without contact. See [the flight checks](../../tracker/11.md#close-passes-under-drag-11-s2)
for the arrival, impulse and replay results.

## Cost of resolving the reversal

[Raw samples](drag_pass.csv.gz) cover 80 pairs of release processes
on an Apple M3 Max, arm64 macOS 27.2.1, Rust 1.95.0. In each process,
run the middle pass at five speeds, first 4 µm inside the grazing
clearance, then 4 µm outside. Warm up once and time 101 fresh advances
of one 60 Hz tick per case. The timer reads thread CPU time around
`step_to`, excluding setup, cloning and the reference trajectory.
The runner checks the work counts, first load and final velocity
change for every sample against that build's own result.

The columns show medians of process p95s in microseconds. Percentage
changes are medians of paired ratios. Each block of four pairs runs
twice in each order. The 95% intervals resample whole blocks 10,000
times. The archive also contains the samples for p99.

| Speed in air | Case | Trials before → after | Before (µs) | After (µs) | Paired change [95% interval] |
|---:|---|---:|---:|---:|---:|
| 100 m/s | Hit | 2 → 2 | 20.63 | 21.42 | +3.03% [+2.13, +5.00] |
| 100 m/s | Miss | 1 → 1 | 5.46 | 5.46 | +1.17% [−1.51, +2.31] |
| 300 m/s | Hit | 2 → 2 | 18.79 | 20.71 | +11.20% [+10.16, +12.36] |
| 300 m/s | Miss | 1 → 1 | 5.63 | 5.79 | +2.26% [+1.08, +3.14] |
| 500 m/s | Hit | 2 → 2 | 19.00 | 21.42 | +13.49% [+11.05, +14.84] |
| 500 m/s | Miss | 2 → 1 | 18.69 | 6.17 | −66.99% [−67.43, −66.51] |
| 1,000 m/s | Hit | 2 → 4 | 18.92 | 28.75 | +50.96% [+49.57, +53.17] |
| 1,000 m/s | Miss | 2 → 4 | 18.83 | 18.94 | +0.55% [−0.22, +1.97] |
| 1,800 m/s | Hit | 2 → 5 | 18.71 | 33.52 | +79.47% [+77.95, +81.64] |
| 1,800 m/s | Miss | 2 → 5 | 18.94 | 23.04 | +22.31% [+20.17, +23.76] |

The speed column is the lead vehicle's speed through the air. A miss at
500, 1,000 or 1,800 m/s used to trigger a response. Avoiding that
response saves work at 500 m/s. The faster passes need extra flight
steps to resolve the turn. At 1,800 m/s the hit costs another 14.8 µs
and the miss another 4.1 µs. These are costs per close encounter.

As a control, repeat [the seven tilted caps](tilted_caps.md) in vacuum.
In 48 pairs all physical outputs agreed. The paired changes at p95
ranged from −2.25% to +2.05%, with all intervals spanning zero.
The widest p99 upper limit reached +10.35%, so this check does not
rule out small regressions.

## Reproduce

Use two worktrees. Start the control at `d580435f` and bring over only
the test module and its three declaration lines in `src/intercraft.rs`.
Build the candidate on the same revision with the [sweep](../../src/intercraft.rs)
and [curved path](../../src/swing.rs) changes as well. In each tree run

```sh
RUSTC_WRAPPER= CARGO_INCREMENTAL=0 cargo test --frozen --release \
    --no-default-features --lib --no-run
```

Use the printed library test executable paths as `BEFORE` and `AFTER`.
On macOS, collect a fresh archive, or read the stored data on any host.

```sh
python3 -B benchmarks/encounters/drag_pass.py target/new-passes.csv.gz \
    --pairs 80 --collect "$BEFORE" "$AFTER"
python3 -B benchmarks/encounters/drag_pass.py benchmarks/encounters/drag_pass.csv.gz --pairs 80
python3 -B benchmarks/encounters/tilted_caps.py target/new-tilts.csv.gz \
    --pairs 48 --collect "$BEFORE" "$AFTER"
python3 -B benchmarks/encounters/test_drag_pass.py
```

## Oblique approaches

A tank sliding across another tank's face can start to recede from
its centre before either rim touches. When the relative velocity has a large
transverse component, check for a reversal along either stack axis.
For that extra check require a gap between the projected hulls and
enough axial travel to close it in a control tick. The gap test
selects the motion model. Every candidate still needs a sweep or a
clearance bound.

[Sliding measurements](oblique.csv.gz) use the same host, clock and
paired bootstrap as above. Run 120 pairs of processes on the middle
clearance case for each speed, crossing the cap at 1 to 30 m/s.
For the ten rows this gives 242,400 timed calls. Report the median
within-process p95 for each build and the median percentage change
within pairs. A ratio of the two time columns may differ from that
paired change. Background builds shared the host. Compare adjacent
builds within a run.

| Air speed (m/s) | Cross speed (m/s) | Case | Trials | CPU p95 before → after (µs) | Paired p95 change [95% interval] | Paired p99 change |
|---:|---:|---|---:|---:|---:|---:|
| 100 | 1 | Hit | 2 → 2 | 29.96 → 32.79 | +7.38% [+4.45, +10.18] | +2.62% |
| 100 | 1 | Miss | 1 → 1 | 7.15 → 7.21 | +2.17% [−0.24, +4.22] | +5.53% |
| 300 | 4 | Hit | 2 → 2 | 25.77 → 31.54 | +11.31% [+7.45, +12.62] | +5.95% |
| 300 | 4 | Miss | 1 → 1 | 7.25 → 7.48 | +3.89% [+2.49, +5.77] | +3.74% |
| 500 | 8 | Hit | 2 → 2 | 30.73 → 31.63 | +14.07% [+12.64, +16.14] | +15.43% |
| 500 | 8 | Miss | 2 → 1 | 29.65 → 8.15 | −73.19% [−74.81, −72.59] | −74.48% |
| 1,000 | 16 | Hit | 2 → 4 | 30.54 → 44.13 | +44.27% [+40.83, +47.95] | +46.07% |
| 1,000 | 16 | Miss | 2 → 4 | 29.90 → 23.46 | −18.94% [−20.46, −17.87] | −19.04% |
| 1,800 | 30 | Hit | 2 → 5 | 29.21 → 51.75 | +69.34% [+65.54, +73.42] | +75.23% |
| 1,800 | 30 | Miss | 2 → 5 | 28.98 → 30.42 | −3.25% [−4.60, −0.70] | −2.93% |

In the last three misses the old solver applied an impulse. The hit
at 1,800 m/s used to arrive about 612 µs early. Resolving that hit
required three more trials and added 22.54 µs at p95. The
300 m/s miss took 3.89% longer even with the same trial count.
[Independent checks](../../tracker/11.md#sliding-across-a-tank-cap-11-s3)
also cover other times of closest approach and tilted faces.

### Controls

On [240 axial pairs](oblique_axial.csv.gz) the two builds matched
every physical output. All ten p95 intervals included zero, with
estimates from −1.20% to +0.99%. The largest upper bound was
+3.19% at p95 and +5.48% at p99. The 300 m/s hit showed a +6.50%
p99 change in an earlier 80-pair run before adding the gap check.
Here the estimate was −0.12% [−3.04, +4.39].

[64 vacuum pairs](oblique_vacuum.csv.gz) matched all physical results
for the [seven tilted caps](tilted_caps.md). The centred case showed
a +3.07% p95 change [+0.12, +10.50]. A [160-pair repeat](oblique_repeat.csv.gz)
gave −0.16% [−4.02, +3.54] there. All seven repeat p95 intervals
included zero. At 400 mm, p99 rose 2.61% [+0.05, +5.48]. The
measurements still allow small regressions on unrelated approaches.

### Reproducing the sliding passes

Use two trees at `c3f68867` and copy this revision's `src/drag_pass.rs`
into both. For the candidate also apply the change to `BodySweep::drag_reversal`
and its call site in `src/intercraft.rs`. Both drivers use the same
timed function. Build the library test programs as above. The new
regression tests for sliding are expected to fail on the control.
Run the following from the tree with the new reader.

```sh
python3 -B benchmarks/encounters/drag_pass.py target/slides.csv.gz --oblique --pairs 120 --collect "$BEFORE" "$AFTER"
python3 -B benchmarks/encounters/drag_pass.py target/axial.csv.gz --pairs 240 --collect "$BEFORE" "$AFTER"
python3 -B benchmarks/encounters/tilted_caps.py target/vacuum.csv.gz --pairs 64 --collect "$BEFORE" "$AFTER"
python3 -B benchmarks/encounters/drag_pass.py benchmarks/encounters/oblique.csv.gz --oblique --pairs 120
python3 -B benchmarks/encounters/drag_pass.py benchmarks/encounters/oblique_axial.csv.gz --pairs 240
python3 -B benchmarks/encounters/tilted_caps.py benchmarks/encounters/oblique_vacuum.csv.gz --pairs 64
python3 -B benchmarks/encounters/tilted_caps.py benchmarks/encounters/oblique_repeat.csv.gz --pairs 160
python3 -B benchmarks/encounters/test_drag_pass.py
```

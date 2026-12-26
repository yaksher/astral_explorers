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

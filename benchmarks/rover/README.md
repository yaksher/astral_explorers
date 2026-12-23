# Paired rover physics

Run the [mixed controls](../../examples/rover_stress.rs) with a fixed seed,
two rovers and six 30 s courses. Each timed tick includes both commands, all
solver trials and retries, accepted movement, damage and extraction of both
instrument views. Rendering, the worker queue, checkpointing and disk access
are outside the timer. The 5 ms count highlights the tail. This workload
alone cannot establish the [whole frame budget](../../design/validation.md).

Build the baseline and candidate in separate directories with the **same**
example source. For the first baseline at `0bb75d5`, copy this revision's
`examples/rover_stress.rs` into that checkout to add trace output.
Do the following in each checkout with Rust and Cargo 1.95.0.

```sh
RUSTC_WRAPPER= cargo build --frozen --release --example rover_stress
target/release/examples/rover_stress 6 pair
```

Run the state comparison separately. The first command requires a new
file. Each entry is a little-endian 32-bit length followed by the entire
[track checkpoint](../../src/road_checkpoint.rs) after that control tick.
Compare on the same target with the same format versions. No state or
reference answers come from the candidate when recording the baseline.

```sh
set -o pipefail
"$BASE/target/release/examples/rover_stress" 6 pair --trace baseline.ktr
target/release/examples/rover_stress 6 pair --trace - | cmp baseline.ktr -
```

## M3 Max, 14 CPU cores, 36 GiB, macOS 27.2.1, arm64

Observed microseconds per tick for a release run. All 10,800 KTR v1
records matched byte for byte (165,787,840 bytes). Course 3, tick 377
(zero based) had the longest tick in each run. It spans 28 groups of
impacts and many short substeps. Peak tire intrusion was 0.02230 mm.

| Solver | Median | p95 | p99 | Maximum | Over 5 ms |
|---|---:|---:|---:|---:|---:|
| General projection, `0bb75d5` | 278.71 | 1400.12 | 3640.92 | 13848.67 | 39 |
| Rigid guide projection | 230.08 | 1081.75 | 2621.21 | 10857 | 12 |
| Shared shapes and separation bounds | 181.08 | 873.58 | 2159.92 | 9036.08 | 5 |

The guide already models motors and steering with independent joints.
There are no implicit shell modes or prescribed surface velocities to
update during contact projection. Fixed supports still contribute their
velocity at the contact point. The contact order, iteration cap, impact
search and friction law are unchanged.

The shape cache shares repeated local geometry on the same member.
Every accepted pose refreshes the oriented geometry. For each trial the
solver compares axis separation with the maximum distance the shapes
can cover under the projected mean translation and spin, including
offsets from their mass centers. All uncertain pairs still run the full
cast. The equivalent `6 solo` comparison also matched all 10,800 records.

A longer `24 pair` check found an existing failure at course 23, tick 314.
With or without the bounds a mounted tire penetrated the floor by
0.2437404 mm, exceeding the 0.2 mm limit.

## Loaded suspension stops

The [checkpoint at tick 304](course23-304.ktr) starts just before the
wheel reaches its stop. Load it and run through tick 332 with
`cargo test --frozen --lib paired_squeeze -- --nocapture`.
Repeat with `CARGO_PROFILE_TEST_OPT_LEVEL=0`. A full drive from the start
can diverge before the squeeze. In one unoptimized run the suspension
extended just 71.83 mm and never loaded the stop. From tick 304, both
builds reproduced 0.12116 mm floor intrusion and 0.12231 mm overtravel
at tick 317. Peak support at the stop was 1,984 N at tick 329. The test
keeps both 0.2 mm bounds and the 500 N minimum load.

To reproduce the input, take `Road::paired()` at `5c0dda7` on Apple
Silicon using the normal development profile. Call `drive` with forward
input for both vehicles. For zero-based samples 166 through 248, steer
both at −1. From sample 249 return steering to zero and give the
partner `Input::default()`. Write `road.checkpoint()?` after sample 303.
The fixture retains the original Vale frame and all its values. Byte 1516
now marks version 5 of the nested KMF record. The 15,226-byte KTR v1
file has SHA-256
`48eb1422212b023d86eb3fe3d1e5440b72ac00db794be17ea0332e9e7c437c2f`.
Run `rover_stress 24 pair` for full drives from the starting line.

The lead rover drives into a coasting
rover. The second rover's front wheel is trapped against the deck while
the suspension reaches full extension. With the original 40 projections
its floor penetration peaked at 0.37949 mm on tick 315. The solver now
finishes unresolved compression against a loaded stop or its support,
adding only opposing impulses. After repeated small reductions in the
predicted stop time, the next trial rechecks a shorter prefix. The test
measured 0.03637 mm peak intrusion and 0.11973 mm excess extension under
up to 1,904 N of support. All six original paired traces still matched.

Run `target/release/examples/rover_stress 48 pair --restart` and repeat with
`solo`. Each run covers 86,400 ticks, including 1,440 checkpoint round trips.
The extra correction on every loaded stop, even without measurable drift,
caused many tiny openings. On the earlier 24-course run it took up to
25.43 ms per tick. Limiting the extra pass to residuals above 20 µm
avoided much of that work. The geometric stop search is still active.

| Workload | p50 / p95 / p99 (ms) | Max (ms) | Peak floor intrusion (mm) |
|---|---:|---:|---:|
| Pair | 0.203 / 1.266 / 3.156 | 10.27 | 0.08817 |
| Solo | 0.089 / 0.285 / 0.880 | 111.87 | 0.04112 |
| Solo repeat with per-tick diagnostics | 0.087 / 0.205 / 0.675 | 3.99 | 0.04112 |

The wall-time outlier at solo course 30, tick 1095 did not reproduce.
Starting at its checkpoint, 120 repetitions took 0.822 ms median and
0.914 ms maximum with three impact groups each. Five solo samples on
damaged wheels still exceeded 0.2 mm of stop travel error.

## Permanent set at full travel

Run `cargo test --frozen --lib damaged_suspension -- --nocapture` for
the three ramp landings with excess stroke. Moving the spring seat while
the suspension was bottomed added up to 0.492 mm in a single tick.
The material keeps its full permanent set. The mounted socket takes up
the blocked axial displacement as the suspension unloads. The KMF joint
and KTR mount records already preserve these two quantities separately.
The three landings went from 0.497 to 0.012 mm maximum excess stroke.
The next tick matched a checkpoint restart on all three.

The stress example now fails at 0.2 mm of suspension overtravel as well
as 0.2 mm of tire intrusion. With `48 solo --restart` and `48 pair --restart`
all 172,800 ticks and 2,880 checkpoint comparisons passed. The solo
and paired runs peaked at 0.012 and 0.109 mm of excess stroke and
0.041 and 0.085 mm of tire intrusion. Tick p99 was 0.72 and 3.51 ms.
Keep the maxima of 16.50 and 68.18 ms in the wall-time report. The
slowest paired tick (course 24, tick 1424) took 1.33 ms on a separate
replay of the same course.

## Thread time

On macOS, append `--cpu` to the stress command. The example samples
`CLOCK_THREAD_CPUTIME_ID` around each timed interval and reports the
CPU time of the slowest wall tick as well as the costliest tick by CPU
time. Intervals over 33.33 ms include both clocks in nanoseconds on
stderr. The clock calls enclose the wall timer, so small positive and
negative differences near the timer resolution are normal.

| 48 courses | Thread p50 / p95 / p99 (ms) | Thread max (ms) | Wall max (ms) |
|---|---:|---:|---:|
| Solo | 0.087 / 0.200 / 0.682 | 4.02 | 4.03 |
| Pair | 0.206 / 1.310 / 3.360 | 12.66 | 12.69 |

The first measured run had no intervals above 33.33 ms. It cannot
explain pauses on earlier runs without thread time. On a second pass
with `--cpu --restart`, solo course 16 tick 815 took 29.61 ms elapsed and
0.25 ms CPU. Paired course 36 tick 779 took 31.94 ms elapsed and 0.62 ms
CPU. The most expensive paired tick by CPU time was a different one
(course 35 tick 883, 13.20 ms). The per-tick timers exclude reload work.

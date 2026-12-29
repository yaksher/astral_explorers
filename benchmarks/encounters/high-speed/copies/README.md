# Stage and bus storage during encounters

**23-fast-copy · Keep the stock implementation.** On `4d371a116782c2a6d87f27c48b97ba2ba857f063`, [field-by-field reuse](reuse.patch) reduced allocation requests in both two-Saturn crashes and the single-vehicle control. The time spent stepping barely changed. At 500 m/s 24 calls exceeded 16.67 ms in each arm. The patch stays here for future experiments. No game code, collision scheduling, thresholds or orbital physics changed.

## Primary results at 60 Hz

The plain executable is the unmodified [saturn_crash example](../../../../examples/saturn_crash.rs). The parked cases invert a full Saturn V one metre above a second full stack on the deck. The fly control launches one stack and steers at tick 120. Each row compares 12 pairs of fresh processes, four physics workers. Times are elapsed milliseconds inside `Flight::step(1./60.)`, including worker joins and discarded trials. These are simulation calls. Rendering, command setup and CSV output are outside the clock.

| Input | Arm | Steps | Total | Warm p95 | Warm p99 | Median peak | Maximum at tick (block) | >16.67 / >33.33 |
|---|---|---:|---:|---:|---:|---:|---|---:|
| parked 500 | Stock | 181 | 503.998 | 7.173 | 17.167 | 25.100 | 26.290 at 32 (5) | 24 / 0 |
| parked 500 | Reuse | 181 | 505.041 | 7.214 | 17.012 | 25.057 | 27.328 at 32 (11) | 24 / 0 |
| parked 250 | Stock | 181 | 257.689 | 3.517 | 5.130 | 7.745 | 8.066 at 0 (6) | 0 / 0 |
| parked 250 | Reuse | 181 | 258.450 | 3.511 | 5.108 | 7.743 | 8.168 at 45 (1) | 0 / 0 |
| fly 120 | Stock | 1,200 | 454.482 | 1.420 | 2.343 | 9.872 | 10.173 at 760 (8) | 0 / 0 |
| fly 120 | Reuse | 1,200 | 452.456 | 1.406 | 2.338 | 9.834 | 10.060 at 760 (0) | 0 / 0 |

Total, warm percentiles and median peak are medians across processes. Only warm nearest-rank percentiles exclude tick 0. Maximum and threshold counts cover **all** ticks and processes. Ticks and blocks start at zero. [Every process](data/blocks.csv) · [Raw durations](data/timings.csv.gz) · [Matched work and outcomes](data/primary.csv.gz).

| Paired change in elapsed time | Total | p95 | p99 |
|---|---:|---:|---:|
| 500 | +0.11% [−0.23, +1.01] | +0.14% [−1.54, +1.80] | −1.03% [−1.79, −0.33] |
| 250 | +0.22% [−0.71, +1.32] | −0.34% [−1.11, +3.77] | −0.18% [−1.76, +1.15] |
| Fly | −0.33% [−0.86, +0.77] | −0.58% [−3.16, +0.96] | −0.48% [−2.05, 0.00] |

The [intervals](data/intervals.csv) use the median of within-block percentage changes, with 10,000 whole-pair resamples and 95% percentile limits. Negative means faster. The small reduction in 500 p99 leaves a recurring late pair of steps. All three p95 intervals include zero. This pilot falls short of the [adoption gate](../../../../design/validation.md#when-to-adopt-a-faster-path) of 30 independent pairs and 10,000 warm frames per core workload, at least 10% end-to-end p95 gain and at most 5% p99 regression under stress. Each parked arm has 2,160 warm calls, each fly arm 14,388. No frame-rate or cross-platform conclusion follows.

### Where the stalls landed

| Case | Tick | Trials / refinements | Median ms, stock → reuse | Process allocation requests, stock → reuse |
|---|---:|---:|---:|---:|
| 500 | 32 | 177 / 104 | 25.100 → 25.057 | 16,949 → 15,637 |
| 500 | 33 | 147 / 79 | 17.167 → 17.012 | 10,459 → 9,537 |
| 250 | 0 | 44 / 9 | 7.745 → 7.743 | 2,398 → 1,824 |
| 250 | 45 | 57 / 0 | 7.304 → 7.234 | 3,282 → 2,722 |
| 250 | 101 | 44 / 23 | 4.242 → 4.256 | 2,130 → 1,787 |
| 250 | 102 | 40 / 22 | 3.865 → 3.890 | 2,031 → 1,707 |
| Fly | 760 | 108 / 0 | 9.872 → 9.831 | 686 → 356 |

At 500, tick 32 was always worst. Stock exceeded 16.67 ms on ticks 32 and 33 in all blocks. Reuse exceeded it on 32 in all blocks, 33 in eleven and 34 once. At 250, tick 0 was worst in eleven runs per arm and 45 in one. On fly, 760 was worst in every stock process and eleven reuse processes, with tick 633 worst once. Allocation counts come from separate untimed runs.

## Allocation diagnostics

[All counters](data/allocations.csv) · [Per-step observations](data/observed.csv.gz) · [Byte stream lengths and hashes](data/streams.csv). The [counter](counter.rs) counts allocation, zeroed allocation and reallocation requests to the Rust global allocator across the **whole process**. Bytes include the full new size on each resize. They describe request volume. They cannot establish retained memory, physical copies or time saved. The [debris pool](../../../../src/flight.rs#L2448-L2451) can run an entire interval on a worker, which a calling-thread counter would miss. Thread startup and pool activity can vary. The allocator is absent from both clock binaries.

| Input | Live step requests | Live requested bytes | Extra Flight copy requests | Extra debris copy requests |
|---|---:|---:|---:|---:|
| 500 | 235,217 → 213,438 | 88,254,483 → 86,648,535 | 6,174 → 5,088 | 4,712 → 4,712 |
| 250 | 104,949 → 86,195 | 71,324,857 → 70,150,157 | 5,006 → 3,558 | 3,221 → 3,221 |
| Fly | 50,553 → 37,005 | 39,059,447 → 38,227,855 | 10,291 → 2,899 | 2,882 → 2,882 |
| Eight boosters | 5,135 → 2,100 | 1,034,156 → 801,068 | 2,996 → 990 | 789 → 789 |
| Tank tear | 4,129 → 2,485 | 1,603,448 → 1,533,304 | 2,209 → 1,129 | 761 → 761 |

Each [diagnostic](observe.rs) counts live advances including scheduled controls in `step_calls` and `step_bytes`. After each step it independently counts copying into a reusable Flight and into a separate debris vector. These extra copies and serialization are excluded from live counts. Debris-only request counts stayed identical, consistent with [Debris](../../../../src/debris.rs#L84-L139) owning neither the piloted stage vector nor that bus. Stock already [reuses the outer trial](../../../../src/intercraft.rs#L3633-L3639). The 500 reduction of 9.3% in live requests saved only 1.8% of requested bytes.

The earlier [thread-local copy control](../../../rust-audit/clone_allocations.rs) was rebuilt in release. In 16 warmed assignments, fixed lunar Flight went from 144 requests / 15,232 B to 0 / 0. Alternating separation and regrowth went from 288 / 97,592 to 176 / 87,736. Fresh replacement stayed at 640 / 536,144 and 840 / 661,000 respectively. All 180 serialized records matched. [Stock](data/stock.csv) · [Reuse](data/reuse.csv).

### What was checked

The [cases](cases.rs) import the parked setup and the observer imports the digest directly from the pinned example. For each Saturn history two independent plain `--trace` runs per arm matched the observer on every tick. The observer checked progress, shared ship and debris time, serialized copies, all ships including debris, terrain edits and transient contact starts. The two arms' entire byte streams matched via `cmp`. Across all timed processes, every non-clock field matched by tick, including the separate work counters. No changed counter was ignored to make the payload agree. No judgment on undetected interpenetration follows from parity.

| Input | Final clock, s | Trials | Contact count | Pilot parts lost | Debris | Terrain edits |
|---|---:|---:|---:|---:|---:|---:|
| 500 | 3.017016420 | 3,340 | 1,594 | 20 | 29 | 454 |
| 250 | 3.026520141 | 2,204 | 466 | 19 | 25 | 875 |
| Fly | 19.994958610 | 4,379 | 316 | 20 | 12 | 468 |

Parked starts after one 1/60 s seating step. Impact can end a request early. The [mission check](mission.sh) matched all five recorded flights and ordered contact groups, plus the six lunar event ticks, 80 schedules and 128 pre-event restores per arm. [Replay results](data/replay.txt) show landing at tick 123,469, 0.349581 m/s with 8.54% fuel. These are same-host functional checks.

### Secondary controls

Two process pairs per row, reversed order. The [secondary clock](clock.rs) captures wall time and calling-thread CPU for the advance including any controls, then buffers results. Values below are median **whole-trajectory** milliseconds. CPU includes the wall-clock calls and excludes other threads. These short controls cannot qualify timing changes.

| Case | Requests at Hz | Wall, stock → reuse | Thread CPU, stock → reuse | Allocation calls, stock → reuse |
|---|---:|---:|---:|---:|
| Powered eight-booster turn and release | 360 at 60 | 58.051 → 58.055 | 58.128 → 58.124 | 5,135 → 2,100 |
| 25 m/s broadside tear | 360 at 60 | 16.982 → 17.000 | 17.034 → 17.050 | 4,129 → 2,485 |
| Three-part ground | 5 at 60 | 0.300 → 0.297 | 0.301 → 0.298 | 55 → 55 |
| Eight-part ground | 5 at 60 | 0.752 → 0.742 | 0.753 → 0.745 | 93 → 93 |
| Three-part pair | 5 at 60 | 0.861 → 0.854 | 0.863 → 0.855 | 896 → 758 |
| Three-part ground | 10 at 120 | 0.331 → 0.333 | 0.334 → 0.335 | 88 → 88 |
| Eight-part ground | 10 at 120 | 0.828 → 0.842 | 0.830 → 0.844 | 159 → 159 |
| Three-part pair | 10 at 120 | 0.839 → 0.838 | 0.841 → 0.840 | 905 → 767 |

`ring` uses the [eight-booster case](../../../../examples/wreck_perf.rs) at release 103, with steering from 51 to 108. `tear` uses the bare liquid stack and lost four parts, producing two fragments. The additional 8 km/s controls use a three-part capsule/tank/engine and a bare eight-part stack. `small8` and `stack8` start inverted 1 mm above the deck with surface-relative downward velocity. The first calls ended early at 1.54 and 8.56 µs of simulation time and each edited the terrain once. `smallpair8` sends the inverted small craft toward a second parked copy from one metre of nominal clearance. The first call ended after 1.168 ms, with six contacts by the end of the run. The independent 1/120 s requests give finer caller clocks, without exposing private solver substeps. These copy controls cannot replace the moving-pair and terrain sweeps or certify 10/30 cm overlap limits and two-tick recovery.

## Reproduce

Apple M3 Max, 14 cores, macOS 27.2.1 (26B131), native arm64, rustc 1.101.0 (4fe83d837), Cargo 1.101.0, Python 3.15.2, cached crates and stock model 449. [Preparation](prepare.sh) uses two clean Git exports, separate targets, a single build job, incremental off, no Rust wrapper, release ThinLTO and no desktop features. The only library differences were the two derives and field lists in `src/flight.rs` and `src/electric.rs`. The [build script](build.sh) leaves both stock examples unchanged.

Run from the repository root with Python 3.11+, a recent Rust toolchain, GNU timeout and the pinned base. Use a fresh directory and keep the controls outside all timing slots.

```sh
set -eu
d=benchmarks/encounters/high-speed/copies
x=target/copies
mkdir -p "$x"
sh "$d/prepare.sh" "$x/source"
sh "$d/build.sh" "$x/source"
python3 -B "$d/run.py" observe "$x/source" "$x/observe"
sh "$d/mission.sh" "$x/source" "$x/records" --record-only
sh "$d/mission.sh" "$x/source" "$x/replay" > "$x/replay.log"
sed -E 's/ elapsed=[0-9.]+s$//' "$x/replay.log" | cmp - "$d/data/replay.txt"
```

Reserve a quiet interval for **clock only**. On Dec 29, 2026 at 03:52:32 UTC a compiler was still active. It cleared before the reservation. The two fresh preflight samples at 03:53:01–04 showed 90.98% and 88.55% idle and load averages 4.03/5.63/4.75. No competing project job was visible or reported during 03:53:07–39. Ordinary desktop processes remained. This was a shared machine without exclusive core pinning.

```sh
top -l 3 -s 1 -o cpu -n 12 -stats pid,command,cpu > "$x/preflight.log"
# Only proceed on a clear host within the reserved slot.
timeout -k 1 133 python3 -B "$d/run.py" clock "$x/source" "$x/clock" > "$x/clock.log"
# Outside the timing interval, verify and reduce.
python3 -B "$d/reduce.py" "$x/observe" "$x/clock" "$x/data"
python3 -B "$d/test_results.py"
```

[Runner](run.py) uses a 30 s child timeout, seed 37123 and a balanced six first positions per primary arm. [Reduction](reduce.py) stores the printed primary step times to their original 0.0001 ms precision in nanosecond units. The archived [40,548 durations](data/timings.csv.gz) retain order, arm and block. [Offline checks](test_results.py) recalculate the summaries, compare the archived state and allocation records for all 2,327 steps per arm, reject reordered or missing ticks and detect divergent work, time, damage, hits and terrain. Clock data and concurrent allocation totals can vary on repetition.

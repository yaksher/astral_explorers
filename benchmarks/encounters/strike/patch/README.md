# Sharing the terrain journal for four Earth normal samples

**Keep the existing terrain path.** In the `23-strike-patch` pilot the
candidate reduced the 95th percentile by 2.70% at 500 m/s and 1.42% at
250 m/s. The slowest step at 500 m/s still missed 16.67 ms in all 12 pairs.
Neither case approached the [10% target](../../../../design/validation.md).
The pilot is too small to qualify an optimization or settle tail latency.
There was no confirmation run.

The [archive](records.zip) includes the source delta `batch.patch` from
`745014cfc0dc218d7e23eb528278aedfe56a8138` to the isolated trial
`8b38a9fb00cc0e504adfc5ff01acde6e123af8f1`. Both use models 451/452.
The evidence commit can be applied independently. Leave the source delta in the archive.

## Release pilot

Physics time in milliseconds per natural 60 Hz step, except total, which sums
the whole sequence. The two parked cases use a full Saturn V striking a second
landed Saturn V. Fly uses a single rocket. Each entry shows the stock median
then the trial median across 12 fresh processes per arm. Maximum shows the
single slowest observation and its zero-based tick. Misses count every step
over the stated threshold. All three cases kept the same miss counts.

| Case | Total | p95 | p99 | Peak | Maximum at tick | >16.67 / >33.33 ms per arm |
| --- | --- | --- | --- | --- | --- | --- |
| parked 500 181 | 445.62 → 436.63 | 6.768 → 6.616 | 15.153 → 14.902 | 22.689 → 22.372 | 23.161 at 32 → 23.460 at 32 | 12 / 0 |
| parked 250 181 | 237.18 → 235.83 | 3.411 → 3.328 | 6.897 → 6.823 | 7.663 → 7.747 | 8.043 at 0 → 7.914 at 0 | 0 / 0 |
| fly 120 1200 | 426.84 → 423.95 | 1.316 → 1.295 | 2.167 → 2.144 | 9.693 → 9.617 | 9.890 at 633 → 9.865 at 633 | 0 / 0 |

The savings below are medians of the 12 within-pair percentage changes.
Positive values mean less time. Each bracket is a descriptive 95% bootstrap
interval. A difference between the two unpaired medians above can have a
different magnitude or sign.

| Case | Total savings | p95 savings | p99 savings | Peak savings |
| --- | --- | --- | --- | --- |
| 500 | 1.95 [0.73, 2.48] | 2.70 [0.24, 3.55] | 1.05 [−0.38, 3.17] | 2.00 [−0.40, 2.54] |
| 250 | 0.68 [−0.27, 1.75] | 1.42 [0.70, 2.67] | 1.46 [−0.18, 2.63] | −0.77 [−2.37, 0.67] |
| fly | 0.99 [0.50, 1.70] | 1.68 [0.24, 2.58] | −0.10 [−1.53, 1.83] | 0.81 [−0.33, 1.40] |

Fixed ticks distinguish the initial hit, repeated trials and late debris.
At 250 m/s the worst tick was 0 in every process. Fly peaked at 760 in 11
stock and 10 trial processes. The remaining peaks were at 633.

| Case and tick | Stock ms | Trial ms | Paired saving % [95% interval] |
| --- | ---: | ---: | --- |
| 500 · 32 | 22.689 | 22.372 | 2.00 [−0.40, 2.54] |
| 500 · 33 | 15.153 | 14.902 | 1.05 [−0.38, 3.17] |
| 250 · 45 | 6.897 | 6.823 | 1.46 [−0.18, 2.63] |
| 250 · 101 | 3.834 | 3.737 | 2.47 [1.21, 3.35] |
| 250 · 102 | 3.525 | 3.503 | 0.54 [0.26, 1.57] |
| fly · 760 | 9.693 | 9.599 | 0.81 [0.23, 1.38] |

### Additional controls

Each process ran two copies of each three-to-five-step case. Both nearest
ranks select the largest step of a copy. For each process we take the median
of its two totals and two peaks. Miss counts cover both copies. The table
shows medians across processes. [Summary](summary.csv) has the single worst
observation, tick, and threshold counts for all 14 controls including each
slow and clear case. [Blocks](blocks.csv) and [effects](effects.csv) retain
each step, paired intervals, order splits and the exact 1/60 s budget.

| Control | Total ms | p95, p99 and peak ms | >16.67 / >33.33 ms per arm |
| --- | --- | --- | --- |
| RCS head, 8 km/s relative | 1.617 → 1.624 | 0.584 → 0.588 | 0 / 0 |
| RCS glance, 8 km/s relative | 16.681 → 16.795 | 12.359 → 12.453 | 0 / 0 |
| RCS opposed, ±8 km/s | 1.907 → 1.913 | 0.572 → 0.576 | 0 / 0 |
| Moon normal | 12.723 → 12.862 | 4.986 → 5.023 | 0 / 0 |
| Moon oblique | 150.204 → 152.077 | 58.354 → 58.622 | 72 / 72 |
| Moon grazing ridge | 44.555 → 44.774 | 19.307 → 19.348 | 48 / 0 |
| Earth intact | 0.397 → 0.394 | 0.344 → 0.340 | 0 / 0 |

The paired total for oblique rose 1.32% [0.33, 1.78] and glance rose
0.70% [0.24, 1.31]. Neither enters the edited Earth normal branch.
The pilot cannot identify the cause of this small difference. In particular
the lunar trajectories spend substantial time in a different terrain path.

## Why test the batch

On the merged baseline, the tangent cache already catches exact repeat
normals. At 500 m/s tick 32 its 32,732 requests yielded 17,556 hits and
15,176 normal calculations. All 15,176 centers lay within the edited
apron's two-metre guard. The depth cache hit on 19,728 of 36,936 scalar
calls but only 1,268 of 60,704 offset samples. Just 5,660 computed normals
equaled the normalized radial vector. Assuming an undisturbed plane across
the wreckage would miss a substantial fraction of slopes.

| Stock trace | Normals | Edited apron centers | Scalar hits / calls | Offset hits / calls | Depth table resets | Tile grid lookups | Overflow fallbacks |
| --- | ---: | ---: | --- | --- | ---: | ---: | ---: |
| 500 | 329,606 | 314,662 | 401,353 / 758,561 | 24,716 / 1,318,368 | 578 | 37,243 | 8,259 |
| 250 | 143,266 | 142,622 | 173,634 / 334,770 | 7,884 / 573,000 | 609 | 21,234 | 15,321 |
| fly | 118,754 | 84,355 | 66,347 / 153,004 | 13,448 / 337,420 | 814 | 6,138 | 29,811 |

The trial transforms each normalized direction in east, west, north, south
order with the same Earth rotation and epoch. If all four positions pass
the actual apron test, it reads the immutable journal and worker-local
table once for all four, skips the rarely useful offset depth cache and
keeps the scalar depth cache. Each sample still queries its own ordered
tile list, accumulates cuts in the original order and clamps the depth as
before. Overflow or unsafe tile coordinates take the full relief walk.
One position outside the apron sends all four to the ordinary fixed
levels path, retaining the original floor and ocean rules. An unedited
apron keeps its previous flat test. An edited apron no longer needs the
extra center rotation just to reject the flat test. There is no
approximate rotation, slope threshold or reuse across journal mutations.

At tick 32 the trial took 15,085 normal calculations and 60,340 offset
calls. Scalar depth hits rose to 21,153 of 37,093. It still rebuilt depth
tables 56 times, made 2,835 grid lookups and checked 15,089 candidate cut
IDs while populating tiles. Neither version overflowed on this tick. Each
still did about 175,000 direct sample checks there. The [call records](calls.csv)
separate whole traces and selected ticks. Counts vary slightly with the
parallel claims in flight at a speculative interruption and with worker
cache locality. Discarded claims count toward work in this diagnostic.

No new heap table or retained journal was added. Table sizes and the two
weak snapshot handles per cache are unchanged. Each release binary has
85,696 bytes in its initialized thread data section. This figure includes
other program data. The symbol span for the normal routine grew from
12,388 to 14,648 bytes. These binary measures do not estimate process RSS.
The trial adds fixed-size local arrays of four directions and four floors.
The [identity table](identity.csv) includes executable, terrain source and
normal code hashes for both programs and both arms.

## Parallel work

All numbers here come from instrumented builds under shared host load.
In the first stock capture at 500 m/s tick 32, normal calls summed to
4.356 ms including the four probes. Another 35,512 outer level calls summed
to 2.222 ms. The level timer skips levels nested within a normal. While
these two categories do not double count a call, their intervals on different
workers can overlap. Their sum of 6.578 ms cannot be treated as removable
step time.

A separate stock probe measured three fresh runs of each primary case.
For each parallel fragment batch it tracked the physical worker index
of each work loop, the completion time and the accumulated normal and outer
level spans for that worker. A worker can service more than one loop.
We subtract all worker terrain spans from the whole thread sum to obtain
serial terrain, including any pilot and calling-thread work outside these
loops. The interval coordinator itself may run on a pool thread. We then
add only the terrain spans of the worker completing last in each batch.
A second estimate takes the largest terrain sum of any one worker per batch.
These are measured exposure estimates. Work distribution, waits and the
identity of the last worker can change when any part runs faster.

The table gives medians across the three observations in milliseconds.
The serial-plus-last and serial-plus-largest columns are medians of sums.
The trial and parallel scope columns overlap because advancing a trial
can launch the parallel work. The columns should not be summed.

| Case and tick | Step | Advance trial | Parallel scopes | Serial terrain | Serial plus last | Serial plus largest |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 500 · 32 | 30.543 | 20.235 | 16.484 | 0.570 | 2.394 | 2.851 |
| 500 · 33 | 21.180 | 13.852 | 11.491 | 0.364 | 2.258 | 2.442 |
| 250 · 45 | 8.862 | 4.431 | 2.937 | 0.338 | 0.500 | 0.550 |
| 250 · 101 | 5.494 | 3.445 | 2.830 | 0.080 | 0.360 | 0.372 |
| 250 · 102 | 5.077 | 3.290 | 2.682 | 0.065 | 0.316 | 0.328 |
| fly · 760 | 12.114 | 7.202 | 0.000 | 0.533 | 0.533 | 0.533 |

Of the 30.543 ms diagnostic step on tick 32, the serial-plus-last
estimate represents 7.8%. The final workers spent 13.614 ms in their
work loops over the 203 parallel batches, including 1.269 ms of normals
and 0.590 ms of levels. The remaining work in those loops, including
fragment advance and job acquisition, offers more scope for investigation
than another terrain cache. The same tick recorded 3.293 ms of snapshots,
2.572 ms in the first sweep and 2.142 ms in response. See [spans](spans.csv)
for each capture and the whole-run totals. These diagnostic spans include measurement overhead, scheduling and
preemption. They cannot predict a different schedule.

### Counter definitions

[observe.py](observe.py) flushes worker-local atomic counts after each step.
The first row also includes fixture preparation since the previous flush.
The repeated epoch counter tests consecutive outer levels on one thread
for identical time bits only. That is insufficient to reuse geometry.
Apron centers use a two-metre guard and the journal's edit flag. The batch
decision uses the four actual offsets. Flat counts compare the resulting
normal with the normalized radial vector. Rebuild counters record table
replacement on a snapshot miss. Grid lookups and candidates count work
inside tile construction. Empty and overflow counts are per query reaching
the tile. Sample checks count ordered IDs on non-overflowing tiles.
The full fallback walk costs time even though its IDs are outside that
count. [path.py](path.py) adds scope timers and per-worker attribution to
a separate private export. The tick timer starts just before the step.
The first diagnostic row may include setup outside that timer in the
child counters. All nominated ticks occur later.

## Verification

Both primary release builds ran the stock example unchanged. The additional example uses the existing
[fixture adapter](../../high-speed/work/fixture.py) in separate exports.
It exposes the checked-in ground and pair setups and calls the game tick
for ground or `step(1./60.)` for a pair. Neither set shortens a step to
sample a deadline. All time reached, hit counts, debris, edits and status
fields matched. The 32 cold runs matched across arms and at 1, 2, 4 and 5
workers. Each of the 1,562 primary ticks and 63 secondary ticks contributed
a state hash for each arm and worker setting. For all but the new ridge
control the hashes also matched the previously
[combined trajectories](../../high-speed/combined/raw.zip).
The hash covers every serialized ship, the extra contact and fracture
state in [crash_trace](../../../../examples/common/crash_trace.rs) and
the encoded terrain journal. It is a regression check within this toolchain.

A further 24 plain primary releases matched every nonclock field across
worker counts, including trials, refinements, casts, coupled steps, batches
and lost parts. Timed outputs also matched these references, and the short
controls matched the cold work records in both copies. The comparisons
remove only wall time, copy number and the digest unavailable in timed
mode. All short steps advanced and no limit flag fired. Every diagnostic
state trace matched the corresponding release reference, including the
nine separate runs for parallel exposure.

This study adds no new continuous overlap guarantee. The
[impact evidence](../../high-speed/README.md) still shows sampled peaks of
171.854 mm for the opposed pair and 210.796 mm against the edited ground,
above the 100 mm preference. The prior pair deadline bounds depend on
the recorded trajectories. Ground recovery remains sampled. This trial
does not change contact order, geometry, step lengths, support, orbital
propagation or the guided lunar mission.

The candidate passed 59 distinct library tests. Coverage included two new
direct comparisons against uncached relief, signed tile corners, crossing
an edit with one offset, apron boundaries, enlarged strokes with unchanged
revision, journal branches, reload, substrate selection, wet floor, rotation,
dense tile overflow, support under load, slow skids, clear sweeps, debris
interruptions and guided landing. A separate journal timing test stayed
ignored. The original second filter retested both new checks. The logs
are in the archive.

## Reproduction

From the repository root with Python 3.15.2, read all 200 archived files
and recompute the five result tables without a build.

```sh
d=benchmarks/encounters/strike/patch
out=$(mktemp -d)
python3 -m zipfile -t "$d/records.zip"
python3 -B "$d/compare.py" "$d/records.zip" "$out"
for table in blocks summary effects calls spans; do
    cmp "$d/$table.csv" "$out/$table.csv"
done
unzip -p "$d/records.zip" identity.csv | cmp - "$d/identity.csv"
```

The pilot ran on an Apple M3 Max with 14 logical cores, 36 GiB memory,
macOS 27.2.1 and Rust 1.101.0 for aarch64-apple-darwin. All four release
targets used frozen offline dependencies, one Cargo job, no default features,
thin LTO, one codegen unit, no incremental reuse and no compiler wrapper.
The original executable hashes were checked again after the pilot.
The Mach-O check uses the toolchain's symbols, dependencies and sections.
A different linker or compiler can change these markers. Keep the binaries
and their source exports paired. Run the following checks outside other
workloads' reserved measurement windows.

```sh
d=benchmarks/encounters/strike/patch
out=$(mktemp -d)
bash "$d/build.sh" "$out" stock
bash "$d/build.sh" "$out" batch
python3 -B "$d/driver.py" trace "$out/cold" "$out/bin"
python3 -B "$d/preflight.py" "$out" >"$out/identity.csv"
(
    cd "$out/batch-saturn"
    export CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_TARGET_DIR="$out/tests" RUSTC_WRAPPER=
    cargo test --frozen --offline --jobs 1 --no-default-features --lib -- \
        terrain::edits t07_rotating_apron t07_excavation t07_shallow_slide t07_a_brief_unload \
        bare_tank_supports t07_rotating_support planted_feet t07_water t05_dry_debris \
        a_projection_through an_earlier_remote_fracture fleet_probe t02_short guided_landing \
        t07_first_contact_when_only_one t07_slow_motion_follows t07_forecast_keeps \
        t07_clear_prefix t07_crossing_a_crease t07_shallow_pass_between --test-threads=1
)
```

Diagnostics use separate `play` builds at optimization level 1. The
`probes.sh` script includes both observers and the three repeated stock
runs. Keep the diagnostic programs out of the timing directory.

```sh
bash "$d/probes.sh" "$out"
```

For a new timing pilot, reserve the host and check live load before
starting. The recorded pilot ran 05:53:00–05:53:41 UTC on 2026-12-29
with competing project work held. The 05:52:53 preflight found no other
project workload among the top processes. Load averages were 4.44, 5.04,
4.15 and the busiest process was a browser helper at 20.7% of one core.
Background activity remains possible. The archive includes that snapshot,
the chronological order and all 104 separate release outputs.

```sh
python3 -B "$d/preflight.py" "$out" identity-only | cmp - "$out/identity.csv"
date -u
uptime
ps -Acro pid,pcpu,comm | head -22
# Continue only with an idle host in the reserved window.
python3 -B "$d/driver.py" pilot "$out/pilot" "$out/bin"
python3 -B "$d/compare.py" "$out" "$out/result"
```

Block 0 warms each program and is excluded. Blocks 1–12 randomize the
four workloads and balance stock-first and trial-first six times per
workload with seed `0x745014CF + 12`. Saturn uses four physics workers,
the short controls one. The clock surrounds each physics step. Process
startup, fixture setup, digesting and file output are excluded.
Nearest ranks use one whole trace at a time. The [analysis](compare.py)
uses the [prior comparison functions](../../high-speed/stencil/analyze.py)
with the ridge case added. It checks order, work and hashes, then resamples
whole paired process differences 10,000 times with seed `0x23FA57 + 12`.
The 2.5th and 97.5th percentile endpoints are marginal intervals. No
short case or individual step is counted as another independent block.

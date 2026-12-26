# FLEET at 60 Hz

The largest ship has 500 parts, ten nearby ships have 50 each, and another
1,000 ships coast on distinct orbits. All [1,011 ships](README.md#fleet-with-live-ships)
remain in the simulation. The collision pair stays in the foreground
through compression and separation. All four scenes include publication.

**All four scenes and both recovery clocks met the physics targets.**
In the [model 393 measurements](#fleet-after-grouping-vibration),
Launch had the highest wall p95 at 2.31 ms and recovery after a
rendezvous collision had the highest p99 at 5.06 ms. The targets
are 5 and 7 ms. Four of 40,936 warm frames in the four standard
scenes exceeded 1/60 s. Recovery also had occasional wall overruns.

In the initial model 371 comparison, the highest wall p95 and p99 were
3.11 and 4.60 ms. No optimized unpaced frame took longer than 1/60 s.
On the [paced worker](#paced-worker), 22 of 50,654 warm publications
missed the next tick (0.043%), down from 10,672 (21.07%). All 86
rendezvous impacts finished on time.

The separate [six-second Launch](#sustained-contact-after-staging)
keeps the released stage pushing for another four seconds. Both clocks
exceeded the wall-time targets in the initial run. With
[grouped vibration](#grouped-vibration-during-sustained-contact), the
two-step wall p95 and p99 reached **2.41 and 2.64 ms**. Two of 10,000
warm frames crossed 1/60 s. In the [paced staging test](#paced-worker-under-sustained-contact)
the updated worker published **9,998 of 10,000** warm ticks before
the next tick was due. That includes time waiting to start.

Compare `d45ff8cf` (stock model 345) with `5320487e` (371) on the same
14-core Apple M3 Max, 36 GiB, macOS 27.2.1, arm64, Rust 1.95.0 release
builds. The machine also ran other development work. These are integrated
revisions. Use [individual checks](../../tracker/20.md#verification-log)
to isolate specific changes.

## Two steps and a published view

Each [fixed-clock frame](../../src/fleet_fixture.rs) takes both 120 Hz
steps, including retries, and copies the result into one of three view
buffers. Launch also stages on frame 110. Approach registers one collision
at frame 114. Recovery repeats that encounter and measures frames 114–233.
The separate writer row uses the recording session's 60 Hz control tick
and accounts for elapsed work before copying the view. These are separate
captures. Approach and recovery overlap, so do not sum their counts.

For each capture, 86 independent pairs of fresh processes split the two
execution orders evenly. Keep all 120 frames per scene and roster in the
archives. Exclude the first frame in each process window for 10,234 warm
frames per build in each row. Times are pooled nearest ranks in ms.
Changes use the median within-pair percent difference and its 95% interval
from 10,000 resamples of whole pairs, seed 733. A negative change means
less time. The [physics targets](../../design/validation.md#frame-budget)
are p95 ≤5 ms and p99 ≤7 ms.

| Wall time | Before p95 / p99 | After p95 / p99 | Paired p95 | Paired p99 | Over 1/60 s | Over 1/30 s | After max¹ |
|---|---:|---:|---:|---:|---:|---:|---:|
| Transfer | 2.864 / 4.565 | 0.390 / 1.084 | −86.5% [−86.9, −86.0] | −65.1% [−68.0, −62.7] | 0 → 0 | 0 → 0 | 5.392 |
| Launch | 8.966 / 11.303 | 3.111 / 3.805 | −65.6% [−66.4, −64.7] | −64.5% [−66.0, −64.0] | 22 → 0 | 1 → 0 | 14.615 |
| Low | 7.707 / 11.064 | 2.338 / 3.454 | −69.4% [−69.9, −68.8] | −64.4% [−66.1, −63.3] | 12 → 0 | 0 → 0 | 13.669 |
| Approach | 8.981 / 14.368 | 1.507 / 3.932 | −82.9% [−83.1, −82.4] | −71.7% [−72.3, −70.8] | 38 → 0 | 1 → 0 | 6.136 |
| Recovery | 13.379 / 19.570 | 1.947 / 4.601 | −86.0% [−86.6, −85.5] | −75.1% [−76.4, −73.3] | 238 → 0 | 8 → 0 | 10.650 |
| Writer | 10.847 / 14.610 | 1.527 / 3.853 | −86.5% [−86.7, −86.1] | −70.4% [−71.4, −69.7] | 43 → 0 | 3 → 0 | 8.941 |

| Physics thread CPU time | Before p95 / p99 | After p95 / p99 | Paired p95 | Paired p99 | Over 1/60 s | Over 1/30 s | After max¹ |
|---|---:|---:|---:|---:|---:|---:|---:|
| Transfer | 2.784 / 4.158 | 0.375 / 1.067 | −86.7% [−87.1, −86.3] | −64.9% [−67.7, −62.2] | 0 → 0 | 0 → 0 | 5.085 |
| Launch | 8.741 / 10.393 | 3.091 / 3.703 | −65.4% [−66.2, −64.5] | −64.4% [−65.1, −64.0] | 1 → 0 | 0 → 0 | 8.049 |
| Low | 7.397 / 9.895 | 2.290 / 3.304 | −69.3% [−69.8, −68.7] | −64.2% [−65.3, −63.4] | 0 → 0 | 0 → 0 | 7.087 |
| Approach | 8.882 / 14.116 | 1.491 / 3.880 | −82.9% [−83.0, −82.4] | −71.7% [−72.0, −71.0] | 34 → 0 | 0 → 0 | 5.965 |
| Recovery | 12.944 / 17.800 | 1.891 / 4.482 | −85.8% [−86.3, −85.0] | −74.5% [−75.6, −73.0] | 166 → 0 | 0 → 0 | 10.104 |
| Writer | 10.765 / 14.284 | 1.498 / 3.822 | −86.5% [−86.7, −86.2] | −70.4% [−71.1, −69.9] | 21 → 0 | 0 → 0 | 8.122 |

¹ The maximum includes the first frame of each window. Exceedance
counts compare the two builds on warm frames only. Each pair of counts
runs from before to after. The [thread clock](../../examples/common/thread_clock.rs)
measures CPU time on the simulation thread. Wall time also charges stalls
during that work. These headless runs exclude the worker wakeup, mailbox
exchange, UI, graphics and display. Check [worker timing](README.md#paced-fleet-worker)
separately.

Frame 115 was the first complete frame under pressure. The median CPU
time for that frame fell from 16.84 ms to 4.73 ms in recovery. Across
frames 115–118 the median of the four-frame mean fell from 12.94 to
3.22 ms. In the 11-ship recovery control, wall p95/p99 fell from
6.91/12.48 ms to 1.37/3.88 ms.

## Paced worker

The [live worker](README.md#paced-fleet-worker) runs at 60 Hz with a
concurrent reader. Each tick includes the session, copying a complete
view and exchanging it with the reader's mailbox. The clock starts at
tick entry and stops just after publication. The reader can skip
intermediate views. This test excludes input handling outside the worker,
drawing and presentation.

The [archive](fleet-worker-5320487e.csv.gz) contains all 593 ticks of
each of 172 fresh processes. Each side has 50,654 warm frames across
four scenes. Transfer, Launch and Low each contribute 10,234. Approach
continues through frame 233 and contributes 19,952. Recovery is a
second look at 10,234 of those Approach frames. Its first frame is
the collision at 114. The warm Recovery percentiles begin at 115.
Launch registers 11 contacts on the worker's control clock, compared
with 13 on the fixed 120 Hz schedule. Both builds agreed within each
schedule.

Tick-to-publication time met both physics targets in every window.
The same paired method and units as above apply. The last two columns
show the worst first frame and worst frame overall in the optimized
build. The first Recovery frame measures contact itself.

| Work | Wall before p95 / p99 | Wall after p95 / p99 | CPU after p95 / p99 | Paired wall p95 | Paired wall p99 | First max | All max |
|---|---:|---:|---:|---:|---:|---:|---:|
| Transfer | 5.453 / 6.359 | 1.254 / 2.452 | 1.081 / 2.168 | −76.0% [−77.4, −73.8] | −57.9% [−64.0, −54.7] | 7.839 | 16.283 |
| Launch | 10.066 / 12.829 | 4.541 / 6.390 | 4.028 / 6.004 | −54.2% [−57.6, −52.0] | −53.5% [−57.1, −51.1] | 10.873 | 41.746 |
| Low | 9.165 / 10.967 | 3.246 / 4.205 | 2.947 / 3.336 | −64.0% [−65.1, −61.8] | −58.5% [−60.9, −55.0] | 8.508 | 13.700 |
| Approach | 12.577 / 20.268 | 3.158 / 5.234 | 2.869 / 4.880 | −78.9% [−81.9, −76.2] | −72.4% [−73.8, −71.1] | 10.344 | 16.492 |
| Recovery | 15.926 / 23.487 | 3.856 / 6.645 | 3.682 / 5.955 | −78.3% [−82.6, −76.7] | −69.2% [−71.0, −65.6] | 9.312 | 16.492 |

Start lag measures how late the tick began. Finish lag includes that
delay and the work above. Both use the original 60 Hz clock, even if the
worker resets its epoch. A miss is a finish after the next tick was due.
A gap is the interval between two publications in the same run. A worker
can publish regularly while behind schedule.

| Cadence | Start after p95 / p99 | Finish before p95 / p99 | Finish after p95 / p99 | Misses | Runs with clock reset | Gaps over 1/30 s | After max gap |
|---|---:|---:|---:|---:|---:|---:|---:|
| Transfer | 0.700 / 2.717 | 10.461 / 12.294 | 1.937 / 3.957 | 18 → 3 | 0 → 0 | 1 → 2 | 36.448 |
| Launch | 0.807 / 3.214 | 74.754 / 145.205 | 5.211 / 7.426 | 887 → 15 | 86 → 1 | 204 → 3 | 53.298 |
| Low | 0.726 / 2.498 | 13.297 / 17.508 | 3.788 / 5.692 | 123 → 1 | 1 → 0 | 13 → 1 | 35.666 |
| Approach | 0.753 / 3.227 | 43.907 / 315.265 | 3.762 / 6.366 | 9644 → 3 | 86 → 0 | 125 → 0 | 30.300 |
| Recovery | 0.822 / 3.280 | 147.904 / 386.801 | 4.373 / 7.732 | 9601 → 2 | 86 → 0 | 119 → 0 | 29.771 |

Across all four scenes, warm tick-to-publication wall p95/p99 fell from
9.880/16.528 to 3.618/5.404 ms. With start lag included, the new worker
finished in 4.062/6.438 ms at p95/p99. The maximum worker CPU time was
11.451 ms. Three warm ticks exceeded 1/60 s of wall work, down from
484. One exceeded 1/30 s, down from 30. None of the 344 initial ticks
missed its deadline, down from 22. At first contact in Approach, misses
fell from 37 to zero and maximum finish lag fell from 27.116 to 9.337 ms.

Six gaps exceeded 1/30 s, down from 343. They occurred in four process
pairs. The longest gap included 41.746 ms of wall work with only 3.771 ms
of thread CPU time. In pair 42, Launch frame 115 stopped after the next
tick was due, triggering the only clock reset on the new worker. The five
remaining ticks of that scene each counted as late against the original
clock. The observations include other activity on a shared machine.

| Pair | Scene | Frame | Gap | CPU | Wall | Start lag | Finish lag |
|---:|---|---:|---:|---:|---:|---:|---:|
| 42 | Launch | 92 | 53.298 | 3.771 | 41.746 | 1.562 | 43.308 |
| 42 | Launch | 115 | 35.213 | 3.636 | 23.209 | 0.160 | 23.369 |
| 60 | Transfer | 78 | 36.448 | 0.457 | 10.223 | 11.177 | 21.400 |
| 61 | Launch | 46 | 36.444 | 2.511 | 3.169 | 20.727 | 23.896 |
| 61 | Low | 85 | 35.666 | 2.827 | 13.386 | 8.286 | 21.671 |
| 76 | Transfer | 82 | 35.389 | 0.580 | 0.897 | 18.257 | 19.154 |

## Sustained contact after staging

The standard Launch ends ten frames after staging. Continue to frame 360
with the released stage still under thrust. Compare `d45ff8cf` (345) with
`e5d5619d` (383) on the same M3 Max. The [archive](fleet-staging-e5d5619d.csv.gz)
contains 40 balanced pairs of fresh processes. Each runs the 60 Hz pilot,
then two fixed 120 Hz steps per frame, then four 240 Hz steps for the
momentum reference. All include publication and the test-only transfer
checks. Exclude only the staging frame (110), leaving 10,000 warm frames
per schedule and build. These are unpaced measurements in ms.

| Clock | Before p95 / p99 | After p95 / p99 | Paired p95 | Paired p99 | Over 1/60 s | Over 1/30 s | After max |
|---|---:|---:|---:|---:|---:|---:|---:|
| 60 Hz wall | 18.400 / 33.192 | 6.265 / 18.881 | −53.3% [−64.0, −46.2] | −52.2% [−60.8, −37.5] | 608 → 120 | 100 → 32 | 99.312 |
| 2 × 120 Hz wall | 26.709 / 45.005 | 11.115 / 26.249 | −58.2% [−62.3, −51.5] | −56.1% [−61.7, −42.6] | 1,521 → 274 | 282 → 56 | 112.281 |
| 60 Hz CPU | 10.997 / 12.495 | 4.619 / 5.488 | −55.9% [−58.9, −53.5] | −54.8% [−57.0, −53.1] | 0 → 0 | 0 → 0 | 6.405 |
| 2 × 120 Hz CPU | 16.361 / 18.724 | 6.787 / 8.003 | −58.9% [−62.4, −57.7] | −59.5% [−61.2, −58.4] | 412 → 0 | 0 → 0 | 9.450 |

The two-step CPU p95 and p99 still exceed 5 and 7 ms. No updated
schedule used a full 1/60 s of thread CPU time. Wall misses include long
stalls on the shared host. At the worst two-step wall time (pair 38,
frame 344), the thread used 4.279 ms of CPU. The one-minute load average
was 39.99 at the start and 49.63 at the end. Compare builds within these
pairs. The shorter Launch above ran at a different time.

Both builds recorded the same transfer and impact counts at every
sample. The three schedules delivered 251, 502 and 1,004 pushes. Only
251, 484 and zero exceeded the impact logging threshold. The largest
change in cumulative impulse magnitude at any frame was under 0.010 N s.
The [transfer check](../../tracker/20.md#momentum-through-repeated-stage-contact)
includes the change in spin and the orbital angular impulse.

To repeat, use separate release build directories for these revisions.
Apply both probe patches to `d45ff8cf` before building. Use the
[paired staging command](README.md#sustained-thrust-after-staging) from
the checkout containing the comparator.

```sh
git diff 0a9f5921^ 0a9f5921 -- src/fleet_fixture.rs | git apply -
git diff -U1 bbc32966^ bbc32966 -- src/fleet_fixture.rs src/intercraft.rs | git apply -C1 -
```

## Grouped vibration during sustained contact

The [light-pulse solver](../../tracker/20.md#light-pulses-on-large-branches)
combines later steps of a gentle internal vibration. The collision still
delivers the full impulse at the same point on both hulls. Compare
`8b748ee9` (model 391) with `5e0b7f35` (393). This isolates the change on
top of the new tank mass model.

The [paired archive](fleet-staging-5e0b7f35.csv.gz) uses the same 40-pair
protocol and 10,000 warm frames per clock as the initial six-second run.
The one-minute load average on the M3 Max fell from 8.19 to 6.11. Both
builds ran faster than in the earlier, busier capture. Compare within
each pair to isolate the effect of the solver. Times are in ms.

| Clock | Before p95 / p99 | After p95 / p99 | Paired p95 | Paired p99 | Over 1/60 s | Over 1/30 s | After max |
|---|---:|---:|---:|---:|---:|---:|---:|
| 60 Hz wall | 2.185 / 2.360 | 1.674 / 1.863 | −23.4% [−24.7, −22.9] | −22.6% [−23.6, −20.5] | 0 → 0 | 0 → 0 | 15.172 |
| 2 × 120 Hz wall | 3.041 / 3.282 | 2.413 / 2.642 | −20.2% [−21.3, −19.2] | −18.2% [−19.8, −16.9] | 0 → 2 | 0 → 1 | 38.250 |
| 60 Hz CPU | 2.178 / 2.348 | 1.670 / 1.845 | −23.6% [−24.6, −22.9] | −22.3% [−23.3, −20.8] | 0 → 0 | 0 → 0 | 3.111 |
| 2 × 120 Hz CPU | 3.028 / 3.244 | 2.405 / 2.622 | −20.3% [−21.4, −19.2] | −18.2% [−19.7, −17.1] | 0 → 0 | 0 → 0 | 6.130 |

The two wall overruns happened in pair 1 at frames 217 and 218. They
took 38.250 and 24.828 ms on the wall clock, with 3.446 and 6.130 ms
on the physics thread. The four-step accuracy control stayed on fine
steps with identical transfer records. Its paired wall p95 and p99
changed by +0.30% [−0.36, +0.95] and +0.39% [−0.84, +1.24]. Its sole
overrun occurred in pair 16 at frame 213 (19.804 ms wall, 12.530 ms CPU).

All 753 samples in every process matched the original hit and transfer
counts. The largest difference in cumulative impulse magnitude was
0.079 N s or less. The new solver transferred 381,581.23, 381,607.27
and 381,620.43 N s summed over the 251, 502 and 1,004 pushes on the
three clocks. Each exchange balanced linear momentum within 2.17 × 10⁻⁹
N s and angular momentum within 1.30 × 10⁻⁸ N m s. The [load and motion
checks](../../tracker/20.md#light-pulses-on-large-branches) include a
separate burst where two closing speeds fell below the logging threshold.

Build the [release test executables](README.md#comparing-two-fleet-builds)
directly at both revisions. The fixtures are included.

```sh
python3 -B benchmarks/encounters/staging_pairs.py grouped.csv.gz \
    --compare "$BEFORE" "$AFTER" --pairs 40 --seed 235012
```

## Fleet after grouping vibration

Repeat the [fixed and writer comparisons](#reproduction) with
`8b748ee9` (391) and `5e0b7f35` (393), using the same seeds and 86
pairs for each window. Both revisions include the publication probes,
so skip the patch. Each build contributed 10,234 warm frames per row
with 1,011 ships. The [four scenes](fleet-scenes-5e0b7f35.csv.gz),
[two-step recovery](fleet-recovery-5e0b7f35.csv.gz) and
[60 Hz writer](fleet-writer-5e0b7f35.csv.gz) also include the 11-ship
controls. The one-minute load averages at start and finish were 6.11
and 8.56 for the scenes, 8.56 and 13.28 for recovery, 12.77 and 11.70
for the writer.

Times and counts are for the new build. The maximum includes the first
frame. Only Launch used grouped vibration in this comparison. Its wall
p95/p99 fell from 2.651/3.130 to 2.308/2.886 ms. The paired intervals
for the other windows span zero. The Transfer p99 interval extends to
+5.07%, so this run cannot exclude a 5% change there.

| Window | Wall p95 / p99 | CPU p95 / p99 | Paired wall p95 | Paired wall p99 | Wall over 1/60 s | Wall over 1/30 s | Wall max |
|---|---:|---:|---:|---:|---:|---:|---:|
| Transfer | 0.250 / 0.874 | 0.247 / 0.872 | +0.5% [−1.2, +3.1] | +1.7% [−2.8, +5.1] | 0 | 0 | 3.422 |
| Launch | 2.308 / 2.886 | 2.285 / 2.801 | −15.6% [−16.9, −14.6] | −15.6% [−16.4, −14.0] | 0 | 0 | 7.682 |
| Low | 1.871 / 2.382 | 1.850 / 2.316 | +0.6% [−1.1, +2.8] | +0.6% [−1.2, +2.4] | 4 | 1 | 52.401 |
| Approach | 1.284 / 3.366 | 1.284 / 3.359 | −0.6% [−2.4, +0.9] | −0.5% [−1.9, +1.0] | 0 | 0 | 4.496 |
| Recovery | 1.792 / 5.055 | 1.606 / 3.696 | −0.3% [−2.8, +2.1] | −0.3% [−2.0, +1.9] | 23 | 5 | 58.356 |
| Writer | 1.369 / 3.685 | 1.310 / 3.487 | +0.01% [−2.1, +2.2] | +0.01% [−1.8, +1.8] | 0 | 0 | 15.465 |

Across the four scenes, four of 40,936 warm frames exceeded 1/60 s.
All four occurred in Low in pair 82 at frames 17, 35, 36 and 55. None
used more than 3.98 ms of thread CPU. Frame 36 took 52.40 ms on the
wall clock. Recovery had 23 overruns (0.22%). The five over 1/30 s were
pair 24 frame 127, pair 25 frame 215, pair 28 frame 225 and pair 61
frames 150 and 212. The slowest was pair 61 frame 150, at 58.356 ms of wall
time and 1.376 ms of CPU. No CPU sample exceeded 1/60 s, including
first frames. None of the 86 initial impacts in either recovery test
missed that deadline on the wall clock.

## Paced worker under sustained contact

The [six-second worker](README.md#paced-worker-after-staging) uses the
same 1,011 ships, a live command queue, a 60 Hz pilot, three view buffers
and a concurrent reader. It excludes rendering and presentation. Each
flight reported 251 impacts including frame 110. All 80 staging frames
published on time. The [archive](fleet-worker-staging-17aa5026.csv.gz)
holds all 28,800 frames. The tables use the 10,000 warm frames per build
from frames 111–360. Times are in ms.

| Clock | Before p95 / p99 | After p95 / p99 | Paired p95 | Paired p99 |
|---|---:|---:|---:|---:|
| CPU work | 5.070 / 5.501 | 4.022 / 4.737 | −21.7% [−23.9, −16.8] | −21.5% [−24.9, −14.5] |
| Wall work | 5.289 / 6.391 | 4.232 / 5.107 | −21.6% [−25.3, −18.0] | −23.8% [−27.9, −14.2] |
| Start lag | 1.318 / 42.639 | 0.266 / 1.206 | — | — |
| Finish lag | 7.374 / 49.590 | 4.577 / 5.701 | −20.4% [−24.6, −17.6] | −20.7% [−34.1, −14.7] |

| Build | Work over 1/60 s | Work over 1/30 s | Max work | Late finishes | Runs with reset | Gaps over 1/30 s | Max gap |
|---|---:|---:|---:|---:|---:|---:|---:|
| Before | 6 | 2 | 51.592 | 428 | 3 | 5 | 61.003 |
| After | 0 | 0 | 15.237 | 2 | 0 | 2 | 37.111 |

Wall work ends when the writer exchanges the view and updates its clock.
Finish lag also counts time waiting to start, relative to the original
schedule. Resetting the clock after a late contact can leave the rest of
a flight behind that schedule. The original worker reset in pairs 4, 19
and 32. Those three runs account for all 428 late finishes. The five
publication gaps over 1/30 s ended in pair 4 at frame 233 and pair 32
at frames 179, 263, 267 and 274.

The updated worker finished late twice after staging. In pair 6, frame 188 started
8.84 ms late and took 15.03 ms, including 2.42 ms of thread CPU time.
In pair 18, frame 351 started 11.72 ms late and took 10.18 ms, including
3.49 ms of CPU time. These were the two gaps over 1/30 s (37.11 and
35.76 ms). In both cases the next frame finished on time. Only a few flights
encountered long stalls. The pooled finish p99 is sensitive to those
runs.

Across the entire flight, frames 1–360, the updated worker missed
three of 14,400 deadlines. The extra miss occurred before staging in
pair 34, frame 45. It started 12.86 ms late, used 2.41 ms of CPU in
17.36 ms of wall time and produced a 42.90 ms gap. The next frame
finished on time. Including this earlier window, wall p95/p99 were
4.073/5.026 ms and finish lag was 4.396/5.567 ms. The old worker met
every deadline before staging.

See the [controlled pause](../../tracker/20.md#bounded-catch-up-during-repeated-contact)
for the scheduling change alone.

Use `8b748ee9` for the first build and `5e0b7f35` with the scheduling
change below for the second. Both use the same catalogue. In both
checkouts, use the worker probe and patch from `eb3c6732` and follow
the [paced staging procedure](README.md#paced-worker-after-staging)
with 40 pairs and seed 235010. The host's one-minute load averages
at start and finish were 6.23 and 11.82.

```sh
# Apply to the second checkout only, before the worker probe.
git diff 17aa5026^ 17aa5026 -- src/pilot.rs src/fleet_fixture.rs | git apply -
```

The measured build omitted a test for a reversed impulse and used
earlier comments. Its production logic matches this patch.

## Accuracy

[The momentum check](../../src/fleet_fixture.rs) integrates the external
gravity and tidal torque independently and compares the two colliding
ships' totals at every step, including their spin. Both clocks kept a
single impact and 31 pressure intervals. The earlier solver took 95.
For the two fixed steps per frame, peak residuals were 3.68 × 10⁻⁶ N s
and 3.29 × 10⁻⁵ N m s. For 60 Hz calls they were 1.48 × 10⁻⁵ N s and
4.04 × 10⁻⁵ N m s or less. The off-centre friction and unequal-mass
tests cover the impulse path separately.

Across 15 [rebound cases](../../tracker/20.md#60-hz-fleet-recovery),
mass, first contact and the single impact agreed with the earlier solver.
The largest differences across 3,990 samples were 0.826 mm in position
and 0.00330 m/s in velocity. Final impulse magnitude changed by at most
0.049%, dissipated energy by 0.96% and peak load ratio by 0.91%. Comparing
[atmospheric flight](../../tracker/20.md#drag-during-short-contact-trials)
against model 369 isolates the drag interpolation. All 7,920 samples
retained the same mass, damage, contact times and counts, with a maximum
position change under 2.3 µm.

## Reproduction

Use a separate checkout of each revision. For the fixed-clock and writer
runs only, add the same publication probes to the old revision from the
repository's history.

```sh
git diff 0a9f5921^ 0a9f5921 -- src/fleet_fixture.rs | git apply -
```

Build each [release test executable](README.md#comparing-two-fleet-builds).
Set `BEFORE` and `AFTER` to their absolute paths. Run the following from the
new checkout. The comparator requires agreement with each revision's
non-clock reference and checks the roster, active and released parts,
contact starts and hits across revisions.

```sh
for test in fleet_workload fleet_recovery_workload fleet_writer_recovery; do
    "$BEFORE" --ignored --nocapture --exact "flight::fleet::workload::$test" > "before-$test.log"
    "$AFTER" --ignored --nocapture --exact "flight::fleet::workload::$test" > "after-$test.log"
done
capture_fleet() {
    output=$1
    reference=$2
    seed=$3
    shift 3
    python3 -B benchmarks/encounters/fleet_compare.py "$output" "$@" \
        --compare "$BEFORE" "$AFTER" --pairs 86 --seed "$seed" \
        --reference "before-$reference.log" --after-reference "after-$reference.log"
}
capture_fleet recovery.csv.gz fleet_recovery_workload 235001 --publication --recovery
capture_fleet scenes.csv.gz fleet_workload 235000 --publication
capture_fleet writer.csv.gz fleet_writer_recovery 235001 --writer
"$AFTER" --nocapture t04_fleet_rebound_momentum t05_off_center_friction t05_gentle_large_frame
"$AFTER" --ignored --nocapture t04_fleet_pressure_convergence
```

For the paced comparison, start with clean checkouts of the same two
revisions. Apply only the [worker probe](README.md#paced-fleet-worker),
rebuild and set `BEFORE` and `AFTER` to those two test executables. Keep
both checkouts available for the lifetime of the comparison.

```sh
python3 -B benchmarks/encounters/worker_pairs.py worker.csv.gz \
    --compare "$BEFORE" "$AFTER" --pairs 86 --seed 235002
```

Read the [scene](fleet-scenes-5320487e.csv.gz),
[recovery](fleet-recovery-5320487e.csv.gz) and
[writer](fleet-writer-5320487e.csv.gz) archives from the repository root. Omit
`--budget` for the paired changes and intervals. The fixed-clock reports
also include the 11-ship controls.

```sh
cd benchmarks/encounters
python3 -B fleet_compare.py fleet-scenes-5320487e.csv.gz --budget
python3 -B fleet_compare.py fleet-recovery-5320487e.csv.gz --recovery --budget
python3 -B fleet_compare.py fleet-writer-5320487e.csv.gz --writer --budget
python3 -B worker_pairs.py fleet-worker-5320487e.csv.gz
python3 -B worker_pairs.py fleet-worker-5320487e.csv.gz --paired
python3 -B staging_pairs.py fleet-staging-e5d5619d.csv.gz
python3 -B staging_pairs.py fleet-staging-5e0b7f35.csv.gz
python3 -B fleet_compare.py fleet-scenes-5e0b7f35.csv.gz --budget
python3 -B fleet_compare.py fleet-recovery-5e0b7f35.csv.gz --recovery --budget
python3 -B fleet_compare.py fleet-writer-5e0b7f35.csv.gz --writer --budget
```

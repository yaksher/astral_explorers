# FLEET at 60 Hz

The largest ship has 500 parts, ten nearby ships have 50 each, and another
1,000 ships coast on distinct orbits. All [1,011 ships](README.md#fleet-with-live-ships)
remain in the simulation. The collision pair stays in the foreground
through compression and separation. All four scenes include publication.

**All four scenes and both recovery clocks met the physics targets.** The
slowest wall p95 was 3.11 ms during Launch. Recovery after a rendezvous
collision had the largest p99 at 4.60 ms. No frame in the new 1,011-ship
measurements below took longer than 1/60 s, including the first frame of
each window.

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
```

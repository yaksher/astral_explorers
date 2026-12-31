# Spreading a crash load over more physical time

**Keep the stock pulse.** Both slower laws changed the breakup before
the first parked publication. At 250 m/s they raised peak trial counts
and peak structural solves. At 500 m/s the slow law reduced work but the
pilot was still `Flying` at 3.033 s, while stock was `Crashed`. Neither
law kept its overload active past the first call of either parked case.
These results rule out activation. No change to the game is included.

## Decision rule

This is an offline experiment for `21-crash-duration`. The primary cases
are the two parked Saturn V impacts. Keep the first contact and its full
rigid impulse, process all sweeps and intervening cuts, and keep the
small and low-speed controls exact. A useful result would lower peak
work on **both** large impacts without materially changing breakup,
creating extra overlap or trading a peak for a large increase in total
work. A throughput claim would require a separate uninstrumented clock
comparison. No timing or deployment is part of this test.

## Results

### Equal simulated time

Each parked run starts at 1/60 s, after seating the first ship.
All arms reach the same 181 reporting instants ending at 182/60 s.
Counts are **total / peak**, with every call to reach a slot included.
The [work table](results/work.csv) also gives p95, p99, peak index and
tick 32 separately. The [histories](results/observations.csv) give
actual end times, damage, first changed events and surviving bodies.

| m/s | Arm | Trials | Shape casts | Midpoint solves | Starts | Fragments | Joints | Remaining kg |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 500 | Stock | 4290 / 246 | 28524 / 2235 | 96198 / 3340 | 1708 | 29 | 16 | 379627 |
| 500 | Mild | 4112 / 186 | 34228 / 1748 | 110795 / 3459 | 2425 | 30 | 14 | 487038 |
| 500 | Slow | 2784 / 137 | 17727 / 1168 | 82895 / 2098 | 1442 | 31 | 14 | 379627 |
| 250 | Stock | 2508 / 50 | 16741 / 1004 | 44714 / 727 | 685 | 28 | 16 | 594446 |
| 250 | Mild | 2343 / 66 | 8378 / 831 | 52858 / 1004 | 681 | 26 | 17 | 594448 |
| 250 | Slow | 2334 / 98 | 6273 / 616 | 45480 / 1250 | 358 | 28 | 16 | 487038 |

At 250 m/s a reduction in total shape casts hides a rise of 38% or 72%
in the most expensive slot by solve count. The peak trial slot moves
from 45 to 43 or 78. At 500 m/s the surviving mass differs by 107 t
under mild attenuation. In both cases the changed geometry produces
a different set of later impacts. A lower count on those paths cannot
establish faster processing of the original crash.

On the ordinary fixed-request schedule the peak trial counts were
177, 159 and 119 at 500 m/s and 57, 109 and 93 at 250 m/s in stock,
mild and slow order. The simulated end times first diverge from stock
at calls 19 and 20 respectively at 500 m/s and 39 for both at 250 m/s.
These runs reproduce the game requests. Their call totals cover
different durations.

### First contact and breakup

The first parked contact was identical in every comparison, including
the two bodies, parts, normal closing speed, impulse and dissipated
energy. At 500 m/s the hit at 0.018687239453 s closed at 411.001 m/s.
At 250 m/s the hit at 0.020681674702 s closed at 205.527 m/s.
The [first transfer](results/transfer.csv) includes 21 simultaneous
constraint rows at each speed and 5,448,887.519 kg before wear. Bulk
loss was 141.059 GJ or 35.394 GJ, matched by the added internal work
allowance. After accounting for support, mass change was zero and the
largest discrepancies were below 9.55 × 10⁻⁸ N s, 9.54 × 10⁻⁶ N m s
and 0.00018 J.

All six parked runs already showed wear at 0.033333333 s. At 500 m/s
stock and mild first shed a fragment 0.694 ms after contact but the
second release already differed. Slow first released at +1.475 ms.
At 250 m/s stock first released after 1.220 ms and both trials after
1.389 ms. In each case the second inter-body start differed from
stock. The natural single-ship flyby first broke at 10.544958610 s on
the ground in all arms. The first ensuing inter-body start had the
same timestamp but closed at 597.545, 351.914 and 319.301 m/s.

Only 8 and 7 material advances at 500 m/s and 4 and 4 at 250 m/s
used the overload law. All were in slot zero, including any retries.
The new fragments quickly fell below the assembly-size gate. There
was still internal drive to transmit on the ordinary law. At 500 m/s
the largest remaining member impulse in the slow arm was 2.840,
1.371 and 0.704 MN s at the first three publications. The effects on
later work came from a changed breakup, with no evidence of metering
the late peak across calls.

### Support-query screen

The [selected samples](results/samples.csv) report the largest
inter-body support depth in metres. These are discrete measurements
of the current support shapes. They do not establish a swept
penetration distance or a missed contact. The first three endpoints,
in mm, occur at 33.333, 50 and 66.667 ms from the simulation origin.

| m/s | Arm | First | Next | Third | Maximum sampled within slot zero |
|---:|---|---:|---:|---:|---:|
| 500 | Stock | 24.53 | 0.073 | 0.050 | 501.1 |
| 500 | Mild | 353.56 | 210.585 | 277.751 | 753.5 |
| 500 | Slow | 71.49 | 0.050 | 0.050 | 694.7 |
| 250 | Stock | 70.60 | 0.050 | 0.050 | 527.5 |
| 250 | Mild | 377.00 | 0.052 | 0.050 | 552.6 |
| 250 | Slow | 428.56 | 0.050 | 0.050 | 540.8 |

The 300 mm screen already fails on some **internal** stock samples.
Both trials also cross it at the **published** 250 m/s endpoint. At
500 m/s mild still shows 278 mm two slots after the first publication.

### Existing stock outlier on the ordinary 500 m/s clock

At 0.541690617701888 s the stock support query reported 4.421738547 m
on tick 32. This is the maximum over the current solids of **all**
body pairs, independent of which pairs generated a start. The screen
retained the depth and epoch. It did not retain the winning feature.
Two [starts](results/outlier-starts.csv) share this epoch.

* Bodies 11 and 12, both part 28, at 43.080 m/s. The
  [roster](results/outlier-topology.txt) identifies a whole S-IC tank
  and the fore section of another S-IC. Their support shapes are
  [axial tank solids](../../../src/contact.rs).
* Bodies 12 and 25, parts 31 and 23, at 0.266 m/s. These are the five
  J-2 cluster and a wing, with engine solids and a box representation
  for the wing.

The nearest [fragment births](results/outlier-births.csv) bracket
the measurement at 0.527032847449 and 0.543303473290 s. The latter
split separates the fore S-IC from body 12 into body 28, **1.613 ms
after** the maximum. There is no simultaneous published birth.
Timing alone cannot tell whether the gap grew during free motion,
a deformation or a correction. A continuing contact need not produce
a fresh start. Assigning the peak to either start would require a
feature witness.
An attempt to read that witness with LLDB on the retained executable
timed out. The six replay files matched after the debugger detached.
No new build was made for this check.

| Tick | End relative to peak (ms) | Endpoint depth (m) | Largest sampled depth in tick (m) |
|---:|---:|---:|---:|
| 31 | −8.008 | 0.000050 | 0.023140 |
| 32 | +8.659 | 1.247060 | 4.421739 |
| 33 | +25.326 | 0.000050 | 1.185332 |
| 34 | +41.992 | 0 | 0.895478 |
| 35 | +58.659 | 0 | 0.000000192 |

The first subsequent publication below 0.1 m is tick 33. Other
internal readings exceed 0.1 m in tick 34. The table bounds
recovery of the global reading at publications only. It does not
measure how long a particular pair overlapped. On the separate
aligned schedule the largest stock support reading was 4.080 m.

### Residual and controls

The [isolated pulse](results/pulse.csv) starts at 32 MN s and
100 MN m s without a cut. It alternates a single interval and 16
subintervals each tick and restores serialized state after tick one.
At tick two, 8.435, 12.537 and 15.943 MN s remained. Delivered plus
retained impulse and couple matched the input to within 10⁻⁶ N s and
10⁻⁶ N m s for twelve ticks. The independent analytical check matched
the remaining fractions to within 10⁻¹⁴. This exercises delivery only.
The real midpoint step separately limits work.

Every guarded arm passed 112 targeted tests and 14 separate T03
stiffness and pulse checks. The pre-existing ignored fleet convergence
test stayed ignored. The 16-member pilot failed the
126.57 m head-on collar test with two bodies where three were required.
With the 20-member guard, all 767 published calls across 14 small pair
and eight ground cases matched the frozen controls on both worker
settings for all three arms. The [control table](results/controls.csv)
gives first transfer, first published crash and split, work peaks and
final digest. Ground rows give mass and published status, with no
inter-body transfer time. The fixture also checks mass to 10⁻⁶ kg,
the slow terrain gap and an intact landing. Pair rows have mass at
transfer in the separate ledger. The 3 m/s trainer contact at 10 ms
kept two bodies. Both 5 mm misses stayed clear.

All [natural replays](results/replay.csv) matched across worker counts
and following a fleet restore, including starts and event batches,
with no time reversal or limit exit. The counts-neutral hash still
changed at tick 0 for both parked cases and 632 for the flyby when
compared to stock. Equal-time runs independently matched their
four-worker published samples. No tests used personal saves.

## What changes

Stock already transmits contact shock to internal motion over a finite
time. Each member carries a force impulse in N s, a couple in N m s
about its own centre, and its remaining allowance in J. Its rigid
velocity and spin have already received the original contact impulse.
In [the trial](candidate.patch) the internal drive relaxes more slowly
during severe overload. The solver still checks each material interval,
updates the actual deforming geometry and stops for the first failure.
This asks whether changing *when* an internal load becomes large enough
to fold a joint spreads the later cuts across calls. A cut already
required by the current motion has no permission to wait.

[The two envelopes](duration.rs) use the same law. Let J be the greatest
magnitude of a pending member force impulse on the current assembly.
The mild threshold K is 8 MN s and the slow threshold is 1 MN s. With
the existing time constant τ of 25 ms, the rules are

```text
dJ/dt = −J/τ             for J ≤ K or fewer than 20 current members
dJ/dt = −(J + K)/(2τ)    otherwise
```

Thus the rate is continuous in J, with excess impulse relaxing on a
50 ms scale. The pilot used a 16-member minimum. That included the
19-member trainer, and both arms changed seven small high-speed pair
histories. The [pilot results](results/pilot.csv) retain those failures.
The revised 20-member gate separates that control from the 21-member
Saturn V. It is specific to this comparison. A small vehicle with many
jets or fixtures can still pass this gate.
These are gameplay choices, with no calibration to a real rocket.
The gate can turn off on a cut. Load applied to another member can
change the common attenuation. Opposing impulses at the same member
can cancel. A pure couple alone cannot enter the slower regime.

During an interval h entirely above K, J + K decays exponentially.
Crossing occurs at 2τ ln((J + K)/(2K)). The remaining impulse at an
endpoint after crossing is K times the ordinary exponential over the
remaining time. Eliminating the logarithm makes both branches use the
same replayable exponential series as the control. Scale all pending
member forces **and** couples by this common residual fraction. Use the
integrated portion for the midpoint solves. An attempted step cannot
spend anything until it is accepted. The outer updater also integrates
only the elapsed time, including early exits. No frame counter, wall
clock, extra amplitude reservoir or second rigid kick enters the law.

As in stock the actual internal work W is limited by the current
allowance B. Over a material interval with delivered fraction q the
remaining allowance is (B − max(W, 0)) × (1 − q). The difference
B − W − B′ is dissipated. Each altered structural response checks
nonnegative remaining work and this ledger to 10⁻¹⁰ times the larger
of 1 J and its input allowance. It also checks that the residual
impulse from its substeps agrees with the analytical elapsed fraction
within 10⁻¹¹. Damage and the ordinary contribution of a cut, a vent,
fold travel or release to a singleton are unchanged. A disappearing
allowance is never added to rigid kinetic energy.

## What is measured

[The private observer](observe.rs) uses the ordinary parked setup and
state hash from [the example](../../../examples/saturn_crash.rs) and
the [shared markers](../crash-records/markers.rs). It records every
published start and the birth epochs of newly indexed fragments.
The topology fingerprint includes owner order, retained joint counts,
editor indices, part types and shell sections. It cannot distinguish
two identical symmetric instances exchanging places. The full state
digest includes more than topology. Damage counts use nonzero and
100% hull wear on current parts. The first damaged tick is the first
publication with such wear. A destroyed fairing can already have
released its panels before that publication.

In [observations](results/observations.csv), `changed_start` and
`changed_release` are zero-based **event** indices. `changed_shape`
and `changed_epoch` are zero-based **slot** indices. Empty means
no difference detected on that comparison. `largest_ns` and
`largest_nms` in the [samples](results/samples.csv) are the largest
remaining magnitudes on any one member. They can belong to different
members and include shocks received after the first impulse.

The ordinary game requests 1/60 s per call and can return early.
In a separate run all three arms target the same sequence of absolute times
from the initial epoch, filling a shortened slot with another request
and adding the work of **all** calls in the slot. This changes the
request history, including floating-point differences in requested
durations. Compare arms within each schedule. The aligned run checks
time agreement to 10⁻¹² s. A publication must advance every ship and
fragment to the same instant and return without a limit exit.

The first transfer ledger samples immediately before delivery and
after the bulk impulses, **before** wear, shape changes and panel
release. Sum mass, linear momentum and angular momentum including
spin about one fixed pilot position. Subtract the support impulse and
its moment. Check the change in rigid and vibrational kinetic energy
plus the solved row losses, less work by the moving support.
Remaining pulse allowance is a limit on internal work already funded by
the loss. Adding it to mechanical energy would double count that loss.
Later samples record the surviving bodies only. Gravity, air, ground,
fuel outflow, explosions and departing matter make this an open system.

Trials, refinements, casts, coupled steps and batches are normal encounter
counters. Solves count entries to the midpoint acceleration solve,
width sums the member counts on those entries, and advances count local
material commits. Loaded is the subset that starts above the trial
threshold. All four diagnostic counts include any advances later
discarded with a wider speculative trial. They measure attempted work
and cannot be summed to obtain a physical history. These counts use
**one** worker on both schedules. With four workers, jobs already
claimed can finish past the stop and be discarded. This made the
attempt counts vary even between two stock runs. The reducer checks
the published encounter counters and physical samples with four
workers too. Peak tick is the first zero-based maximum. Percentiles
use nearest rank.

`depth_m` is the deepest overlap reported by the ordinary support query
on current inter-body solid pairs at the end of a slot. `worst_m` also
samples each step return and the main encounter loop immediately after
piece cuts, when all bodies share the same epoch. `sampled` counts
observations including duplicates. `skipped` counts visits to that
hook with unequal clocks. Internal readings use the serial capture
because the thread-local observer cannot follow an encounter loop
moved to the worker pool. Every four-worker publication is checked
against the corresponding serial depth and physical state samples.
The observer culls by the two hull radii plus
0.5 m. This diagnostic excludes terrain and same-owner surfaces. It
does not sample inside a material solve, the compression fast path or
every cut, and cannot rule out a crossing between samples.
There is no new contact exclusion, skipped impulse, stale shape cache,
altered orbital propagation, save layout or recording model.

## Reproduce on the project Mac

Use game sources from `e786fb05`, the [shared comparison files](../crash-records/)
from `4e203e94` and this directory. Use fresh names for each output. The marker helper
used here has SHA-256
`1056768b11b52abc89fce5827196f2f9e73a55de92792b4060f2ad1ccea6ff4b`.
The frozen `stock.csv.gz` SHA-256 is
`efafcd8240107a168eae1d10d2e83e61a1e767c3674360a311a12a83db98063c`.
If comparison files are in another checkout set `reference` to that
absolute directory.

```sh
set -eu
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
study=benchmarks/encounters/duration
reference=benchmarks/encounters/crash-records
python3 -B "$study/build.py" pin "$reference/markers.rs"
python3 -B "$study/capture.py" pin replay
python3 -B "$study/capture.py" pin stiffness t03
python3 -B "$study/reduce.py" replay report --records "$reference"
diff -r "$study/results" dist/21-crash-duration/report
```

[Build](build.py) copies the crate into a private directory under
`dist/21-crash-duration`, applies just this patch, appends the private
test driver and pins the newly compiled executable before releasing the
primary Cargo lock. The library test profile has desktop disabled.
The [capture](capture.py) uses a fresh process per arm and fixture with
isolated home, data, configuration, cache and temporary directories.
Both schedules run with one and four physics workers. The four-worker
restore run round-trips the ordinary fleet codec on the
first call with both a collision start and a positive pending allowance.
The [reducer](reduce.py) checks every natural marker, ordered contact
start, release and topology record against the serial and restart
runs. It checks the control histories against the frozen ordinary
reference, including each small pair state digest and each ground
snapshot hash. The `pilot` folder uses the 16-member selector only on
the pair fixtures. Its two trial logs must reproduce the original
failure in the collar test. All tests must pass on the revised guard.
Keep assertions enabled. Never time this executable.

The retained local run is under `wt-289f7a3c-a74/dist/21-crash-duration`.
The verified executable `guarded/tests` has SHA-256
`574b7d7ce6049a0d20734dc3bf26f5e7363d74c6d594e7e1d8d5b61eebade5d1`.
The stock outlier inputs are in `replay/stock/serial/500` with
counterparts in `natural/500`, `restore/500` and `aligned/500`.

# Two and three debris workers against four on the M3 Max

**Keep four workers.** Neither smaller pool cleared the 10% p95 target
at either collision speed. With two workers, full p95 improved slightly
but the paired total for 181 steps rose 9.90% at 500 m/s and 5.71% at
250 m/s. With three, both p95s worsened and totals rose 5.24% and 4.63%.
The results use a fresh four-worker baseline and no samples from the
[larger-pool pilot](../pool-scale/README.md).

## Why p95 alone would mislead

- At 500 m/s the two-worker p95 gain changed sign with launch order.
  Warm p95 slowed 5.45%, and tick 33 took 5.35% longer. All 36 runs
  peaked at tick 32 and missed 16.67 ms there. Launch 095 also missed
  at tick 33 with two workers (16.7492 ms). Launch 001 with three
  workers took 20.2452 ms on the opening step. Both observations stay
  in the primary results.
- At 250 m/s two workers improved full p99 by 8.05%, yet warm p99
  regressed 9.46%. The nearest-rank p99 is the second slowest step
  for both 181 and 151 calls. Removing ticks 0–29 shifts that rank
  from tick 45 to 118 in every two- and four-worker comparison.
  Median tick 118 rose from 4.739 to 5.182 ms. Three workers also
  lost 6.76% on warm p99. Both configurations exceeded the 5% fixed
  regression limit on tick 169. No step exceeded 16.67 ms at this speed.
- The [post-run peak check](peaks.py) found two exceptions to the
  usual peak positions at three workers. Tick 45 replaced tick 0 in
  250 launch 007 (7.0498 ms), and tick 633 replaced tick 760 in
  flight launch 092 (9.8668 ms). Flight tick 633 medians were 9.214,
  9.362 and 9.445 ms at two, three and four respectively. No flight
  miss occurred. These location checks are descriptive.

## Paired savings

Positive values mean a faster step with the smaller pool. The
[plan](PLAN.md) froze the [order](order.csv), screening rules and
statistics at `60293b7d71ab55094fd2fbda26a0c28940c97cc5`.
Savings are median within-block percentages against four. Intervals
use 10,000 whole-block bootstrap draws. Each relative order includes
six of 12 blocks, with or without the other worker count in between.

| Case | Workers | Full p95 % [95%] | Four first % | Smaller first % | Full p99 % [95%] |
|---|---:|---:|---:|---:|---:|
| 500 | 2 | 2.94 [-0.29, 3.52] | -0.29 | 3.39 | -5.35 [-7.39, -2.30] |
| 500 | 3 | -1.60 [-3.74, -1.27] | -3.21 | -1.56 | -4.42 [-4.80, -3.42] |
| 250 | 2 | 2.12 [-0.57, 3.23] | 1.76 | 2.12 | 8.05 [6.38, 9.31] |
| 250 | 3 | -2.98 [-5.27, -2.13] | -3.14 | -2.79 | -2.07 [-3.65, -0.36] |
| fly | 2 | 0.06 [-1.16, 0.52] | 0.29 | -0.56 | 0.64 [-0.73, 2.10] |
| fly | 3 | 0.16 [-0.45, 0.33] | 0.29 | 0.00 | -0.28 [-1.34, 1.13] |

## Step wall time in milliseconds

Percentiles, totals and peaks are medians across 12 processes.
Warm starts at tick 30 and can still include lazy pool creation.
The last columns show actual maxima and strict counts over the two
budgets across all 12 runs. Full and warm rows overlap.

| Case | Range | Workers | p50 | p95 | p99 | Total | Peak | Worst @ tick | >16.67 / >33.33 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 500 | full | 2 | 1.850 | 6.572 | 16.060 | 490.999 | 23.115 | 23.9824 @ 32 | 13 / 0 |
| 500 | full | 3 | 1.750 | 6.893 | 15.970 | 467.782 | 23.419 | 24.1065 @ 32 | 13 / 0 |
| 500 | full | 4 | 1.614 | 6.751 | 15.317 | 445.991 | 22.927 | 23.8432 @ 32 | 12 / 0 |
| 500 | warm | 2 | 1.763 | 6.539 | 16.060 | 387.858 | 23.115 | 23.9824 @ 32 | 13 / 0 |
| 500 | warm | 3 | 1.612 | 6.473 | 15.938 | 357.974 | 23.419 | 24.1065 @ 32 | 12 / 0 |
| 500 | warm | 4 | 1.475 | 6.179 | 15.317 | 333.428 | 22.927 | 23.8432 @ 32 | 12 / 0 |
| 250 | full | 2 | 1.193 | 3.321 | 6.276 | 250.734 | 7.339 | 7.5473 @ 0 | 0 / 0 |
| 250 | full | 3 | 1.113 | 3.493 | 7.011 | 248.227 | 7.353 | 7.9595 @ 0 | 0 / 0 |
| 250 | full | 4 | 1.014 | 3.358 | 6.851 | 236.860 | 7.360 | 7.9827 @ 0 | 0 / 0 |
| 250 | warm | 2 | 1.292 | 3.321 | 5.182 | 223.866 | 6.276 | 6.5509 @ 45 | 0 / 0 |
| 250 | warm | 3 | 1.201 | 3.493 | 5.080 | 218.454 | 7.011 | 7.2185 @ 45 | 0 / 0 |
| 250 | warm | 4 | 1.107 | 3.358 | 4.739 | 206.956 | 6.851 | 6.9563 @ 45 | 0 / 0 |
| fly | full | 2 | 0.041 | 1.244 | 2.044 | 411.247 | 9.667 | 10.1305 @ 760 | 0 / 0 |
| fly | full | 3 | 0.041 | 1.245 | 2.084 | 414.696 | 9.643 | 10.2903 @ 760 | 0 / 0 |
| fly | full | 4 | 0.041 | 1.245 | 2.083 | 415.007 | 9.675 | 10.0780 @ 760 | 0 / 0 |
| fly | warm | 2 | 0.042 | 1.248 | 2.306 | 410.524 | 9.667 | 10.1305 @ 760 | 0 / 0 |
| fly | warm | 3 | 0.041 | 1.262 | 2.305 | 413.971 | 9.643 | 10.2903 @ 760 | 0 / 0 |
| fly | warm | 4 | 0.041 | 1.260 | 2.303 | 414.286 | 9.675 | 10.0780 @ 760 | 0 / 0 |

## Fixed steps

Each duration is the median in ms over the full 12 runs. The last
two columns give paired savings relative to four workers.

| Case | Tick | Four | Two | Three | Two % [95%] | Three % [95%] |
|---|---:|---:|---:|---:|---:|---:|
| 500 | 32 | 22.927 | 23.115 | 23.419 | -1.57 [-3.83, 1.73] | -2.44 [-3.36, -0.98] |
| 500 | 33 | 15.317 | 16.060 | 15.938 | -5.35 [-7.39, -2.30] | -4.35 [-4.66, -2.94] |
| 250 | 0 | 7.360 | 7.339 | 7.353 | -0.71 [-1.03, 2.00] | -0.19 [-2.20, 0.93] |
| 250 | 45 | 6.851 | 6.276 | 7.011 | 8.05 [6.38, 9.31] | -2.07 [-3.66, -0.36] |
| 250 | 47 | 1.681 | 1.627 | 1.737 | 1.79 [0.51, 6.42] | -3.54 [-5.77, -0.77] |
| 250 | 101 | 3.924 | 3.642 | 4.049 | 7.39 [5.11, 9.12] | -2.89 [-5.42, -2.03] |
| 250 | 102 | 3.623 | 3.379 | 3.706 | 6.68 [3.86, 9.10] | -2.23 [-3.14, -0.67] |
| 250 | 169 | 1.607 | 1.870 | 1.737 | -18.33 [-20.09, -11.47] | -8.58 [-10.82, -7.41] |
| fly | 760 | 9.675 | 9.667 | 9.643 | 0.05 [-1.79, 0.69] | 0.29 [-0.27, 1.36] |

[Complete paired estimates](summary.csv) include both orders and 95%
intervals for full and warm ranges, totals, peaks and fixed ticks.
Count differences are four minus smaller. [Process values](process.csv)
include each maximum location and [aggregates](aggregate.csv) give
absolute misses and totals.

## Verification and limits

- Only ASTRAL_PHYSICS_THREADS varied beyond fresh private directories.
  The [ordinary Moon release](../lunar/builds.sha256) SHA-256 was
  `cba058522acc96dd1d19233b260d01d4274fb8ea30bd8c9954ea5621ce9eb5b0`.
  [Identity checks](identity.json) matched the retained example and
  linked library fingerprints, default desktop features, empty extra
  rustflags, original release build log and unchanged b7be6886 game
  inputs through 3f3036ce. No build or scheduler change was made.
- All three cases matched every [Moon digest and work row](../lunar/parity.csv)
  in fresh serial, two-, three- and four-worker controls. The 12 trace
  children included saved state for every ship, debris, transient contact
  starts and encoded terrain. Twelve separate unscored work runs checked
  epoch, motion, status and counters. The driver asserts all ships and
  fragments reach the same instant. No event or work discrepancy appeared
  at those boundaries. This does not exhaustively check substep order,
  low-speed fixtures, saves or the full mission. Contact rules, models
  453/454 and orbital physics are unchanged.
- The Mac reported 14 active CPUs (10 performance, 4 efficiency).
  Darwin proc_pidinfo observed main plus exactly 0, 2, 3 or 4 named
  debris workers in each untimed trace case. This verifies pool size
  outside timing. Actual simultaneous execution and affinity remain
  unmeasured. The pool can start after the first 30 calls.
- The exclusive series ran 11:17:00–11:17:42 UTC Dec 29 2026.
  The final preflight and postflight samples showed 93.1% and 92.22%
  idle, AC power, no thermal warnings and 2 GiB free. Pre/post identities
  matched. All 56,232 timed work rows across 108 new processes passed,
  without replacement. Durations measure Flight::step including in-step
  startup, excluding launch, printing and rendering. No FPS claim follows.
  The [validation standard](../../../design/validation.md) for a performance
  decision calls for 30 blocks and 10,000 warm frames per core workload.
  This pilot has 12 blocks and 1,812 warm parked calls per speed and arm.

## Reproduce offline

[Raw archive](evidence.zip) SHA-256
`893870946354c43afd207731bd7b337d418a156f39050ee5898b17703040c3de`.
The archive includes all scored and control rows, stderr, references,
thread snapshots, host summaries and run order log. [prepare.py](prepare.py)
checks the [prior harness inputs](inputs.sha256) and creates a new
directory with the exact [adapted method](method.sha256). The tests,
launch code and reducer are regenerated without touching prior evidence.
Python 3.15.2 was used for both identical reductions.

```sh
set -eu
d=benchmarks/encounters/pool-small
out=$(mktemp -d)
m="$out/method"
python3 -B "$d/prepare.py" "$m"
(cd "$m" && shasum -a 256 -c -) < "$d/method.sha256"
python3 -B "$m/test_study.py"
unzip -q "$d/evidence.zip" -d "$out/raw"
python3 -B "$m/reduce.py" "$out/raw" "$out/results"
python3 -B "$m/verify.py" "$out/raw" "$out/results"
python3 -B "$d/peaks.py" "$out/raw"
for name in aggregate process summary; do
  cmp "$d/$name.csv" "$out/results/$name.csv"
done
```

The original host worktree is
`/private/tmp/astral-23-pool-small-3f3036ce-99b`. It retains all
`target/small` inputs, generated scripts, original preflight and postflight,
launch logs, controls and both reductions. In that fresh target we used
`python3 -B "$d/prepare.py" target/small/method`, then the generated
`host.py` to pin identity, `check.py` to record controls and `run.py check`
to verify readiness. Only after exclusive clearance and live pmset,
df, top and ps checks did we use
`python3 -Bu target/small/method/run.py reserved 2026-12-29T11:17:00+00:00`
with stdout and stderr captured in `target/small/series/run.log`.
The generated `bundle.py target/small` archived the results after
postflight. Use the offline commands for review.

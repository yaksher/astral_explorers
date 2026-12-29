# Four, six and eight debris workers on Apple silicon

**Keep four workers.** Increasing the pool lost every full-run p95
comparison at both parked speeds, in all 12 blocks. Six workers raised
p95 by about 15% and eight raised it by about 24%. The slower steps
clustered around breakup. At 500 m/s all three pools exceeded 16.67 ms
on tick 32 in every run. Six and eight also exceeded it on tick 33 in
every run. The first eight-worker launch spent 19.3868 ms on tick 0,
the only other miss. It stays in the primary result.

## Paired estimates

The [plan](PLAN.md) froze 12 complete blocks at
`e566a812ef8a28cadcec802376fab43c56d4530d`. Savings are the median
of 100 × (1 − larger pool / four) within blocks. Negative means slower.
Brackets give 95% intervals from 10,000 whole-block bootstrap resamples.
Order columns are p95 savings across the six blocks with four first
relative to the candidate and the six with the candidate first. Every
permutation of all three pool sizes occurred twice per case.

| Case | Workers | Full p95 % [95%] | Four first % | Larger first % | Full p99 % [95%] |
|---|---:|---:|---:|---:|---:|
| 500 | 6 | -15.31 [-16.51, -14.94] | -15.11 | -16.49 | -19.76 [-21.24, -18.46] |
| 500 | 8 | -24.10 [-25.55, -23.31] | -23.97 | -24.58 | -25.33 [-27.33, -24.36] |
| 250 | 6 | -15.62 [-16.48, -14.57] | -15.84 | -15.62 | -5.51 [-8.28, -2.86] |
| 250 | 8 | -23.63 [-24.47, -22.94] | -23.21 | -24.12 | -2.59 [-6.93, -1.67] |
| fly | 6 | -2.82 [-3.61, -1.48] | -2.57 | -2.99 | -3.18 [-4.35, -1.35] |
| fly | 8 | -4.30 [-5.76, -3.10] | -4.66 | -4.28 | -8.63 [-9.61, -6.39] |

Both relative orders point the same way at p95. The full 250 p99
loss at eight workers looks smaller than at six. That rank is the
second-slowest step of 181. The slowest tick changes from 0 in 11
of 12 four-worker runs to 45 in 11 of 12 at six and all 12 at eight.
Removing the first 30 calls leaves warm 250 p99 losses of 15.76%
and 27.08%. At 500 the peak never moved from tick 32. In flight,
tick 760 accounted for every four-worker peak and 11 of 12 peaks
per larger pool. Tick 633 accounted for the remaining two.

## Wall time in milliseconds

Each percentile, total and peak is the median of the 12 process
statistics. Warm starts at tick 30 and may still include pool creation.
The last two columns show the actual maximum and strict counts above
16.67 / 33.33 ms across the 12 runs. Full and warm rows overlap.

| Case | Range | Workers | p50 | p95 | p99 | Total | Peak | Worst @ tick | Misses |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 500 | full | 4 | 1.607 | 6.748 | 15.262 | 442.909 | 22.827 | 23.3421 @ 32 | 12 / 0 |
| 500 | full | 6 | 1.736 | 7.770 | 18.344 | 497.713 | 27.923 | 28.7915 @ 32 | 24 / 0 |
| 500 | full | 8 | 1.809 | 8.400 | 19.212 | 526.984 | 30.114 | 30.8876 @ 32 | 25 / 0 |
| 500 | warm | 4 | 1.474 | 6.164 | 15.262 | 332.436 | 22.827 | 23.3421 @ 32 | 12 / 0 |
| 500 | warm | 6 | 1.572 | 6.918 | 18.344 | 368.335 | 27.923 | 28.7915 @ 32 | 24 / 0 |
| 500 | warm | 8 | 1.633 | 7.310 | 19.212 | 385.521 | 30.114 | 30.8876 @ 32 | 24 / 0 |
| 250 | full | 4 | 1.018 | 3.388 | 6.867 | 237.589 | 7.099 | 7.9713 @ 0 | 0 / 0 |
| 250 | full | 6 | 1.122 | 3.924 | 7.266 | 265.656 | 7.795 | 8.0857 @ 45 | 0 / 0 |
| 250 | full | 8 | 1.170 | 4.222 | 7.056 | 288.910 | 8.897 | 9.2518 @ 45 | 0 / 0 |
| 250 | warm | 4 | 1.106 | 3.388 | 4.729 | 207.719 | 6.867 | 7.3617 @ 45 | 0 / 0 |
| 250 | warm | 6 | 1.232 | 3.924 | 5.506 | 232.400 | 7.795 | 8.0857 @ 45 | 0 / 0 |
| 250 | warm | 8 | 1.262 | 4.222 | 6.022 | 253.061 | 8.897 | 9.2518 @ 45 | 0 / 0 |
| fly | full | 4 | 0.040 | 1.237 | 2.065 | 408.733 | 9.341 | 10.0112 @ 760 | 0 / 0 |
| fly | full | 6 | 0.041 | 1.269 | 2.134 | 417.264 | 9.408 | 9.9292 @ 760 | 0 / 0 |
| fly | full | 8 | 0.041 | 1.288 | 2.223 | 420.385 | 9.371 | 9.8840 @ 633 | 0 / 0 |
| fly | warm | 4 | 0.041 | 1.248 | 2.228 | 407.992 | 9.341 | 10.0112 @ 760 | 0 / 0 |
| fly | warm | 6 | 0.041 | 1.278 | 2.190 | 416.522 | 9.408 | 9.9292 @ 760 | 0 / 0 |
| fly | warm | 8 | 0.041 | 1.308 | 2.262 | 419.600 | 9.371 | 9.8840 @ 633 | 0 / 0 |

## Fixed ticks

Each duration is the median across all 12 runs in ms. The final two
columns are paired percentage savings relative to four.

| Case | Tick | Four | Six | Eight | Six % [95%] | Eight % [95%] |
|---|---:|---:|---:|---:|---:|---:|
| 500 | 32 | 22.827 | 27.923 | 30.114 | -21.60 [-23.13, -19.85] | -31.98 [-33.26, -30.30] |
| 500 | 33 | 15.262 | 18.344 | 19.212 | -19.76 [-21.24, -18.46] | -24.94 [-27.33, -24.31] |
| 250 | 0 | 7.099 | 7.266 | 7.056 | -0.14 [-2.59, 1.77] | 0.43 [-0.34, 1.66] |
| 250 | 45 | 6.867 | 7.795 | 8.897 | -12.42 [-16.31, -8.99] | -30.02 [-31.66, -27.22] |
| 250 | 47 | 1.676 | 1.938 | 2.233 | -13.49 [-20.05, -11.24] | -30.92 [-39.61, -28.47] |
| 250 | 101 | 3.913 | 4.458 | 4.844 | -14.45 [-15.17, -9.57] | -23.20 [-24.47, -19.40] |
| 250 | 102 | 3.595 | 4.180 | 4.343 | -15.08 [-16.55, -11.65] | -19.99 [-21.43, -18.67] |
| 250 | 169 | 1.612 | 1.874 | 1.930 | -16.63 [-20.53, -13.58] | -20.60 [-22.55, -18.76] |
| fly | 760 | 9.341 | 9.408 | 9.371 | 0.05 [-0.93, 2.22] | 0.07 [-0.40, 2.51] |

Neither larger pool met the 10% p95 target. Both exceeded the
5% p99 and fixed-tick loss limits. The flight peak changed little,
but eight workers also raised flight p99 by 8.63%. The
[fragment loop](../../../src/debris_parallel.rs) claims jobs under a
mutex, joins pending work and can undo claims beyond a stop. The pilot
cannot attribute the losses among synchronization, work distribution
or core scheduling. Matching public work counts does not establish
equal speculative work inside a trial.

## Eligibility and scope

- The [Moon example](../lunar/builds.sha256) at
  `cba058522acc96dd1d19233b260d01d4274fb8ea30bd8c9954ea5621ce9eb5b0`
  matches the original release identity log. [Host checks](host.py)
  linked the retained example and library Cargo fingerprints by the
  dependency hash. Default desktop features and empty extra rustflags
  agree. The [original commands](../lunar/reproduce.md), release profile
  and [tree IDs](identity.json) document build provenance. There was no
  compile, instrumentation, profile change or relink for this study.
  The retained game tree matched both b7be6886 and 750d4828 for the
  checked paths, including models 453/454.
- On this M3 Max the OS exposed 14 active CPUs, ten performance and
  four efficiency cores. [Untimed sampling](check.py) queried Darwin
  proc_pidinfo only on our own trace children. All three workloads
  exposed main plus zero, four, six or eight named debris threads for
  settings 1, 4, 6 or 8 respectively. This verifies instantiated pools.
  It cannot determine per-core occupancy or how much time workers
  spent active. The pool starts lazily at ten unparked fragments.
  The [earlier debris study](../../../tracker/23.md#parallel-debris-advancement)
  and [mission replay](../../mission/README.md) are separate evidence.
  Playback job count is independent of this within-flight setting.
- Twelve fresh trace processes and twelve unscored work processes
  matched the [reference rows](../lunar/parity.csv). The [driver](../../../examples/saturn_crash.rs)
  asserts equal reached clocks across ships and debris. The state
  digest includes contact starts, terrain and fragment state. The
  corresponding untraced rows include epoch, status, motion and work
  counters. We compare the printed fields exactly, not internal
  trajectories between publication boundaries.
- The first reservation was deferred before any timed launch pending
  clearance. After both peers stood down, a fresh preflight found AC
  power, normal thermal status and 2.6 GiB free. The [ordered](order.csv)
  108 launches ran Dec 29 2026 11:07:00–11:07:43 UTC. Postflight ended
  at 11:07:46 with 2.6 GiB free. Final idle samples were 92.10% and
  93.85%. Identities and controls passed before and after. All 56,232
  scored rows matched outside step duration. No repeats or dropped rows.
- The wall clock encloses Flight::step, including any in-step pool startup.
  Process creation, CSV printing, rendering and interactive pacing are
  outside it. Strict 16.67 and 33.33 ms counts describe these calls.
  The driver's stderr uses its own budget. No FPS, full mission replay,
  save restore or cross-hardware conclusion follows. Twelve blocks and
  1,812 warm parked calls per speed and setting fall below the
  [validation target](../../../design/validation.md). This pilot rejects
  enlarging the pool here, without identifying a global optimum.

## Recheck without launching the game

[Evidence](evidence.zip) SHA-256
`d1952b42db7c4518d9bcc9c4674b17b98498eb86f2cc8fee8d7025e2db39aa3f`
contains all raw stdout rows and stderr, references, control snapshots,
host summaries and launch log. The original worktree at
`/private/tmp/astral-23-pool-scale-750d4828-99b` retains unfiltered
preflights, postflight and all study outputs under `target/pool`.
[Process statistics](process.csv), [aggregate maxima and misses](aggregate.csv)
and [all paired estimates and order intervals](summary.csv) reproduced
byte-for-byte from this archive. Count deltas are four minus candidate.
Use Python 3.15.2 as on the original host.

```sh
set -eu
d=benchmarks/encounters/pool-scale
out=$(mktemp -d)
unzip -q "$d/evidence.zip" -d "$out/raw"
python3 -B "$d/test_study.py"
python3 -B "$d/reduce.py" "$out/raw" "$out/results"
python3 -B "$d/verify.py" "$out/raw" "$out/results"
for name in aggregate process summary; do
  cmp "$d/$name.csv" "$out/results/$name.csv"
done
```

The original host procedure used `python3 -Bu "$d/check.py"` with stdout
and stderr in `target/pool/check.log`, then `python3 -B "$d/run.py" check`.
After the exclusive grant, live checks used pmset, df, top and ps,
recorded in `target/pool/series/preflight.log`. The single command
`python3 -Bu "$d/run.py" reserved 2026-12-29T11:07:00+00:00` wrote both
streams to `target/pool/series/run.log`. After postflight,
`python3 -B "$d/bundle.py" target/pool` archived the evidence without
unrelated process names. The launch path requires fresh private
directories and a reserved window. Use the offline commands above
to review these results.

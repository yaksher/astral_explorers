# Smaller debris pools · 23-pool-small

Independent pilot at 3f3036ce99c75f02c906360bfbc72d18be3f9215.
The [prior screen](../pool-scale/PLAN.md) applies unchanged except for
worker counts 2/3/4, control counts 1/2/3/4, new seed 231234, new paths
and later reserved window. No earlier timings enter. A new four-worker
process in every comparison is the baseline. [prepare.py](prepare.py)
verifies [read-only harness inputs](inputs.sha256) then writes the
adapted method under target/small. The exact same [release](identity.json)
is used in every child. No builds, scheduler changes, instrumentation,
GPU work or default changes.

- Use only ordinary b7be6886 saturn_crash cba05852 on the same Mac.
  Check tree parity, library and example fingerprints, CPU availability,
  named pool size on untimed traces, plus exact published state digests
  and independent work against all 1,562 [Moon rows](../lunar/parity.csv).
  Keep the [child environment](../pool-scale/host.py) with fresh private
  home, working directory and tmp each time. Vary only ASTRAL_PHYSICS_THREADS.
- [Order](order.csv) SHA-256
  `4dbc8270f9f35bfd0d01e7aeca1b5148b2df827dfa101a75eea6104891a382d0`.
  Random(231234) in Python 3.15.2 shuffles a doubled list of all six
  case permutations, then the doubled six worker permutations per case.
  Twelve whole blocks, 108 untraced processes. Main must grant exclusive
  clearance. Check live idle, processes, thermals, power and free space
  before and after. Guard 1 GiB host free, 100 s internal cap including
  final identity checks. Stop on any failure, mismatch or interference.
  Preserve every launch and failed preflight, with no replacements,
  trimming, calibration, restarts or interim analysis.
- Score the printed Flight::step wall ms, full first and warm excluding
  only the first 30 rows, separately at parked 500 and 250 (181 each)
  and fly 120 (1,200). Report nearest-rank p50/p95/p99 per process,
  sum, actual max and earliest index, strict counts >16.67 and >33.33 ms.
  Compare zero-based 500 ticks 32/33, 250 ticks 0/45/47/101/102/169,
  flight 760 and identify any new peak positions. Keep all startup rows.
- Use [the same reduction](../pool-scale/reduce.py) for two and three
  separately against four. Median paired savings 100 × (1 − other/four)
  or four minus other for counts. Overall and by relative order, give
  95% whole-block bootstrap intervals, sorted ranks 250 and 9,750 of
  10,000 draws with seed 9959. Flag worse peaks, totals, misses, order
  effects or uncertainty. Require ≥10% full p95 savings at each parked
  speed and positive in both orders, no >5% full or warm p99 loss on
  any case and no >5% fixed-row median regression. This pilot can only
  identify a candidate for further testing. Retain four on ambiguity.
  No full-frame or tail acceptance under [validation](../../../design/validation.md).

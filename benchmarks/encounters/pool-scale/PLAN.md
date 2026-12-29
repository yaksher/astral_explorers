# Debris worker count pilot · 23-pool-scale

Only change ASTRAL_PHYSICS_THREADS. No scheduler, binary or data changes.
Use the ordinary Moon release example at [the pinned path](identity.json).
Compiled from b7be6886 with the same game inputs at 750d4828, it uses
default desktop features, release ThinLTO and one codegen unit. The
retained example and library fingerprints record no extra rustflags.
This is distinct from the held overlap comparison.

[host.py](host.py) fixes the environment. Empty private HOME, CFFIXED_USER_HOME
and TMPDIR for each launch, empty ASTRAL_KSP_PARTS and the original
content/parts.toml as ASTRAL_STOCK_PARTS. The child starts in that
launch's private directory. No affinity pinning. Verify independent
Mac active CPU counts and named debris threads outside timing, using
only the trace children. Compare their state rows and separate unscored
work runs for 1, 4, 6, 8 against [Moon histories](../lunar/parity.csv)
and require exact agreement outside step_ms. Check source, flags,
binary, controls and order before and after timing.

## One exclusive series

[Order](order.csv) SHA-256
`2ed9ce6cf424fb7c8dabc6374e4eebe46e2e355969071612352ff5e9cbe641db`.
Python 3.15.2 Random(231268) shuffles all six case permutations twice
as a 12-entry list, then independently shuffles the doubled six worker
permutations per case. Each block has three consecutive fresh processes
per case. Score 108 untraced launches only. No observer, calibration,
warmup launches, replacement, trimming, interim analysis or restarts.
Require main's exclusive grant, live quiet host checks, nominal thermal
and power status and >1 GiB free. Allow 100 s total including final checks.
Stop and retain partials on any control, resource, identity, window,
validation or process failure. Record preflight and postflight separately.

Use the driver wall time around Flight::step, as printed to 0.0001 ms.
Keep every row of parked 500 181, parked 250 181 and fly 120 1200.
Full is primary. Warm omits only rows 0–29 to inspect later behavior.
Pool startup can occur later, especially during flight. Keep zero-based
500 rows 32/33, 250 rows 0/45/47/101/102/169 and fly 760 separately.
Compute nearest-rank process p50/p95/p99, sum, peak with earliest index,
and strict counts above 16.67 and 33.33 ms. Report actual worst and
aggregate misses too. For each candidate vs four, median paired percent
savings 100 × (1 − candidate/four), or four minus candidate for counts.
Resample whole matched block observations 10,000 times with replacement
(Random seed 9959), using sorted ranks 250 and 9750 for 95% intervals.
Show all pairs and both relative orders, including a third process between
the two when assigned. [Reducer](reduce.py) fixes the draw sequence.

## Screen only

Consider further study only if full p95 saves ≥10% for **each** parked
case, positive in both relative orders, with no >5% full or warm p99
loss on any case or >5% fixed-row median regression. Flag any worse
peak, total, miss count, broad uncertainty or order sensitivity. Keep
four on weak or ambiguous evidence. No default changes. This pilot
cannot establish tails or satisfy the [validation](../../../design/validation.md)
decision requirements of 30 independent paired blocks and 10,000 warm
frames per core workload. Neither CPU sums nor complete frame times,
presentation, mission playback, checkpoint restores or GPU work are
measured here.

# 23-opening-alloc screening rule

Use the game tree at `525f8ccf`, model 457, in a private source archive.
Keep the [copy analysis](../copy-targets/) at `6b190fb2` as an immutable
reference. Recheck all 181 natural requests and common targets at both
parked speeds on one and four workers. Sum every call to the same target
before ranking or aggregating, including shortened common retries.
The [saved ranks](../copy-targets/ranks.csv) select the two largest
positive trial counts and separately the two largest positive cast counts
in each first-181 window. Break ties toward the earlier zero-based tick.

| Schedule | Trials | Casts | Primary union |
|---|---|---|---|
| Natural 500 | 31, 39 | 0, 32 | 0, 31, 32, 39 |
| Common 500 | 31, 32 | 31, 33 | 31, 32, 33 |
| Natural 250 | 0, 64 | 0, 1 | 0, 1, 64 |
| Common 250 | 80, 65 | 0, 1 | 0, 1, 65, 80 |

All four unions already include every positive tie at each cutoff.
Check the inclusive selection independently. Keep each schedule separate.
Report the four unions combined once per worker count, deduplicating
only within a schedule. Also report 500 targets 0, 31, 32, 39 and 250
targets 0, 1, 64, 65, 80 individually on both schedules.

Count allocation and zeroed allocation calls plus reallocation calls.
Requested bytes include the full new size on growth. Keep each growth
count and requested byte total separately. Denominators are the entire
step over selected targets including workers, untagged activity, resets
and discarded trials. A site is one buffer at a stable source location
across outcomes, never a union of sibling buffers. Count nested scopes
only at their innermost site, and recover inclusive phases by summation.
Check retained and peak capacity. Exclude owned state, already retained
workspace, storage model changes and earlier temperature-vector and
delayed-copy experiments from the reusable scratch candidates.

Prototype one site only if that same reusable scratch reaches at least
20% of calls or requested bytes on both worker counts for the same
measure and primary union. Also check the combined fraction. Otherwise
stop after the negative evidence. A positive screen requires a separately
pinned candidate, bounded retained capacity, at least 50% reduction at
the site and a net whole-step reduction. Require identical epochs, work,
ordered events, state and terrain at both settings, plus fly, slow and
8 km/s controls. No result reuse, scheduling change, timing or deployment.

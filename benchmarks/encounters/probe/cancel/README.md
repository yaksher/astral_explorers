# Stopping work after a higher-priority report · 23-probe-cancel

**Further observation only.** On parked 500 m/s tick 32 the equal-cost
replay exposes **1.578–1.629 diagnostic ms** across three recordings. Keeping
even the timestamps of reports that would disappear leaves **1.200–1.273 ms**,
close to the exploratory estimate. Both clear the [frozen](plan.md) 1 ms
screen. Actual poll times, memory visibility, cleanup cost and full scratch
state are absent. The evidence gives no positive lower bound on savings.
No game changes, builds, timing trials or release performance claims.

## Which result can be discarded?

[Newest](../../../../src/debris_parallel.rs#L54) hands out decreasing slot
numbers under a lock. The first interruption closes claims. Only an already
claimed job below a **reported** slot can stop at the start of a further
[segment](../../../../src/debris.rs#L1080). A report from slot h proves that
the final maximum is at least h. All pending higher slots still run and may
supersede h. Discarding i < h cannot remove that maximum or reopen the
queue. This argument needs only a same-batch prefix. An older prefix may
miss work. Reading a different batch's stop could corrupt the result.

In trace1, tick 32, trial 1193, probe 1162, slot 8 reports at 170230709 ns.
That cannot cancel slot 9. Slot 11 reports at 170231292 ns. The equal-cost
model first sees it on slot 9 at 170235767 ns after two of ten segments.
Slot 9's own later interruption disappears. Slot 11 still wins, returning
the original rejection duration. Slots 6–10 are restored, 0–5 were untouched.
The 57,233 ns exposure in this example falls to zero if all report endpoints
stay fixed. [Event rows](events.csv) retain every equal-cost affected or
contested probe at the focus ticks. Each cut gives slot/tag/authorizing
report slot/completed segments/total segments/discarded worker ns. When
multiple reports qualify, the earliest sufficient witness is recorded.

The scratch replay writes a poison marker for partial results. It restores
the entire claimed range below the selected stop before comparing every
slot against a separate serial walk, including higher completions and the
stop. It checks the reported maximum, the original selected index, paired
onset, absolute earlier time or rejection duration, untouched prefix and
all source or job records available to a [refinement](../../../../src/intercraft.rs#L2454).
A discarded job contributes no report even if its partial time is short.
Routing it through the stock time comparison would be incorrect. Complete
batches have no trigger. The [caller](../../../../src/intercraft.rs#L3821)
also uses other passes. Solo, serial and [Oldest](../../../../src/debris.rs#L1741)
stay unchanged. Oldest lacks individual ledger rows and is excluded by
construction and a negative test.

## Results

Elapsed exposure in diagnostic ms, from the same capture in each column.
Histories sum within-probe changes over all 181 parked or 1,200 fly ticks.
Zero-based ticks. No effect is assigned to intervening work.

| Speed and ticks | trace1 | trace2 | work |
|---|---:|---:|---:|
| 500 all | 7.881 | 7.876 | 8.115 |
| 500 / 32 | 1.629 | 1.584 | 1.578 |
| 500 / 33 | 0.591 | 0.617 | 0.594 |
| 250 all | 2.289 | 2.194 | 2.349 |
| 250 / 0 (43 serial) | 0 | 0 | 0 |
| 250 / 45 (no probes) | 0 | 0 | 0 |
| 250 / 47 (no probes) | 0 | 0 | 0 |
| 250 / 101 | 0.282 | 0.227 | 0.266 |
| 250 / 102 | 0.237 | 0.202 | 0.230 |
| 250 / 169 | 0.017 | 0.014 | 0.016 |
| Fly 120 all (3,263 serial) | 0 | 0 | 0 |

| 500 / 32 sensitivity | trace1 | trace2 | work |
|---|---:|---:|---:|
| Instantaneous ceiling, ms | 1.844 | 1.819 | 1.773 |
| Equal, worker sum ms | 2.995 | 2.960 | 2.909 |
| Equal, hold every report endpoint ms | 1.273 | 1.200 | 1.213 |
| Equal, 500 ns visibility lag ms | 1.616 | 1.569 | 1.562 |
| Equal, 2,000 ns visibility lag ms | 1.534 | 1.498 | 1.471 |
| Double first segment ms | 1.591 | 1.549 | 1.530 |
| Double last segment ms | 1.616 | 1.595 | 1.562 |
| Stale through join ms | 0 | 0 | 0 |
| Equal, discarded jobs / suppressed reports | 141 / 14 | 139 / 17 | 143 / 15 |
| Affected probes / earlier joins | 73 / 62 | 71 / 63 | 72 / 64 |
| First differs from selected | 8 | 6 | 7 |
| Baseline polls / reached | 4,980 / 4,384 | 4,973 / 4,373 | 4,988 / 4,396 |
| Serialized break-even ns per poll | 327.0 | 318.5 | 316.4 |

All 179 probes at 500/32 count. The 79 complete batches alone contribute
1,616 baseline polls. The three earlier returns and 97 rejections add
1,808 on required higher jobs, 217 on winners and 1,332–1,347 on restored
claims. Six discarded jobs per capture fall in probes that could require
simultaneous refinement. One per capture requires a later report to qualify.
Dividing elapsed exposure by **all** original additional iterations charges
even skipped polls as serial overhead. The full histories give only
86.9–89.3 ns/poll at 500 and 62.7–67.1 at 250. At 250/169 the threshold
falls to 25.0–30.5 ns. A complete probe alone has no upside. These thresholds
ignore any further fixed cost or disruption to other workers.

## Clocks and limits

* The [collector](../ledger/inject.py) counted segments after any shortened
  trajectory retry. It recorded no clock there. Use N−1 possible loop entries,
  even when replanning consumed no simulated time. A tied poll misses the
  report. The continuous ceiling includes terminal work, while the boundary
  models never cancel within the last segment. Call duration includes
  unseparated setup and exit work, so the assumed splits are sensitivities.
* Reproduce stock FIFO first with the [queue reader](../screen/replay.py).
  Keep all claims, begins, gaps and retained reports fixed. Only a worker's
  final claim can shrink. Subtract discarded duration from its end including
  the measured report lag, preserving that lag. Take the latest resulting
  worker endpoint. Keep the original gap from the last job **or** report,
  whichever came later, through scope join, and the entire post-join interval.
  Worker savings overlap. Never add them or either gap to elapsed savings.
  As an extra check, also preserving the gap from the last job end alone
  reduces the equal estimate by at most 625 ns at 500/32.
* [Summary](summary.csv) gives raw ns per capture. `scope_ns` sums probe
  intervals only. `held_ns` fixes all report endpoints. `last_job_ns` adds
  the last-job constraint. `later_trigger` counts cuts requiring a report
  other than the first. Complete, earlier and reject counts cover the pool.
  Unclaimed slots have no inferred result. Whole steps, cross-thread tie
  order beyond the first marker, partial hull state, cleanup side effects
  and actual refinement traversal cannot be recovered. The recorded
  selection and projected roster agree in every model. This cannot establish
  equivalence of a live implementation. A separate observation would need
  actual segment entries and visibility, cleanup and full restoration checks.
  No change to [water steps](../water/README.md) or the prior queue study.

## Reproduce

From the repository root with the [archived](../ledger/combined/inputs.json)
453/454 captures. The reducer checks all nine hashes and controls, source
ancestry, published identities and trial decisions. The three involved Rust
files and fixture match 25136534 at 7bf5060d. The captures remain historical.
The tests use an older contested fixture only for protocol checks.

```sh
d=benchmarks/encounters/probe/cancel
run=/private/tmp/astral-23-probe-ledger-745014cf-267/target/combined/run
mkdir -p target/cancel
python3 -B "$d/test_cancel.py" -v
python3 -B "$d/cancel.py" "$run" target/cancel/reproduce
for f in summary.csv events.csv; do cmp "$d/$f" "target/cancel/reproduce/$f"; done
```

Use a fresh output directory for each run. Six tests passed, including both
simultaneous orders, stale and cross-batch observations, terminal work,
missing records and a poisoned reader. An independent sorted stream of
polls and publications matched every equal-cost cut, retained report set and
join. Both output tables matched byte for byte on repeat.

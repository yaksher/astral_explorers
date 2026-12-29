# 23-probe-prepare frozen observation protocol

Preparation at cf31ab1f2d39a854722c9e3f9229cc919b75b7a0. Check hooks and
fixed scene against 11aca6172303521c064a8cff9a5b953b8a1c4ba4. No compilation,
captures, application changes or timings in this ticket. Never cancel a live
job or change a claim. Any later collection needs independent authorization.

## Prospective arms and checks

Four workers on the unchanged example. Parked 500 and 250 m/s separately for
181 ticks each, fly 120 for 1,200. Report full histories, 500 ticks 32/33,
250 ticks 0/45/47/101/102/169, all zero based. Exactly three distinct,
fresh processes per case per observation mode, retaining all of them.
Alternate count and stamp order across repetitions. No tuning after results.

* Off uses the untouched game and both stock example outputs, excluding
  step_ms. Use the existing no-worker-hook census separately to bound the
  effect on claims. Count has the same hooks as stamp with all observer
  clocks disabled. Stamp reads one monotonic clock on the first qualifying
  boundary only, plus the job, claim, report, scope and cleanup brackets.
  No per-poll shared log or timer. Keep buffers worker-local and fixed.
* Require exact per-tick state and nonclock work agreement against off and
  the archived controls. Match private decisions, winner, times, original
  rosters, required and common job results and every refinement. A separate
  untimed full scratch check is mandatory before review. No tolerance.
* Compare additional claimed work past the winner in census/count/stamp.
  For each whole case and each focused tick fail if the range of the three
  arm medians exceeds max(3 jobs, 10% of census median). Compare count vs
  stamp medians on total polls, first higher observations, reports and
  first-vs-winner disagreements with max(3, 10% of count median) tolerance.
  Also report within-arm ranges and reject if their widths exceed twice
  these tolerances. No off timing comparisons. Census itself can perturb
  the schedule. Incomplete or biased input blocks any positive conclusion.

## Eligibility and cost

Only a claimed parallel Newest floor job can observe, at entry to iterations
2 through N of step_piece including re-entry after zero-time replanning.
Publish the real maximum under the queue lock after committing each stop.
Use a generation and slot in one atomic observation. Record the first
strictly higher slot actually seen, even if too late to earn credit. Reject
stale or impossible observations. An equal clock stamp earns zero. No
winner hindsight, inferred boundary, extrapolation or substitution for a
missing observation. Preserve every real report endpoint including any
report a discarded call would suppress. Do not use a discard as a stop.

Recompute latest work in each batch with original claims, begins, gaps,
reports, join tail and postwork. Bound by the shift in the last job end
alone too. Report worker sums separately, counts on required, restored and
complete paths, and uncertainty. Keep serial, solo, Oldest and successful
rosters unchanged. Require at least 1,000,000 ns conservative exposure on
500/32 in every stamped capture, no parity or bias failure and complete
independent restoration evidence before even considering further review.
No timing, speedup or implementation decision follows from preparation.

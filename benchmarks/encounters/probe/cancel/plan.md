# 23-probe-cancel · rules frozen before reduction

Use the archived four-worker combined 453/454 trace1, trace2 and work at
25136534 independently. Check the hashes, controls and source hooks from
7bf5060d. No new runs. Report full parked 500 and 250 (181 ticks each), fly
120 (1,200), and zero-based parked 500 ticks 32/33 and 250 ticks
0/45/47/101/102/169. No probe implies zero exposure and unknown full cost.

* Only parallel Newest floor calls can poll. Oldest, serial and solo passes
  are controls. Charge completed batches and required jobs too. Preserve all
  claims, their order and start times. The first recorded report closes claims.
  A same-batch report for a strictly greater slot must already be visible.
  Process effective reports chronologically, suppress any canceled reporter,
  retain higher and superseding reports. A poll tied with publication misses
  it. Never use final selection as a predictor. Discarded work is not a stop.
* Optimistic continuous ceiling at max(begin, earlier higher report), even
  for terminal calls. For the actual screen poll only at entry to iterations
  2 through N. N is the recorded segment count. Use floor(k duration/N) from
  job start for equal costs. No polls after completion. Also test visibility
  delays of 500 and 2,000 ns, stale through join, and a doubled first or last
  segment weight with other weights one. Exact segment times and publication
  latency are absent. No interpolation of missing records.
* Original gaps stay fixed. A cancellation can affect only a lane's final
  claim. Charge its original report lag even when suppressed, hold retained
  reports at original times, recompute latest lane, retain full join tail
  and return cost. Also hold even suppressed report endpoints fixed as a
  sensitivity. Report elapsed change separately from discarded worker sums.
  Use elapsed ns divided by all baseline additional iterations as conservative
  serialized break-even ns per poll, also count polls reached through discard.
* Reconstruct serial winner, return kind/time and all visible slots from source
  and outcome records. Poison discarded work until restoration. Distinguish
  never claimed from restored. Reject on any mismatch or selection uncertainty.
  No whole-state equivalence claim. Test contested and simultaneous reports,
  ties, stale generation, terminal segments, missing input and controls.
* Below 1 diagnostic ms on 500/32 in any equal-cost capture, stop. Even above
  that in all three only a separate observation could be justified. These are
  diagnostic exposure estimates, never release timings or a solver proposal.

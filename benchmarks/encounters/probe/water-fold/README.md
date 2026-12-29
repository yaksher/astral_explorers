# Water steps during crush · 23-water-fold

**Reject the shortcut.** At 500 m/s on tick 32, four-worker replay gives
**0.891–0.929 diagnostic ms** for the 5% screen, even granting every unknown
load check a pass. All three captures fall below the predeclared 1 ms cutoff.
The screen stopped here. No build, new clocks, solver changes or release claim.

| Zero-based case | Probes | Original selected segments | Estimated merges at 5% | Ordered ms at 5% | Ordered ms at 2% |
|---|---:|---:|---:|---:|---:|
| 500 / 32 | 179 | 1,076 | 344 | 0.891–0.929 | 0.707–0.737 |
| 500 / 33 | 146 | 312 | 120 | 0.456–0.472 | 0.456–0.472 |
| 250 / 0 | 43 serial | 0 | 0 | 0 | 0 |
| 250 / 45 and 47 | 0 each | 0 | 0 | 0 | 0 |
| 250 / 101, 102 and 169 | 43, 39, 14 | 0 | 0 | 0 | 0 |

The [frozen plan](plan.md) uses 4 cm of water motion throughout. Earlier
planning obtained 1.06–1.11 ms at 5% by halving posed speed in positive-volume
runs, equivalent to allowing 8 cm there. Those samples cannot exclude an
intermediate exit or re-entry. **Zero windows qualify for 8 cm.** Using that
plan's smaller-volume denominator but keeping 4 cm yields 0.868–0.905 ms.
Whole-window volume variation at 5% gives 0.745–0.777 ms. These are water
sampling distances only. Contact tolerances and first approach stay unchanged.

## What the records support

* Select by catalogue width ≥5 m, one member with pending axial or wall travel
  (bit 64), no elastic frame, rupture capability, power, moving gear, support
  link, parked/natural state or failure. Reject nonordinary exits, shorter jobs,
  replans, material steps, onset after start, ground or other boundary, cut or
  changed edit flag, finite feed or ablation, and observed end of forming.
  The [first-exclusion census](events.csv) partitions claimed jobs. At 250
  tick 0 all 20 large forming jobs saw ground. Later 250 probes had no forming
  singletons. Unprofiled calls outside probes receive zero credit.
* At 500 tick 32, the [matched pieces](pieces.csv) are the 10.0584 m wide
  F-1 cluster (tag 11, slot 8, 93 jobs, 208 merges) and S-IC (41, 9, 71 jobs,
  136 merges). The S-IC has active heat in every job. The permissive result
  assumes no unobserved change. Excluding active heat leaves 0.135–0.160 ms.
  Excluding both heat and pending earthwork leaves 0.102–0.113 ms.
* Reapply the [stock and posed caps](../water/) to the same observed segments.
  Stock gives zero merges. Use the shortest competing cap per contiguous run,
  including 240 Hz, four times damping, control, air, travel and turn. Round
  run duration divided by that cap up. Never cross jobs, geometry gaps, events,
  ties or wet/dry transitions. The 5% split gives 214 merges in zero-volume
  samples with a water cap and 130 in positive samples. No volume guard gives
  402. A missing water sample gets no credit.
* [Load sensitivity](loads.csv) brackets both 2% and 5% independent force
  and torque checks. At 5% volume variation, excluding wet runs leaves
  0.229–0.246 ms, accepting all gives 0.891–0.929 ms. The identical load
  brackets reflect missing vectors. A damping rate cannot reconstruct them.
  Even dry-sample credit assumes the posed estimate would hold throughout.
  No intervals have a safety proof.
* The [crush model](../../../../src/crumple.rs) consumes a delay before paid
  travel, advances spent travel at the current rate and can change geometry
  on a 1/128 boundary. Neither stroke timeline nor exact completion, torque,
  acceleration, bed motion, continuous immersion or intermediate material
  state is recoverable from these samples. Preserve stock in all such cases.
  A future change would need interval proofs and [T07](../../../../design/validation.md)
  refinement.

## Replay and reproduction

[screen.csv](screen.csv) gives counts through wet5_removed and diagnostic ns
thereafter. The ordinary columns relax job-level filters for context only.
v0/v5/v2 apply the event filters, then no volume split or successive 5%/2%
splits. The script scales each job's service by the estimated fraction removed,
preserves the recorded lanes, claim order, idle gaps, stop reports and priority,
and recomputes the last finisher before adding the unchanged join and restoration.
It cross-checks [the prior replay](../screen/). At 500 tick 32, required work
alone exposes 0.501–0.538 ms, restored speculation alone 0.390–0.396 ms.
Isolated contributions need not add. All 14–22 unmatched claims are speculative.
Giving the entire potentially eligible missing job away in the two captures
where one exists yields at most 0.996340 ms. The 999–1,011 unclaimed slots
receive no credit. A changed claim set and actual per-segment costs are unknown.

The reader verifies the [input manifest](../water/identity.json), identical
runtime files between 3b68dffb and baa4de41, both 181-step state and work
controls against the lunar controls, and recorded cuts, clocks, trial decisions,
probe returns and common job trajectories. No new simulation is involved.
Run from the checkout root with Python 3.11+ and a fresh output directory.

```sh
d=benchmarks/encounters/probe/water-fold
r=/private/tmp/astral-23-probe-ledger-745014cf-267/target/combined/run
y=/private/tmp/astral-23-water-cap-3b68dffb-267/target/water/run
c=/private/tmp/astral-23-lunar-check-04ffed92-7a4/target/lunar-check/run1/4
out=target/fold/recheck
python3 -B "$d/test_screen.py"
python3 -B "$d/screen.py" "$r" "$y" "$c" "$out"
for p in "$out"/*.csv; do cmp "$p" "$d/$(basename "$p")" || exit 1; done
```

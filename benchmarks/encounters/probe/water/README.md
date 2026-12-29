# Which limit ends a Saturn V fragment advance?

**23-water-cap · Reject the passive-only shortcut.** On the 500 m/s impact at
tick 32, tightening the instantaneous speed estimate exposes only **0.055–0.061
diagnostic ms** at the four-worker join. Keeping claim and report order reduces
this to **0.011–0.013 ms**. Both are far below the 1 ms screen. The game, model
numbers, schedule and signed builds are unchanged. All times below are arithmetic
on the three saved [ledger](../ledger/) captures. No new timing runs.

| Parked m/s | Tick | Floor probes | Passive segments removable | Passive ms | Ordered passive ms |
|---:|---:|---:|---:|---:|---:|
| 500 | 32 | 179 | 255–258 | 0.055–0.061 | 0.011–0.013 |
| 500 | 33 | 146 | 623 | 0.241–0.472 | 0.149–0.175 |
| 250 | 0 | 43 serial | 0 | 0 | 0 |
| 250 | 45 | 0 | 0 | 0 | 0 |
| 250 | 47 | 0 | 0 | 0 | 0 |
| 250 | 101 | 43 | 221 | 0.254–0.302 | 0.222–0.280 |
| 250 | 102 | 39 | 205 | 0.228–0.264 | 0.196–0.230 |
| 250 | 169 | 14 | 0 | 0 | 0 |

The envelopes are within-capture differences, with no release-clock denominator.
A zero in the table leaves the entire original cost charged. At 250, row 0 ran
355 serial probe jobs, 365 segments, with no removable passive run. Rows 45 and
47 had 1,179 and 431 other advances counted by segment, outside floor probes.
None requested a shorter step for water. At 101/102 much of the estimated effect
comes from speculative work subsequently restored. No scheduling benefit is
assumed for unclaimed slots.

## What selected the segment?

The trace-mode observer recorded 23,401 attempted segments on the eight rows,
including retries and other calls to step_piece. Each started at the 1/60 s
control cap. Feed and ablation imposed no finite bound there. The air panel
step fell below control 5,287 times but never won the final request. The observer
captures panel loss, angular speed, angular acceleration and drive limits when
evaluated, and uses the solver's actual aggregate air result. No thermal
prediction shortened a request. Structure advanced 5,142 times with zero
shortened structural retries. No pressure or radial cut appeared. Ground
boundaries occurred 2,255 times, including coincidences at the requested time.
A boundary can end a segment without ending the job.

The raw water sample was absent 14,927 times, present with zero volume 5,491
times and wet 2,983 times. The solver applies its cap even at zero volume.
Within the 8,474 water samples, crossing won 8,322 times, the 240 Hz floor
152 times, and four times the load damping rate never won. At the actual
pre-thermal request, target alone won 16,787 times, crossing alone 6,420,
and 194 crossed exactly at the target after floating-point time addition.
The later sweep selected the angular bound 5,857 times plus 11 ties with
target. One separate approach truncation occurred at 250 tick 45. All ties
and first/final boundaries are explicit in [caps.csv](caps.csv).

At **500 tick 32**, the first untimed probe pass had 8,707 segments. Crossing
alone selected 3,099, with 71 additional target ties. Of the 3,099, turn took
34 and ground shortened 20, leaving 3,045 at the crossing endpoint. Turn alone
ended 1,992 segments. There were 3,595 target completions. Among 3,725 jobs,
125 exited at a floor limit or onset, 19 for earthworks and three for material
failure. The rest returned ordinarily, including no-op calls. The 179 probe
returns split into 79 full, three earlier, 97 rejected. The [job exits](exits.csv)
retain the outer decision codes from [reader.py](../ledger/reader.py), so a
shorter replay (7), sweep retry (5), floor retry (4), full endpoint (6) and
present contact (8) remain separate. A probe completion alone cannot establish
published motion.

## Why the largest exposures are excluded

Construction tags are matched to actual roster slots, cut masks and part codes
at each probe. They are local to this scenario. The first retained 500 tick 32
ledger gives the following [matched jobs](jobs.csv). The final column changes
only the indicated tag with other costs held fixed. Such contributions overlap.

| Tag / slot | Hardware | Jobs | Segments | Crossing alone | Estimated merges | Alone, diagnostic ms |
|---|---|---:|---:|---:|---:|---:|
| 11 / 8 | Five F-1 engines | 137 | 826 | 709 | 298 | 0.186 |
| 41 / 9 | S-IC | 138 | 937 | 820 | 153 | 0.857 |
| 30 / 18 | Five F-1 engines | 153 | 310 | 0 | 0 | 0 |
| 31 / 17 | S-IC | 153 | 181 | 0 | 0 | 0 |
| 46 / 26 | S-IC | 96 | 599 | 503 | 217 | 0.059 |

Here passive requires one member, no elastic frame, no external contact load,
no transient structure, no forming crush, no gear request, zero thrust and no
ablation at **every** recorded segment start in a job. Normal fluid loads,
gravity, heat and rotation remain. Flag bits from the ledger are 1 frame,
2 natural, 4 parked, 8 rupture-capable feed, 16 thrust, 32 active thermal,
64 forming crush, 128 gear request, 256 solid parent body, 512 failure,
1024 earthwork. The bitwise OR and AND of source flags and OR of after-flags
are retained. Tags 11 and 41 have no frame, but **every** matched job has
bit 64. Tag 11 starts at 320 or 1344, tag 41 at 352 with after-flags up to
1376. The other three start at 288, 296 and 296 respectively. Tag 46 is
therefore only provisionally passive. Excluding rupture-capable, thermally
active or otherwise marked endpoints and observed events as well gives zero
exposure here (clean). Tag 43 accounts for the other 38 potential merges in
the first capture but does not move its join alone.

In step_piece, contact can advance folds even without a touching hit. A fold
can change wear and crush the feed before a failure or new release interrupts
the step. Neither a lack of frame nor an ordinary return proves absence of
intermediate folds or ruptures. Segment-start and job endpoint flags cannot
locate an onset and recovery between observations. Forming pieces must stay
excluded. Relaxing this to all frame-free singletons would report 1.153–1.205
ms, and including all assemblies 1.482–1.571 ms. Both figures are context
only. The 250 tags behave differently. Cluster 12 at slot 9 hits ground on
all 29 serial segments at tick 0. At 45 and 47 it sees zero volume while
cluster 21 sees no sample. S-IC 32 at slot 20 sees zero volume and has 331
and 313 crossing requests in the first ledger at 101/102, then zero at 169.

## Geometry and exposure calculation

[splash.rs](../../../../src/splash.rs) computes velocity relative to the
rotating water at the mass center and subtracts local planetary spin. Use its
vehicle coordinates, unit surface normal n, metres, seconds and radians.
For a posed point with arm r from the center, the signed normal speed is
`n·(v + ω×r) = n·v + (n×ω)·r`. The original crossing frequency is
`25 (|v·n| + radius |ω|)` in inverse seconds. The diagnostic takes the
maximum absolute signed speed over every posed displacement cell, including
dry cells. [cell.rs](cell.rs) checks support against direct rigid velocities
at all eight box corners or opposite extremal points on **both** circular
ends. The linear functional on a tapered solid reaches an end disk. Round
axes follow the local deformed basis. The trace visited 13,891 round cells
and zero boxes. A separate synthetic test covers rotated boxes and tapers,
including sign and unequal radii. Spherical contact probes have no independent
displacement. The 440 samples with no cells get no credit. No approach
from an absent sample is extrapolated. [speeds.csv](speeds.csv) reports
component medians at sole crossing requests with cells. Tag 46 at 500 tick
32 goes from 643 to 376 m/s, or 62 to 106 microseconds after competing caps.

For each matched job split at observed wet/dry transitions, missing geometry,
boundary events, thermal or structural truncations, other winning caps and
discontinuities. Include a final target-only residual where applicable. For
each contiguous run take the ceiling of the sum of observed durations divided
by their hypothetical local caps, with at least one segment left. The cap
retains the 4 cm step, 240 Hz, four times damping, feed, air, control,
ablation, contact, angular (0.01 rad), and travel constraints. The strict
sensitivity uses the shortest hypothetical cap across the run. Free removes
only crossing. This is fractional packing on an observed trajectory, with
no propagation into a new state. It assumes no new forces, edits, structural
events, changes of basis or order. The estimate can fail in either direction.

Use [screen](../screen/) replay to verify original FIFO, winner, restoration
and join. Match tick, trial, batch, target, epoch, roster and tag, participant,
terrain revision, phase, onset, reached time, events and segment counts.
Compare every cut and registered source, accepted roster, private decision
and refinement. Across the 500 row 32 captures, 14–22 of 3,739–3,751 claimed
jobs per capture lacked matching cap observations. All were lower-priority
speculation. [coverage.csv](coverage.csv) distinguishes these from unclaimed
slots and executed restorations. Union only observations matching on all shared
records. The main estimate credits missing jobs zero. Even erasing every
potentially passive missing call raises it only to 0.057–0.066 ms. Additional
claims induced by earlier finishes, their costs and future stop changes are
unknown. The ledger cannot price non-probe work.

[lanes.csv](lanes.csv) uses integer diagnostic ns except counts. Charge each
job proportionally to estimated merges, including all predecessors. Recompute
the latest end or stop report across every lane in each batch. Preserve original
gaps, report lag, join tail and post-join work. The ordered variant additionally
holds claim and report order with waiting. Neither changes the claimed set.
Columns high, stop, restored, predecessor, last, forming and single are separate
sensitivities, never additive. The passive_all column removes the entire cost of
each matched passive job with a predicted merge (0.101–0.121 ms at 500 tick 32).
Even the passive_free approximation exposes only 0.089–0.115 ms.
These are conditional screens, with no measured per-segment service, no allowance
for the cost of support, and no simulation or release gain established. A safe
future design would need a whole-interval bound under acceleration, torque,
reorientation, evolving geometry, ground response, thermal and material changes,
edits and releases, plus [T07](../../../../design/validation.md) refinement.

## Reproduce

From the repo root, using the retained inputs read-only, choose a new output
directory. No Cargo build is needed for this check.

```sh
d=benchmarks/encounters/probe/water
r=/private/tmp/astral-23-probe-ledger-745014cf-267/target/combined/run
c=/private/tmp/astral-23-lunar-check-04ffed92-7a4/target/lunar-check/run1/4
a=/private/tmp/astral-23-water-cap-3b68dffb-267/target/water
python3 -B "$d/test_water.py"
python3 -B "$d/analyze.py" "$r" "$c" "$a/run" "$a/recheck"
for p in "$a/recheck/"*.csv; do cmp "$p" "$d/$(basename "$p")" || exit 1; done
```

[identity.json](identity.json) pins the private export inventory, executable
and four untimed captures under target/water. The headless workload inputs at
3b68dffb match the verified 17ff8be5 lunar controls. The older 25136534
ledger used the same example and relevant physics files. All 181 state hashes
and non-clock work rows per speed matched both controls. All ship and debris
clocks passed the canonical example assertions. To create a fresh diagnostic
only, use a separate empty parent with sufficient space, then
`bash "$d/build.sh" "$parent/source"` and
`python3 -B "$d/collect.py" "$parent/source" "$r" "$parent/run"`.
The injected copy uses ordinal counters in place of worker clocks and omits
step timing. It samples eight tick indices in both runs and reduces only the
specified rows per case. Private claim coverage can vary, so new raw hashes
and counts need their own reduction. The archived result used one compiler
job, no incremental data or debug information and about 504 MiB in total.

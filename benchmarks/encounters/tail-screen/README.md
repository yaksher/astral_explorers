# Can a rejected crash trial skip its endpoint response?

`23-tail-screen` · Model 457 · Dry impact bowls at `525f8ccf0a14e21313cb15b7510b9045006962ab`.

**Keep the current fragment step.** The ten parked calls with the most
trials at 500 m/s expose about one in five fragment segments on the
serial and last-worker path. Only the end of each such segment could
be skipped. At 250 m/s the share is about one in sixteen. Resuming the
other fragments requires another pass, often another parallel join.
Neither case supports a 10% net gain on the busiest calls. This is an
untimed screening result. No production change or timed trial followed.

## What could be dropped

The [observer](observer.rs) ran the entire original computation. The
[insertion script](prepare.py) marks the split in
[step_piece](../../../src/debris.rs) after the probed trajectory, structural
advance and any shortened trajectory, immediately before adjusting the
thermal prediction. A terminal segment must have positive duration and
an absolute arc epoch bit-identical to its job target. Keep the initial
heat prediction, loads, frame changes and all intermediate responses.
A resting follow, zero-time replan or settlement that carries a piece the
rest of the way earns no credit for a terminal segment it never ran.

The observer asserts that a marked arm never enters another segment,
returns the exact target and preserves the earlier ground onset or adds
one exactly at the target when none existed. In particular, settlement,
pressure loss and kinetic strikes at this point cannot move the clock
earlier. The [reducer](reduce.py) substitutes an explicit completed-time
token for each pending terminal result and reselects the interruption
in the original multi-ship traversal order. It never treats a partially
updated body's stale time as a stop. It checks the newest-first winner,
or every target in the oldest-first suffix after a cut. Pool claims past
a winner are discarded from the canonical sequence, but counted as work.

* **Strictly earlier stop.** An earlier inner retry or a direct floor
  rejection can discard the exact-target arms. The actual stopping
  piece must finish. In [refine_ground](../../../src/intercraft.rs) the
  search can read an earlier onset even on an otherwise discarded slot.
  Preserve all pre-split onsets, restore later speculative claims and
  keep the original order. A new onset at the target cannot match a
  strictly earlier retry. A shortened suffix, a shorter companion limit
  and all isolated refinement replays receive no credit.
* **Sweep rejection, prefix or zero-time solve.** Complete each
  participating endpoint before testing the sweep. The proxy reads the
  final pose, spin, hull projection, fold center and other state. A new
  push or geometry change can select the very prefix that later discards
  it. Only the nonparticipants could remain pending through this decision
  on a stable undocked roster. Any pending ship releases would first
  require a fallback. A shortened replay still runs in full.
  On the solo fly fixture we count only earlier interruptions. Its
  two-pass serial floor probe lacks individual participant tags, so the
  late opportunity there stays unmeasured.
* **Full endpoint.** Resume every pending arm before acceptance, cuts,
  release processing or publication. The shadow never defers a committed
  call. It tests decision dependencies and counts opportunities. It
  does not demonstrate live continuation storage or restoration.

## Observed work

One ordinary 1/60 s request from each actual returned epoch. Parked runs
start after seating. Fly pitches at tick 120. Ticks start at zero.
All 181, 181 and 1,200 calls are retained, including short calls 20, 40
and 632 respectively. The [phase table](phases.csv) separates inner
retries from the outer decisions. No roster or rebound rejection occurred.

| Case | Trials | Floor rejects | Inner retries | Other sweep rejects | Prefix | Zero | Full |
|---|---:|---:|---:|---:|---:|---:|---:|
| Parked 500 | 3,356 | 1,197 | 30 | 190 | 206 | 55 | 1,708 |
| Parked 250 | 1,921 | 201 | 20 | 117 | 82 | 29 | 1,492 |
| Fly | 4,317 | 377 | 9 | 416 | 121 | 201 | 3,202 |

The first four-worker capture below counts all fragment segments across a
call, including other work outside paired trials. “Last” selects the final
nonempty job loop to report after the workers post stops, once per scope.
The path adds that loop to serial fragment work. Other workers overlap.
Finish order is a proxy that the observer itself can perturb. It omits
queue delays, join gaps, pilot work, pair searches and much else.

| Case | Serial segments | Last segments | Path terminal | Earlier drops | Further unpaired drops | Extra passes / joins if staged |
|---|---:|---:|---:|---:|---:|---:|
| Parked 500 | 1,256 | 51,268 | 21,207 | 4,765 | 468 | 3,801 / 3,662 |
| Parked 250 | 478 | 30,147 | 9,815 | 634 | 203 | 2,939 / 2,886 |
| Fly | 61,389 | 2,914 | 41,239 | 3,193 | 0 credited | 3,940 / 308 |

The [lane counts](lanes.csv) include the one-worker control and three
four-worker observations. At 500, 5,419 of the 19,422 early drops across
all four workers were past the serial stop. Only 14,003 survive in the
serial walk. At 250 those counts are 1,284 of 2,339 and 1,055.
The additional staged saving across all workers at 500 comes from
761 of 5,051 prefix endpoints, 159 of 1,081 zero-time endpoints and
708 of 5,145 other sweep-reject endpoints. At 250 the counts are 351
of 1,534, 106 of 502 and 412 of 2,343.

## Cost of completing the survivors

[Totals](totals.csv) use the busiest 5% of calls, rounded up and
ranked by **one-worker trial count** with earlier calls first on ties.
Separate rows rank by casts and by segments, and retain individual ticks.
These are workload groups, without elapsed-time rankings. The
[per-call counters](calls.csv.gz) allow other selections.

The simple split resumes all survivors before the sweep. The staged
split first resumes paired fragments and then, if accepted, unpaired
ones. Count one pass per nonempty list and one join for a list of at
least two jobs in an originally parallel batch. Both assume compact
lists and free context storage. The Rust thermal trial alone occupied
2,088 bytes and the optional rim witness 184 bytes. These are type
sizes, not measured copy traffic.

At 500 in the first four-worker capture the ten most trial-heavy calls
have 11,632 path segments. The simple split drops 2,103 endpoints and
adds 528 passes and 528 joins. Staging drops 208 more and raises both
counts to 896. None of those 208 produced a touching ground response,
wear or a mark. The early group includes 119 of 814 touches, 97 of
410 wear applications and 108 of 688 proposed marks. At 250 the same
groups drop 155 and 45 of 3,355 path segments, requiring 190 passes and
162 joins or 298 passes and 270 joins. Tick zero has 732 casts at 250
and no eligible drop. At 500 tick zero has 1,240 casts and only one.

[Historical phase splits](historical.csv) come from the earlier
[model 451 diagnostics](../strike/loads/README.md) and only guide a
sensitivity check. The broad grouping includes **all** heat and ablation
work plus recovery, changes, boundary, contact and finish. It overcredits
initial predictions and ablation checks. Across those histories it covered
29.79–30.30% of serial and last-worker moving fragment time on parked runs
and 32.53–32.73% on fly. The narrow grouping omits both mixed phases.
The earlier executable, clock probes and trajectories differ.

[The sensitivity calculation](sensitivity.py) credits each dropped endpoint
a fraction of one average segment. Divide by path segments after charging
additional passes and joins in the same units. Free columns omit both
charges. Charged columns try 0.10 segment per pass and 0.25 per join as
illustrative assumptions. The model holds worker assignments fixed and
ignores the rest of the call. Negative means added work in the model.

| Trial-heavy group | Split | Whole segment, free | One third, free | One third, charged | Half, charged |
|---|---|---:|---:|---:|---:|
| 500 | Simple | 18.08–18.20% | 6.03–6.07% | 4.44–4.46% | 7.45–7.50% |
| 500 | Staged | 19.87–19.96% | 6.62–6.65% | 3.93–3.95% | 7.24–7.27% |
| 250 | Simple | 4.52–4.98% | 1.51–1.66% | −0.26 to −0.10% | 0.49–0.73% |
| 250 | Staged | 5.96–6.43% | 1.99–2.14% | −0.91 to −0.74% | 0.08–0.33% |
| Fly | Earlier only | 3.99% | 1.33% | 0.70% | 1.36–1.37% |

These [ranges](exposure.csv) span the three four-worker captures.
At 500 ticks 31 and 32 alone, giving away half of each dropped segment
with free joins sometimes exceeds 10%. Including the example charges
reduces those staged figures to 7.38–8.05% and 7.81–8.57%. Different
work per segment, particularly a costly wear response, can change the
result. Counts cannot bound runtime or establish a speedup.

## Verification and reproduction

The [clock and state hashes](pins.csv) cover one serial capture and
three four-worker captures. Each matched the dry-basin controls from
`565f9873` on every work row, clock, roster, serialized state including
encoded terrain, ordered collision starts and feedback. The first and
last terrain files also matched byte for byte. The chronology hash covers
the trial and inner clocks, membership, decisions, prefix replay endpoints
and serial-order fragment jobs including all five counters before and
after the split. It excludes restored extra jobs and worker order. The
log hash is over uncompressed bytes.

Both worker counts passed 12 targeted tests each and matched all 620
pair/tank and 147 ground calls, including 147 binary ground snapshots,
against the ordinary flight archive. They include 8 km/s hits, opposed
16 km/s, clear, warp, 3 m/s and 0.5 m/s controls. No tolerance changed.
Agreement with the baseline cannot certify geometric accuracy or resolve
existing penetration questions.

Use an isolated checkout with the original Git objects and linked
read-only verification paths in [capture.py](capture.py). The build
script requires a fresh output directory. It extracts only the assigned
game version, uses the primary Cargo target and pins both executables
under the shared lock. Run with Python assertions enabled.

```sh
set -eu
b=benchmarks/encounters/tail-screen
d=dist/23-tail-screen
python3 -B "$b/test_screen.py" -v
bash "$b/build.sh"
cmp "$b/source.sha256" "$d/source.sha256"
python3 -B "$b/capture.py" w1 w4 w4b w4c
python3 -B "$b/capture.py" controls
python3 -B "$b/reduce.py" "$d/report"
python3 -B "$b/sensitivity.py" "$d/report"
```

The marker helper is pinned to `4e203e94` and the independent control
procedure and its expected hashes to `7defbd85`. Pinned here on arm64
macOS with Rust 1.101.0, play profile, desktop disabled. Driver SHA-256
`aa513b3c96c484388baeaaaaacbad44b6aaeda5a87ce3e4a34209b46dabc650b`.
Library tests `5d1efc663e1ed23549204a4e61ef5d4e25f544f3bcf85c5fab5aa29ba39f0926`.
Original compressed logs, pins, reports and the seven generated files
in `observer-source.zip` occupy 130 MiB under
`wt-ce0bd520-bad/dist/23-tail-screen/`. The remaining 618 archive
inputs matched the assigned Git blobs. Rerun the last two commands from
that worktree's root with a fresh report directory to reproduce the tables.
New captures
must agree on chronology and publications. Worker assignment, speculative
counts and raw log hashes can vary.

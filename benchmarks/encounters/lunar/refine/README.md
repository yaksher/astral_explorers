# Bounded first-contact search on two lunar coasts

`20-lunar-refine` · Offline negative trial on `46429f2d`, models 453/454.
The [plan and budgets](plan.md) were frozen at `cfb906d3` before detector
execution. No changes to the clocks, fixtures, tolerance, solver, models,
flight program or packages. No response was attempted. Counts below
are field evaluations, with no elapsed-time or throughput claim.

**Keep this detector offline.** None of the nine lunar cases resolves at
20, 320 or 5,120 reads. At 81,920 reads the landing still cannot exclude
an earlier contact. On the slide, 25,710 reads suffice to bracket contact
within 40 µs. This falls well short of establishing the 1 µs requirement.
An unmarked flat support and a nearly level 10 µm miss also exhaust the
ceiling. These bounds are too expensive and incomplete for the two-sided
discrepancy found in the [first-contact study](../crossing/).

## Input and first-touch comparison

Each replay verifies [the two placed states](../support/launch.csv), including
the fixture's four original corrections along the surveyed normal. The
retained observer reproduced the full accepted paths and 124 published
states. Identities, relative placement and arrival comparisons are
byte-identical to [identity.csv](../crossing/identity.csv),
[placement.csv](../crossing/placement.csv) and [compare.csv](../crossing/compare.csv).
Only the initial state supplies the unforced trajectory. The 12 ms coast
continues without the original response after arrival. The slope's
8.61 ms crossing is counterfactual. The roughly 61 ms slide in the
[accepted history](../support/) already contains impulses.

[Results by tier](results.csv) and [independent comparisons](comparison.csv).
Times in ms from launch with interval endpoints rounded outwards. The phase
trial turns the material subdivision grid by 1/32 revolution. The two
tilts rotate the complete rigid stack by ±0.1 mrad about the right axis
through the COM at the original epoch, with unchanged velocity and zero
spin. No additional placement correction. Only the independent checks
use the previous answers. The new tilt references each combine a dense
rim witness with an all-solid clear prefix through 4 µs before its estimated
zero and a negative sample 4 µs after. See [reference covers](cover.csv).

| Incoming case | Independent field interval | Detector at highest tier | Reads |
| --- | ---: | ---: | ---: |
| Landing | 0.36893–0.37494 | unresolved | 81,920 |
| Landing, phase | 0.36893–0.37494 | unresolved | 81,920 |
| Landing, + tilt | 0.40684–0.41485 | unresolved | 81,920 |
| Landing, − tilt | 0.30651–0.31452 | unresolved | 81,920 |
| Slide | 8.60836–8.61257 | 8.57328–8.61329 | 25,710 |
| Slide, phase | 8.60836–8.61257 | 8.57328–8.61329 | 25,710 |
| Slide, + tilt | 8.49006–8.49807 | 8.45902–8.49903 | 25,426 |
| Slide, − tilt | 8.72286–8.73087 | 8.69633–8.73633 | 26,521 |
| Separating slope | clear through 12 | clear through 12 | 8,564 |

The separating control adds 0.75 m/s along the launch axis to the original
velocity. The independent checker excludes contact on four successive
3 ms intervals. All other rows approach the ground. The phase changes
the initial cells, but dyadic refinement later shares sites.

### Signed gaps and uncertainty

* **Landing.** At the estimated terrain onset the old patch is still
  +0.81395 mm clear. With 20 reads the detector has no negative witness.
  From 320 through 81,920 reads its known negative point is the lower cap
  center at 2.033203 ms, about −0.00318 mm. This is only an upper witness.
  The frontier remains at zero. The rim already samples −0.83390 mm then,
  while the patch reads −0.01993 mm. Passing the old 0.18 mm penetration
  check there says nothing about clearance of the terrain.
* **Slide.** At the estimated field onset the old patch is at −3.34236 mm.
  At 320 and 5,120 reads the search has a negative rim point at 9.878906 ms
  and no excluded prefix. At 25,710 reads the frontier is 8.5732836 ms and
  the negative rim point is at 8.61328125 ms, azimuth 274.39453°. The dense
  radial estimate moves from +0.02145 to −0.00162 mm across this bracket.
  The patch moves from −3.32338 to −3.34380 mm. Its earlier response at
  2.001759 ms has been deliberately withheld.
* **Independent requirements.** The [continuous conflicts](../crossing/conflict.csv)
  exceed 0.18 mm in opposite directions. This trial neither combines those
  surfaces nor relaxes either test. For each bracketed slide the independent
  all-solid lower bound stays above −1 mm over the entire bracket. A fixed
  point also stays below +1 mm by endpoint interpolation. This checks local
  separation only. Widths of 39.989–39.998 µs do not establish
  [T02's 1 µs gate](../../../../design/validation.md#t02--intercept-and-fast-motion).
  They measure uncertainty. They do not prove a particular timestamp
  would be wrong by that amount. There is no chosen impact time or impulse.
  Open cases fail coverage.

### Fixed-site misses versus adaptive uncertainty

The [replayed layouts](layouts.csv) match the earlier [sparse measurements](../crossing/sparse.csv).
Each fixed layout has a center plus outer and half-radius rings, with
a phase of zero or half of each ring's spacing. Counts of 700 and 1,372
include the 25 bisection poses and three prefix/sign checks, excluding
independent reference work. Below are estimated delays in µs followed by
lower bounds on actual missed duration, rounded down.

| Outer / inner and phase | Landing delay / miss | Slide delay / miss |
| --- | ---: | ---: |
| 16 / 8, 0 | 10.86 / 5.46 | 66.17 / 61.97 |
| 16 / 8, ½ | 9.55 / 4.15 | 155.91 / 151.71 |
| 32 / 16, 0 | 9.55 / 4.15 | 66.17 / 61.97 |
| 32 / 16, ½ | 0.01 / unresolved | 4.55 / 0.35 |

The shifted 16/8 slide reaches about 0.090 mm of radial penetration by
its estimated onset. The adaptive interval is narrower than this layout's
verified missed duration. It costs over 36 times as many reads and
does not solve the landing. Seven fixed layouts have a real missed
interval. The other case has overlapping brackets. An unresolved
adaptive search is a separate outcome from a verified sparse miss.

## Flat and tied controls

[Analytic controls](flat.csv) use the three launch profiles stacked along
+Z on a synthetic plane. An explicit affine, level, coaxial guarantee
lets one lower-face center per solid represent the entire support at
each time. No such guarantee is inferred by sampling lunar terrain.

| Input | Highest-tier outcome | Reads |
| --- | --- | ---: |
| Known level, stationary zero gap | unresolved at numerical floor | 6 |
| Same support without affine metadata | unresolved at budget | 81,920 |
| Unmarked 0.0001 slope, static minimum +10 µm | unresolved at budget | 81,920 |
| Known level, +10 µm moving away at 0.2 m/s | clear | 6 |
| Known level, grazing minimum +20 µm | clear | 6 |
| Exact tangent at 6 ms | unresolved | 11 |
| Shallow interior dip to −10 µm | unresolved | 17 |
| Known level, 1 mm closing at 0.5 m/s | 1.99799–2.00391 ms around 2 ms | 17 |

The three grazing curves add (t−0.006)² m with t in seconds. The shallow
case first touches at about 2.83772 ms. Its uncertainty spans over 316 µs.
For the near-level case the plane adds 0.0001 x, offset by 0.0001 times
the tank radius to preserve the specified minimum. The unmarked tests
still have the exact temporal bound. Spatial uncertainty alone suffices
to exhaust the budget.

One [negative tie test](test_refine.py) gives two bodies first contact at
4 ms and another at 2 ms. Their common negative endpoint led the
witness bisection to follow body 0 to 4.0078125 ms. The queue still
retained the earlier body's lower bound near 1.998 ms, so the result
was unresolved. The initial expectation that this would isolate the
earlier body failed. The regression test now records this limitation and
requires preservation of the earlier possibility in either input order.
A reported feature is a negative sample, never a guarantee of first ownership.

## Reproduction

Run from the private checkout with Python assertions and the retained
arm64 binaries. Use new output names. The driver sets private home,
temporary, data and config roots before replay. It never writes the
source inputs. No Rust build or timed benchmark is required.

```sh
set -e
P=benchmarks/encounters/lunar/refine
A=/private/tmp/astral-11-strike-audit-745014cf-155/target/strike-audit
B=/private/tmp/astral-23-strike-integration-745014cf-7a4/target/strike-integration/bed
L=/private/tmp/astral-20-lunar-support-04ffed92-155/target/lunar
O=target/refine/reproduce
python3 -B "$P/test_refine.py" -v
REVERSE_SOLIDS=0 python3 -B "$P/trial.py" "$A" "$B" "$L" "$O"
REVERSE_SOLIDS=1 python3 -B "$P/trial.py" "$A" "$B" "$L" "$O-reverse"
for f in "$O"/*.csv; do cmp "$f" "$O-reverse/${f##*/}"; done
for f in "$P"/*.csv; do cmp "$f" "$O/${f##*/}"; done
```

Six offline regression tests passed, including rejection of fast and
unbounded requests before any reads, zero and one-read exhaustion,
numerical ambiguity, tangency, earlier candidates and the output ledgers.
The two orders matched across all eight generated CSVs on CPython 3.15.2.
The original pilot and control rows also matched the final searches.
Python retained sizes depend on interpreter and platform. See
[method, limits and memory accounting](bounds.md).

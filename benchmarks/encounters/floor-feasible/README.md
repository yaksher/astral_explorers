# Can a late ground correction leave the neighboring tank clear?

**21-floor-feasible · No feasible translation within the two 100 mm
budgets.** This is an offline counterexample on the original dry parked
500 m/s trajectory at `525f8ccf`, model 457. Sequence numbers refer to
`a3dbd209`. No response change, extra retry, speed measurement or altered
tolerance was used.

There are two separate obstructions at **0.9866809913322901 s**.

* **Before the ground move** a point of 27 that was clear after the
  preceding split must remain at least **27.35 mm underground** for every
  translation of up to 100 mm, in every direction. Moving 29 cannot
  change this. A different, already buried wall point is over 3 m inside.
* **After the ground move, before accepting the pose**, the two cylinders
  intersect by at least **1.078665 m**. Moving just 27 leaves at least
  978.66 mm, and moving both by 100 mm each leaves at least **878.66 mm**.
  This exceeds the 300 mm brief high-speed limit before any other
  constraints. The ordinary ground translation is uncapped here. The
  experiment applies the existing pair separation budget independently
  on either side of that translation.

These are impossibility results for translation with fixed orientations,
unchanged material and the incoming journal. They exclude a late
position-only repair that prevents new burial and pair intrusion.
They do not rule out an earlier velocity or rotation change. In particular
27.35 mm alone would fall within the fast 100 mm target. Clipping a
movement to that target would still leave the inherited burial unresolved.

## How the failure develops

[Earlier history](results/history.csv) starts at tick 42 with the same
deflected shell. At tick 43 the **true rim** at the azimuth of the later
4404 tangent point crosses the selected surface. Its radial clearance is
+10.071 mm at 0.725600969 s and −36.006 mm at 0.727215670 s. Both
samples are separating on the solver tangent and neither applies a
translation. The later worst wall sample crosses by 0.730921229 s.
These are the first crossings of those tracked points in this history.
They do not date the first possible contact anywhere on the shape.

The earlier capture contains the selected impact count and centre height.
The impact-only cuts append in order. Using that prefix of the 37
later bowls reproduces every logged centre height within 1 µm. The earlier
full skid endpoints were not saved. Skid extension preserves depth.
Using the largest depth in the later journal, 0.32 m, allows up to
32 mm of lip or 352 mm of depression everywhere. Even with the deepest
possible skid, that rim point is buried by at least 12.01 mm at the
end of tick 43. Exact earlier full-bed crossing times remain unknown.

[Material history](results/material.csv) then follows fixed arms in the
rigid frames of **both** damaged collision solids. The stored ground poles
on 27 and 29 extend respectively 2.86 and 3.81 µm beyond the cap planes
used by the pair query. The table preserves those original poles and
the actual rims at the same azimuths separately. It includes the 4133
pole 548 mm above the substrate and 860 mm above the full floor, alongside
the true wall. Each state uses its own epoch and the Earth's rotation.
Unchanged part poses, dimensions, local mass centres and axial positions
are checked. Body 29 vents between requests. The instantaneous comparisons
at 4403 through 4410 preserve both masses and all fuel entries.

On 27, label the side point at azimuth 109/256 of a turn and axial
fraction 6/64 of the free cylinder at 4404. Its local arm is
(1.123390309, −8.682887748, 3.923146878) m. Both surfaces give the
same clearance for this point. It first slips below the bed in this
request at 4397 and the pair position solve briefly brings it clear.
The next four samples below belong to an accepted advance. They
are internal substeps of 27, with 29 on its own substep grid.

| Sequence and phase | Time (s) | Point clearance (mm) | Floor point opening (m/s) |
|---|---:|---:|---:|
| 4397, penultimate free | 0.980768073 | +1.852 | +0.141958 |
| 4397, final free | 0.981911702 | −32.280 | +0.057389 |
| 4403, after separation | 0.981911702 | +9.149 | |
| 4404, free 1 | 0.983104024 | −26.330 | +0.167581 |
| 4404, free 2 | 0.984296346 | −61.682 | +0.085897 |
| 4404, free 3 | 0.985488669 | −96.904 | +0.004347 |
| 4404, free 4 | 0.986680991 | −131.993 | −0.077057 |
| 4404, after ground | 0.986680991 | +976.390 | |
| 4410, after separation | 0.986680991 | +891.938 | |

Opening is the velocity of the solver arm along its own tangent normal,
including spin relative to Earth. The descending side point is elsewhere.
The first three 4404 rows have one separating point, zero impulse and no
shift, with gaps −1.146 to −1.151 m. The fourth uses −1.154095 m.
Its pole is actually −3.283/−3.293 m on substrate/full. The tracked wall
is −3.475/−3.492 m and remains −2.346/−2.359 m after the ground shift.

[Journal and call checks](results/windows.csv) show 389 incoming edits,
43 impact bowls and 346 skids. All thirteen recorded 27 floor samples
in 4383, 4390, 4397 and 4404 use journal 12, before the energy filter.
Both bodies use the high-energy view. The full journal is captured on
27 and evaluated independently at the simultaneous 29 sites. The six
additional edits at request end occur after this event. At the 4419 pose
the incoming and next full views give −2.508 and −2.186 m for the same
wall point. Truncating the final terrain would give different bytes.
The old and next views in the table hold the pose fixed across the edit.

## Displacement bounds

[Geometry](geometry.py) uses deformed solids with their original offsets.
The fresh point was found with a 256 × 65 wall search. One physical point
is sufficient to disprove clearance. The [bound](results/feasibility.csv)
then covers **every** translation inside the budget without a search over
candidate directions.

For point radius `r`, budget `b`, planet radius `R`, and tangential
displacement length in `[u,v]`, the radial gain is at most
`sqrt(b²-u²) + v²/(2(r-b))`. The body-fixed site moves at most
`R v/(r-b)` because radial projection is Lipschitz on that segment.
Use the resulting distance interval to each crater. For a lower floor
bound take the increasing rim factor at the near endpoint, the decreasing
factor at the far endpoint, and the deepest available excavation. Include
the maximum possible reachable skid depression using its chord and
sagitta. The nearest skid has over 2.55 m margin at the fresh site.

With 1 µm outward numerical padding, even one interval gives upper
clearance −2.91 mm. Sixty-four bins tighten it to −27.357 mm on both
beds. The old wall remains at least 3.314 m inside the substrate and
2.962 m inside the full surface. A separate lower bound on the **entire**
29 cylinder allows all reachable positive lips and every 100 mm motion.
It clears the two surfaces by at least 216.1 and 184.1 mm respectively.

[Pair bounds](results/pair.csv) use the inscribed 256-sided hulls at the
projected pose. Translation can reduce their depth by at most relative
travel. The pre-existing depth at 4403 is 1.88–2.03 mm. Immediately
before the final ground solve at 4404 the pair has **at least 59.837 mm
clearance**. During the straight ground translation the first possible
pair intrusion lies between 58.606 and 63.115 mm along the 1.154095 m
path. A separating support plane at both ends certifies the entire
prefix. A positive inner depth certifies intrusion by the far bracket.

[Every other solid](results/neighbors.csv) is tested at the synchronized
epoch, with no broad-phase omissions. For each arm, a separating plane
uses analytic circular or box supports at both ends. Projection onto
that plane is affine over a fixed-orientation translation. For the
budget balls subtract 100 mm from the initial margin, covering arbitrary
paths within those balls. Both sweeps at 4404 and the following split
clear all 120 other solids on 29 bodies. The tightest external margin
over the budget tests exceeds 2.99 m against 24. The bounds apply to
the instantaneous translations. Earlier rotating trajectories of
unobserved neighbors between synchronized poses remain unbounded.

## Work and controls

[Energy](results/energy.csv) differences use rotating-frame kinetic energy
including spin, central gravity and centrifugal potential. Hold inertial
velocity fixed for the placement term. The 4397 pair is opening at
11.822 m/s with no pair impulse. Its split adds 180.202 kJ.
At 4404 the floor delivers 668.802 N·s. Placement adds 3.48 J of kinetic
energy and 262.964 kJ of potential. Velocity response removes 21.426 kJ,
leaving **+241.542 kJ**. The pair is opening at 15.296 m/s with zero
normal impulse, zero allocated loss and no start. Its subsequent
95.791/4.209 mm split adds 17.24 J. There is no added retry, second
impulse or claimed energy saving. The failed geometry screen ends the
intervention before applying any trial displacement.

[Timeline](results/timeline.csv) checks the preceding and subsequent
controls independently.

* At 53/4078 the last ground translation is 26.985 mm, from at least
  21.253 mm projected clearance to 1.398–2.021 mm overlap. Closure is
  90.484 m/s with a real 899,192 N·s normal response. At 56/4287 the
  separate peak reaches 1.558 m.
* At 58/4410 the pair still overlaps by 978.665–979.070 mm.
  Publication is 849.05–849.26 mm. At the first cut after one elapsed
  tick the pair is still 352.42–352.73 mm deep. After two ticks it has
  at least 611.82 mm clearance. The wall still lies 2.053/1.901 m
  underground at that later cut. At 61/4552 the 1.256630 m translation
  leaves at least 244.35 mm pair clearance throughout the final sweep.
* Unmodified dry 250 retains 568.53–568.58 mm at the first 10/11 cut,
  already present before the cut. Both archived speeds match at one and
  four workers across 181 requests with no reversals or limit stops.
* The restored slow 2679 case from `e2bc690b` uses full low-energy
  selection. A 30.395 mm lift adds 13,581.83 J while the chosen pole
  is 826.502 mm clear and the wall remains 196.50 mm buried. All ten
  original streams at both worker counts match in the 2675–2686 window.
* The `9b6da432` projected-hit case uses a rejected variant. Its p11/p12
  toggle of 1.151410 m at 0.98555234 s is checked separately and supplies
  no state, geometry or timing to the ordinary case.

## Reproduce

Run in a checkout with the local Git objects and an unused task directory.
These checks need Python 3.11 or newer and no game build.

```sh
d=dist/21-floor-feasible
r=benchmarks/encounters/floor-feasible
mkdir -p "$d/inputs"
echo '*' > "$d/.gitignore"
git archive a3dbd209 benchmarks/encounters/{cut-depth,impact-depth} | tar -x -C "$d/inputs" --strip-components=2
git archive e2bc690b benchmarks/encounters/rest-pair | tar -x -C "$d/inputs" --strip-components=2
git archive 9b6da432 benchmarks/encounters/projected-hit | tar -x -C "$d/inputs" --strip-components=2
python3 -B "$r/test_study.py"
python3 -B "$r/study.py"
```

The original cut observer kept only the two selected solids after tick
51. [The supplemental archive](results/neighbors.json.gz) comes from
the already pinned `73b15770` dry3 observer, binary `c2ed502a`, on
the same unmodified 457 source. The earlier after1 capture lacked the ground
and tank streams. Its pin remains untouched. All nine supplemental streams match
across worker counts, including all 181 request markers and starts
against the original. Match each detailed phase by tick, epoch, duration,
body count and order before using the original serial numbers. Pair
solids agree exactly. No compiler or instrumentation changes were needed.

Optional local raw replay uses retained controls and a new output name.
The first command rechecks the full original archives and restored slow
grid. The second recaptures only the missing observer detail in private
temporary directories under the task output. Compare decoded JSON on
Python versions with different gzip encoders.

```sh
p=../wt-ad1cbea9-ac1/dist
python3 -B "$r/archive.py" "$p/21-cut-depth/probe1" ../wt-90e808c5-73e/dist/20-crater-coast dist/21-impact-shift/dry4/frozen
python3 -B "$r/capture.py" "$p/21-impact-depth/dry3" repeat
cmp "$r/results/neighbors.json.gz" "$d/repeat/neighbors.json.gz"
```

# Why two Saturn V fragments keep striking each other

The dry crater at `525f8ccf0a14e21313cb15b7510b9045006962ab` has a **real
rocking and correction cycle** under repeated equal time targets. A
single contact point arrests a closing rim. The position solver then
pushes the upper tank up against gravity, while the lower engine cluster
is constrained by the ground. Gravity closes the gap again, often at
a different point. Rotation contributes enough to cross the reporting
threshold in 987 of the 4,136 starts. Most starts occur in requests
that begin with the pair already overlapping.

The ordinary game clock follows a different breakup and parks all the
debris. This is a bounded, offline diagnosis of `20-rest-pair` on model 457.
The original observations are in
`565f9873:benchmarks/encounters/crater-coast/README.md`. There is no
runtime change, speed claim, model 459 data or tolerance change here.

## Three clocks

All ticks start at zero. Both parked cases seat the first stack for
one control interval and invert the other one metre above it. Fly launches
at epoch zero and pitches from tick 120.

* **Game** runs the actual `pilot::Run::tick` at 1×.
* **Natural** runs the Saturn example schedule with one `Flight::step_to`
  request for the current epoch plus 1/60 s per tick, accepting an early return.
* **Common** adds 1/60 s to the previous target and immediately refills
  each shortened call to that target. At 500 m/s tick 20 refills from
  0.3553770436753031 s and tick 1543 from 25.746581252415794 s.
  Tick 600 starts at 10.016666666666744 s and tick 1800 at 30.016666666666243 s.

| Case | Calls | Starts | From tick 600 | From 1800 | Last start | Parked at end |
|---|---:|---:|---:|---:|---:|---:|
| Game 500 | 7,200 | 799 | 13 | 0 | 1459 | 33/33 |
| Common 500 | 7,202 | 5,006 | 4,136 | 3,276 | 7199 | 29/31 |
| Game 250 | 7,200 | 452 | 18 | 0 | 701 | 29/29 |
| Common 250 | 1,801 | 291 | 0 | — | 373 | 30/30 |
| Game fly | 7,200 | 315 | 315 | 0 | 1118 | 12/12 |
| Common fly | 1,801 | 255 | 255 | — | 958 | 13/14 |

In game order 500, 250 and fly the last moving debris park at ticks
1524, 2007 and 4302. [All controls](clocks.csv) matched byte for byte at
one and four configured workers, including both short and long game runs.
The pool requires ten active pieces, so the two-piece tail itself is serial.
Natural and game match at 500 for 7,200 calls and at 250 for 1,800.
For fly the pilot samples controls every tick. Only the state hash differs
at ticks 0–119. Events, clocks, work and final terrain match through 1,800
calls. The natural and common exports match the prior repaired observations.
Neither 500 schedule on the original pre-repair control has a start after
tick 599. These schedule differences prevent attributing a given fragment
trajectory to a change in the contact solver.

## Counting impulses

The lower body 10 is the 57,696.95 kg five-engine cluster. Body 11 is
the 65,936.37 kg dry S-IC tank lying across it. Their masses, gear state
and lack of thrust or active structural modes hold throughout the late
interval. The closest solids are the failed mount disk and the shortened
barrel. At the saved poses their half lengths are 0.335 and 10.98212 m,
with radii 5.0292 and 4.02336 m. All 9,123 coupled solves have one mutual
row, indexed 0/0, and 7,350 also have floor rows. The solver found 9,080
positive normal pushes.

[Independent reconstruction](impulse.py) matches all 4,136 start times,
speeds, net impulses and allocated losses in order. A positive push with
point closure **above 0.25 m/s** qualifies. There is no requirement that
the pair separated since the previous report. Of these events 3,840
began their request already overlapping in the static query, 3,915 follow
another positive push within a control interval and 3,899 occur at a
solve endpoint. There are 3,861 distinct ticks and 4,135 distinct epochs.

The two starts at 50.144906125092945 s on tick 3007 are separate solves.
The first takes 0.004015071 s and changes normal speed from −0.734598 to
+0.00000048 m/s with a 32,684 N·s normal push. The second takes zero time
and changes −0.325502 to −0.000016 m/s with 13,527 N·s. The arms on
body 11 differ by 5.77 m. This is the only repeated start time.

The centre speeds relative to the rotating ground have RMS values
0.0783 and 0.2437 m/s across the 6,601 published requests. The pair
simultaneously pass the 0.025 m/s and 0.01 rad/s quiet tests after only
95 solves, including two starts. Sleeping together also requires a stable
pose and load path for the observation interval. The lower centre moves
from (−2.790, −2.242, −0.081) to (−2.727, −2.240, −0.201) m. The upper
one moves from (−1.615, 4.554, 0.061) to (0.543, 4.230, 3.171) m.
Both remain awake.

## Energy over the 110 s tail

[Accepted increments](ledger.csv) from tick 600 through 7199 are grouped
by the operation ending each increment. Positive work adds mechanical
energy in the ground frame. Both pieces are included once.

| Operation | ΔK with spin (J) | ΔU with centrifugal term (J) | Total (J) |
|---|---:|---:|---:|
| Free advances including gravity | +19,143,564.92 | −19,143,747.34 | −182.42 |
| Individual terrain responses | −7,248,566.95 | +5,785,531.10 | −1,463,035.85 |
| Coupled impulses including floor | −11,928,741.24 | 0 | −11,928,741.24 |
| Coupled separation through rest check | −4.02 | +13,149,934.08 | +13,149,930.06 |
| **Final minus initial** | **−33,747.30** | **−208,282.16** | **−242,029.46** |

The pair **loses 242 kJ overall**. Position work still replenishes much
of the loss. The upper barrel alone gains 13.478 MJ of effective height
energy in the coupled split while the lower disk loses 0.328 MJ. The
upper centre travels 20.94 m cumulatively in these corrections.
`Workspace::separate` solves translations with floor constraints, adding
clearance limits for a piece without a floor row. Of the 13.150 MJ
of split potential gain, 10.069 MJ occurs with floor rows. The rest occurs
in solves without velocity floor rows. The −4.02 J kinetic change agrees
with changing the point at which the rotating ground velocity is subtracted.
There is no spin energy change in those shifts. The separate terrain
response includes the actual final displacement and pose after sustained
support drift correction. The free residual includes air and integration
effects that were not separately measured.

Two [short replay windows](cycles.csv) gain energy even after accounting
for every term. Ticks 2675–2686 gain 2,066 J and ticks 7190–7199 gain
360 J. The other four windows lose energy. Each window starts and ends
at a prescribed clock boundary, with no assumption of identical poses
at the two ends.

[Impulse work](impulses.csv) is dissipative in every coupled solve with
nonzero net work. Restitution gives no positive return in any logged row
or individual ground solve. One row permits a small negative target speed
for an existing gap. No velocity bias supplies the height gain.
Signed losses on the mutual and floor rows total 11.828 and 0.101 MJ.
The solver distributes nonnegative shares within the contact group.
Its mutual allocation is 11.710 MJ, of which **9.535 MJ** belongs to
reported starts. Neither share should be added to the kinetic loss again.
The maximum per-solve discrepancy between delivered kinetic change and
independent signed work is 3.65 × 10⁻⁷ J. The largest per-body momentum
residual is 5.92 × 10⁻⁹ kg m/s.

## Which surface moved the tank

The diagnostic records the journal **before** `Debris::step_piece`
selects a surface. All 35,159 accepted choices have low energy and
`same_snapshot` confirms that the selected surface is the incoming full
journal. At every choice the substrate is a distinct snapshot. Peak
sampled kinetic energies are 12.35 and 66.08 kJ, below the 250 kJ switch.
The coupled footprint and the extra separation constraint both take
`&world.terrain` directly. Full versus substrate centre tangent gaps have
opposite signs for 1,955/1,955 lower and 5,430/6,555 upper separation
queries without existing floor rows.

The ground solver uses a shifted sphere tangent near each centre. The
observer re-evaluates each chosen material point at the unprojected pose
and exact epoch on the edited radial floor and on the substrate under
shallow marks. Of the upper tank's 3,069 touching solves, 3,068 have
positive minimum direct clearance at those points. All 331 loaded upper
floor rows in coupled solves are also clear at their chosen points.
All 8,935 loaded lower floor rows are buried. A single chosen point does
not bound the hull.

[Tick 2679](transition.csv) exposes the transition also seen in early
impact diagnostics. At 44.675 s the upper tank has one separating point
25.882 mm inside the tangent, `touching=false`, and no applied correction.
At 44.68333333333208 s that point set has one closing point. The tangent
is penetrated by 30.395 mm while the chosen point is **826.502 mm above**
both radial surfaces. `GroundPatch::project` now moves the centre 30.395 mm
along the tangent normal. The actual centre rises 21.374 mm along pad Y.
Kinetic energy falls 210.59 J and effective potential rises 13,792.43 J.
The net input is 13,581.83 J. The next pair start on tick 2681 closes
at 0.779 m/s and loses 13,883.86 J in the coupled solve. Across all 272
upper transitions from a negative-gap, non-touching ground sample to a
touching sample the ground response contributes +0.645 MJ net.

An independent [nine-ring, 64-azimuth sample](wall.csv) on the actual
barrel at that instant finds a different point **225.08 mm below** the
edited bed. At that very point the tangent reports +486.63 mm. The minimum
substrate gap across the grid is −216.56 mm at another azimuth. After
the shift, the edited bed still intersects a sampled wall point by
196.50 mm. These are radial penetrations on a finite wall grid. They
do not bound unsampled depth or prove the whole tank clear. The projection
issue and the repeated coupled lift both matter. Changing the reporting
threshold or parking the pair would hide the contact.

## Strict pair geometry

For each publication from tick 607, the static query covers all six
solid combinations and matches each original gap. **3,437 of 6,594**
exceed 50 µm. At the extra internal samples, the maximum reported depth
is 22.625 mm before coupled delivery and 0.828 mm after separation.
The publication result is not a continuous bound.

[An independent calculation](depth.py) uses the oriented frusta, offsets
and centre difference at the same stored pose. It expands a polytope
inside their Minkowski difference. A nearest face gives the lower estimate
and a fresh analytic support plane gives the upper one. The stopping
width is 0.01 nm. [The extremes](extremes.csv) also repeat with an initial
simplex based on centre difference alone and 0.001 nm stopping width.

* At tick 4820 the engine reports a **65.263 nm excess**. The independent
  excess at that pose is **0.469–0.474 nm**.
* The largest independent upper estimate occurs on tick 3660, with excess
  **5.155–5.160 nm**.
* Of the 6,072 reported penetrations checked for the selected 0/0 pair,
  1,552 are entirely above slop, 4,502 entirely at or below it and 18
  straddle it. Three small reported penetrations even have separating
  planes, including tick 2858. The other 522 publications lack a positive
  reported depth and were not independently classified.

These are numerical bounds conditional on the stored binary64 geometry,
without interval arithmetic for roundoff. They do not retest every other
solid or resolve uncertainty in the planet-scale positions. The engine
uses a 50 nm query tolerance. The strict failure remains open.

## Method and replay

The [observer](observer.rs) runs only in a private library-test archive.
[Hooks](observe.py) attach observations to a fragment's private trial.
Discarding or replacing the trial drops those observations. Traces are
excluded from snapshots. Every accepted call must progress, agree on
the epoch across all bodies and avoid the encounter cap. [Checks](check.py)
cover prior clocks, work, state hashes, event sequence, gaps and terrain.

Subtract the primary state, ground velocity Ω×r at the centre and
planet spin from the respective motion terms. Rotate through the negative
planetary angle to express position, velocity, spin and the two basis
directions in the launch frame with +X east, +Y up and −Z north.
The kinetic terms are ½m|v|² and ½ω·Iω for relative spin in the current
craft tensor. Potential relative to pad r₀ is
m[μ(r−R)/(rR) − (|Ω×r|²−|Ω×r₀|²)/2]. Signed loss from a row with
impulse J is −J·(v_before + v_after)/2, using the relative velocity at
the common contact point, including rotation and the moving floor.
The maximum discrepancy from the solver's point velocities is
1.36 × 10⁻¹⁰ m/s.

The [six compressed KSS fixtures](snapshots.xz) are synthetic stock fleets
at ticks 600, 2675, 3004, 3658, 4816 and 7190. They contain their full
terrain and require model 457. [Reference hashes](expected.csv) come
from uninterrupted calls. The [12 independent restarts](checks.csv)
match all ten streams, including the double start at 3007, both geometry
extremes and the final active tick. Each restart advances 10–12 control
targets with no need to regenerate a breakup. From this checkout on the
project Mac, build the pin once and run the bounded checks with Python 3.11+
and assertions enabled.

```sh
set -eu
r=benchmarks/encounters/rest-pair
d=dist/20-rest-pair
bash "$r/build.sh"
python3 -B "$r/test_depth.py"
python3 -B "$r/replay.py" "$d" "$d/restart"
cmp "$r/checks.csv" "$d/restart/checks.csv"
cmp "$r/cycles.csv" "$d/restart/cycles.csv"
```

The full run adds the eight crater tests from
`9807b7547f610242609333a35e926cfa07b520d3`, five slow stack and wake
tests and twelve adjacent checks. All 25 passed at each worker setting.
Use the original sibling deposit read-only.

```sh
old=../wt-90e808c5-73e/dist/20-crater-coast
bash "$r/run.sh"
python3 -B "$r/check.py" "$d" "$old" "$d/checked.csv"
cmp "$r/clocks.csv" "$d/checked.csv"
python3 -B "$r/replay.py" "$d" "$d/packed" --pack
cmp "$r/expected.csv" "$d/packed/expected.csv"
python3 -B "$r/report.py" "$d/workers-4/common-500" "$d/audit"
for name in ledger impulses wall transition extremes; do
    cmp "$r/$name.csv" "$d/audit/$name.csv"
done
```

On `wt-f5c4d0a2-648` the retained `dist/20-rest-pair/observer` has SHA-256
`fc7512cffa065b73dd574b7862e79aae51d540f3cbc2c31fecc8fb682c8056e3`.
Use fresh output names with that pin. `workers-{1,4}` contain the full
exports, `packed` contains the short windows and `audit` holds the detailed
reductions. `selection.csv` records journal choice, `bed.csv` records
standalone contacts, `floor.csv` records coupled witnesses, and `limits.csv`
compares full and substrate tangents. The final field of `shapes.txt`
contains two Rust debug records with embedded commas. Distances are metres,
times seconds, velocities m/s or rad/s, impulses N·s and energies joules.
In `ledger.csv`, `frame` is the part of kinetic change due to moving the
subtraction point at fixed inertial velocity. It is already included in K.

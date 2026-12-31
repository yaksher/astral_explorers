# When the FiveF1 shoulder enters the S-IC

**14-attachment-depth, offline only.** The original 250 m/s dry encounter
crosses 300 mm while the engine and tank still occupy one structural row.
At release, 180.443 mm of centre penetration plus 388.135 mm from shoulder
tilt put the circular rim 568.578 mm inside the tank proxy. No cut, change
in radius or separate-body position correction is needed to create this.
The first pair solve receives that overlap intact. This tests collision
solids. It does not establish what sheet metal would occupy after crushing.

## Which trajectory

The private observer uses corrected dry source
`525f8ccf0a14e21313cb15b7510b9045006962ab`, model **457**, with
[the original parked setup](../impact-depth/README.md). All times are
absolute game seconds. One setup tick precedes placing the approaching
ship. The joint fails in the first encounter tick, so earlier encounter
ticks do not exist. The fixture covers the initial pose, every recorded
structural interval through the cut, and accepted and published poses
through ticks 1 and 2. Sequence numbers are local to each speed.
The 250 m/s witness is [the attached control](../cut-depth/README.md)
at sequence 109. The later 500 m/s 27/29 collision there is a different pair.

The cylinder on instance 15 is the S-IC. Instance 16 has one broad
shoulder and five tapered bells. Track instances through owner, slot and
feature renumbering. At 250 m/s the pieces move together from owner 1 to
6 to 10. The final cut transfers the engine to 11. At 500 they move
from 1 to 5 to 9, the engine moves to 10, and the tank later moves to 11.
Use the absolute centre plus each solid's world offset. Comparing offsets
alone would mistake a change of reference for motion.

## Where the depth appears

[The native ledger](results/native.csv) follows the accepted member
motions in `transient::respond_row`. The observer attaches records to
the trial hull and exports only after the accepted world swap. A cut
or another response can follow at that very same epoch.

| Speed | Sequence | Stage | Upper depth (mm) | Mixed travel (mm) |
|---|---|---|---:|---:|
| 250 | 1–11 | Initial assembly through the first craft impulse | 0.004739 | 0 |
| 250 | 12 | First structural advance after the shock | 115.444 | 96.070 |
| 250 | 16 | Last accepted pose below 300 mm | 200.522 | 165.239 |
| 250 | 23 | First accepted pose above 300 mm | 324.610 | 263.342 |
| 250 | 91 | Last intact pose | 511.455 | 395.734 |
| 250 | 103, 109 | Failure, then before cut | 568.578 | 429.582 |
| 500 | 12 | Last accepted pose below 300 mm | 229.073 | 191.325 |
| 500 | 20 | First accepted pose above 300 mm | 338.193 | 282.351 |
| 500 | 54 | Last intact pose | 460.408 | 383.950 |
| 500 | 61, 62 | Failure, then before cut | 524.316 | 436.550 |

At 250 m/s, sequence 7 delivers a 170.129 MN s normal impulse on
slot 6 of the parked stack at 205.527 m/s closing speed. The shoulder
is still flush to within 4.739 µm. The first 694.444 µs response uses
981.195 MJ of row pulse work. The engine is already tilted into the
tank before ground contact. The floor shifts the entire assembly
48.538 mm, delivers 8.148 MN s and raises the engine part damage
from 0 to 100. At 500 m/s the opening impulse is 338.576 MN s at
411.001 m/s closing speed. The corresponding ground shift and impulse
are 95.900 mm and 16.143 MN s. The two solids' relative poses are
unchanged by these calls. Later terrain calls before release add zero
translation and impulse. The ground response can still affect the
following loads and vibration.

At 250 the first failed link in the observed row is 5 at sequence 16.
At 500 links 5 and 4 fail at 12. In each next row, links 2 and 1 fail
on the first deep step while the tank and engine remain joined by
link 11. At 250, 90.681 mm centre motion plus 233.929 mm tilt already
exceed the limit there. The next owner retains the same attachment
as link 9. During sequences 52 through 91 it receives no fresh pulse
budget, yet the depth grows from 380.432 to 511.455 mm. The final
849.676 µs step at 250 begins with link damage 0.008615 and consumes
409.131 kJ. The commit changes the pose. The material update marks
the socket open and drives damage to 1. At 500 the final 208.332 µs
step begins at damage 0.002083 and consumes 36.215 kJ. The centre and
tilt contributions end at 138.436 and 385.880 mm.

## What the joint measures

With tank axis n and engine axis u, project the centre of the engine's
upper cap relative to the tank's lower cap on n. Add R |n × u| for
the rim, with R = 5.029200077 m. This is a separating translation along
one direction. [The independent hull check](../impact-depth/hull.py)
inscribes regular polygons in the circular end caps, tests face and
edge-cross axes, and uses exact circular support on a candidate axis for
an upper bound. Positive inner depth certifies overlap. Negative upper
depth certifies at least that much projected clearance. The two bounds
are computed in f64 without a formal rounding proof.

The continuous installed socket is forward, with normal (0,−1,0).
Its reference remains fixed even as plastic rest changes. The recorded
`x` fields give each member's translation and rotation vector. At each
socket arm r the linearized shift is translation plus rotation × r.
The engine shift less the tank shift gives relative travel. The joint
opens at 100.584 mm tensile extension or when the root sum square of
shear, half normal travel in compression and lever times relative
rotation reaches 402.336 mm. The latter combines 100.584 mm fracture
with 301.752 mm crush. The lever is 5.029200077 m. These are material
limits. They do not bound the deepest point of a tilted rigid rim.

[`Material::advance`](../../../src/structure.rs) allows overload folding
on a continuous socket above twice the yield ratio while closed. It
changes rest and accounts for strain loss. At 250 the link's cumulative
dissipation reaches 82.080 MJ, including history updates. That value
does not isolate one fold. The recorded member poses, cap dimensions
and cut fixtures show no compensating change to the contact envelope.
The tank and shoulder remain full cylinders of half-lengths 18.232121
and 0.335 m. All seven shapes retain their dimensions through the
release solve. Later bell deformation is outside that claim.

The [23-fast-split guard](../../../src/transient.rs) permits a retry
only for uncoupled positive pulse energy with no re-seated socket anywhere
in the row. For a continuous, still closed link and h above 1/122880 s it
tests proposed axial closure against twice the mixed allowance plus one
fracture length, 905.256 mm here. That guard cannot catch this motion.
The check concerns the target link on accepted substeps. It does not
count discarded proposals for other links. Six of eleven 250 steps
and all six 500 steps have the positive-energy eligibility flag. Axial
closure on the final step reaches only 188.780 and 146.681 mm.

## Bracketing the first crossing

[The interval check](measure.py) replays each member's accepted
midpoint segment as x(t) = x₀ + t(v₀ + at/2). It recovers material
coordinates by undoing the initial pose, then reapplies the normalized
quaternion [rotation/2,1] at t. Both members' reconstructed endpoint
centres and axes must agree with the recorded Step::commit poses within
1 nm and 1e−10 respectively. Material::advance then updates damage and
rest. The poses on either side of this material call match.

To rule out an earlier crossing, split the segment in time and use
the tank end-plane axis at each midpoint as a fixed direction for
that interval. Bound each solid's projected travel by the larger
endpoint value of |v| + reach × |angular rate| times half the span.
The rate vectors are linear in time and normalization of [w/2,1]
bounds orientation speed by |dw/dt|. Reach includes the offset to
the solid plus its bounding radius. Reject an interval only if its
projection bound lies below 300 mm. Search left first. Starting with
the earliest unresolved interval (shorter than 50 ns), require a
positive inner-hull depth above 300 mm within the next microsecond.
[The times below](results/crossing.csv) describe a reconstruction between accepted states.
They are not additional solver samples.

| Speed | Earliest possible (s) | Confirmed by (s) | Native joint opening (s) |
|---|---:|---:|---:|
| 250 | 0.0229775897 | 0.0229785898 | 0.0258689841 |
| 500 | 0.0198256664 | 0.0198266665 | 0.0205311377 |

## A local subdivision check

[The observer](clone.rs) clones the complete structural state and pulse tail before
each eligible short response, uses the same loads and requested duration,
and divides just the prepared step size by 1, 2 or 4. Every clone has
its own work and excursion storage. It runs the native row solver up to
its own return and never feeds state back. Durations and returned failed
link IDs matter more than agreement at an unrelated endpoint. Joint IDs
are row-local and can change at cuts. All 17 grid-1 traces reproduce
their native records exactly. [All 51 returns](results/grids.csv)
include elapsed duration and failed links. A short return with an
empty failure list remains a short return. The observer did not log
seizure IDs.

| Speed | Native endpoint¹ | h depth (mm) | h/2 depth (mm) | h/4 depth (mm) |
|---|---:|---:|---:|---:|
| 250 | 23 | 324.61 | 266.48 | 234.44 |
| 500 | 20 | 338.19 | 278.90 | 244.76 |
| 250 | 103 | 568.58 | 541.92 | 527.15 |
| 500 | 61 | 524.32 | 492.75 | 492.76 |

¹ Each sequence identifies the native accepted endpoint. All three
clones start from that interval's original input. Depths use the
projected upper bound at return.

For the first 300 mm crossings (23 and 20), **both finer grids stop
early on other-link failures**. Their smaller depths are at earlier
epochs. There is no continuation through those alternate cuts. For the
last-break tests (103 and 61), the clones **start already embedded**
by 511.455 and 460.408 mm respectively. At 250 m/s both finer grids
open the target link, but differ by 14.77 mm, failing the 1 mm screen.
At 500 m/s the finer depths agree locally within 0.01 mm, already well
above 300 mm. This is a set of independent one-row experiments. No
fully refined trajectory or converged shallow rupture has been shown.

## What the first separate-body solve receives

[Both sides of release](results/release.csv) preserve all seven cap
pairs to within 1 nm. Before the cut the two shapes have indices
12 and 13 on one owner, slots 8 and 9. After the cut the tank keeps
index 12 while the single engine member starts at index and slot 0.
The old slot 9 is reused by a different member. All five bells clear
the tank by at least 160.94 mm at 250 and 204.88 mm at 500. The tank
and broad shoulder were ineligible as an interbody pair until release.
The original two spacecraft had already collided.

Both cuts partition 2,710,023.71 kg into 2,652,326.76 and 57,696.95 kg.
The S-IC retains 603,666.251 kg of fuel and 1,370,322.389 kg of oxidizer.
There is no fuel shift or tank rupture at the cut. The first solve
has zero elapsed time and leaves the poses unchanged. Normal impulses
are 1.545 and 4.933 MN s at closing speeds 27.384 and 86.053 m/s.
Both momentum residuals stay below 1e−6 N s after including the
other concurrent contact on the tank owner. The tank damage rises
to 37 and 100 respectively. The 500 m/s solve also queues a sudden
rupture with the full contents still present.

[The timeline](results/timeline.csv) uses 128-sided inner hulls at
accepted, cut and published boundaries. The respective native, clone
and crossing checks use 192, 96 and 256 sides. Inscribed lower bounds
can vary with basis and polygon alignment. A blank lower bound means
no certified positive depth.

| Speed | Opening accepted peak (mm) | Same-time cut phase (mm) | Published 0, 1, 2 (mm) |
|---|---:|---:|---|
| 250 | 652.666–652.667 at 139 | 601.644 at 146 | 306.754, −0.297, −4.130 |
| 500 | 641.755–641.756 at 123 | 541.756 at 130 | −61.352, 233.784, −162.297 |

The earlier 619.411 mm value at 250 sequence 134 is a cut-phase peak.
The accepted pose before the next correction goes deeper. Values above
are sample bounds, with negative numbers denoting projected clearance.
[Elapsed tick brackets](results/recovery.csv) give the records around
one and two 60 Hz ticks from release and the opening peak. At 250 the
two samples bracketing release +2 are clear.

At 500 the pair first clears at 231. At 459 (0.047027629 s) a distinct
floor projection on the detached engine takes at least 190.56 mm
of projected clearance to 589.950–590.015 mm overlap. For this
comparison the saved `later` floor row comes from the two earlier
impact-depth dry3 runs. The epoch, final engine centre and all seven
shapes match. Undo only the recorded centre translation at that pose.
The two samples around release +2 have opposite signs, as do those
around peak +2. Do not certify recovery at those exact instants.
Publication 2 is clear. This later floor edit is separate from the
attached opening problem.

## Decision and limits

The first violation lies in **attached material motion represented
by overlapping rigid envelopes**. An earlier search for the native
break alone leaves the inherited deep poses. A narrow next experiment
would track compressive travel at the loaded rim of a continuous,
fixed-reference shoulder during the material step. Compare the rigid
envelope to an explicit local crush profile with its own work and
remaining thickness. Require the same failure sequence and convergence
on the full row, conservation at transfer, the 100 mm target and 300 mm
brief ceiling, and unchanged low-speed and re-seated controls before
considering any change. There is no evidence here for a post-cut shove
or a new rupture threshold.

## How to reproduce

Run the portable check from the repository root with Python 3.10 or
newer and assertions enabled. It uses only the standard library and
the sibling impact-depth geometry and record helpers.

```sh
r=benchmarks/encounters/attachment-depth
python3 -B "$r/measure.py" "$r/results"
python3 -B "$r/test_measure.py"
```

[steps.json.gz](results/steps.json.gz) contains the selected raw records
and stream digests. Within each speed, `audit` keys by accepted sequence
and owner. Grid 0 is native. In a step row, t and e stand for tank and
engine. For x, v, a, travel and rest, three translations precede three
rotation components. Angular components are in radians. Length, mass,
time and energy use m, kg, s and J. Forces and torques are in N and N m
for external loads. Tail force and torque are pending impulses in N s
and N m s. Pose rows marked free and bed surround terrain response.
`shapes` uses the world-space witness format in impact-depth. The member
`pose` is relative to the assembly reference. `tanks.mass` repeats
whole-body mass on each member row. Count it once per owner. In `rows`,
push is the normal impulse and impulse is the vector including friction.
The solver's loss diagnostic is for that row. The structural work,
remaining pulse, dissipation, floor impulse and pair loss are distinct
accounts and should not be summed as independent sources of energy.

To regenerate from local controls, choose a fresh output name. This
requires Python 3.11+ for file hashing, the retained 20-crater-coast
and 23-gear-check records in sibling worktrees, this worker's
`dist/21-impact-depth/dry3` and the project's shared Cargo directory. The private
overlay archives the source revision, inserts the Rust fragments in
that disposable copy, serializes the build and binary pin under the
shared lock, and reuses the impact-depth replay driver in isolated
data directories. Run only outside a reserved timing window.

```sh
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
r=benchmarks/encounters/attachment-depth
d=dist/14-attachment-depth
python3 -B "$r/capture.py" build repeat
python3 -B "$r/capture.py" run repeat
python3 -B "$r/attachment.py" "$d/repeat" "$d/reduced"
python3 -B "$r/measure.py" "$d/reduced" --write
```

With one and four workers, all ten uncompressed stream hashes per
speed agreed. The complete 181 marker rows for each matched the
pinned dry model 457 control without reversals or limited calls.
The first three end states also matched the gear check's dry
`c522446d` (459) and combined `c2b07ca5` (461) windows. The combined
marker rows first differ at tick 161 at 250 and match all 181 at 500.
This comparison does not establish substep identity across models.

A rebuild can change the binary digest. Compare the reduced CSVs
and the selected event and state records. These are untimed captures.
No change to the game, persistence, orbital motion or live thresholds
is part of the study.

The retained local capture is in worker `wt-ad1cbea9-ac1` under
`dist/14-attachment-depth/probe1`, with executable SHA-256
`8c8060fe617faee6ec89f0fccf099f17cbe421edf0bc729bb16d5413a7956a81`.
The parent directory also keeps the initial export used for independent
review, before adding the concurrent contact and later floor sample.
Use the fuller fixture in this report for reproduction. The local
manifest covers 54 files and has SHA-256
`9f1a445913fd748c3b6d73e6adfa2cf5792ad729c2d6dc8c88715943bc6e97b8`.

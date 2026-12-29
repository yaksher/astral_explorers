# Slow lunar support on the ordinary trajectory

`20-lunar-support` · Evidence only, source `04ffed92d58354c07bd4daaa8f0612dd26bc92c1`,
same runtime as `e7f8db9b`, models 453/454. These are the two 0.5 m/s Moon
ground controls. The moving tank pair and guided descent use other fixtures.
No performance comparison, game changes or relaxed limits.

**Both starts have positive clearance under the stated coverage assumptions. The landing case enters the terrain
before the first response and stays partly embedded at rest.** The sloping
case responds while still clear, then rolls and slides into the surface later.
The existing 0.18 mm patch check passes in both cases. A tangent sphere can
disagree with the terrain across a 1.25 m diameter foot. Converting the same
distance from radial to normal coordinates cannot explain this result.

## Which surface, when

Signed gaps in mm. Positive means clear. Each entry is the independently
reconstructed tank-to-patch minimum followed by the lowest radial sample on
the lower face. The [measurements](surface.csv) retain the decimal epochs,
locations in polar coordinates, and the terms below. Row numbers are
the original event IDs. The time order of same-epoch responses matters.

| Event | ground-slow | ground-landing |
| --- | ---: | ---: |
| Initial, after placement | +1.000122 / +4.907139 | +1.000145 / +0.186083 |
| 1 ms, before any response | +0.501280 / +4.343420 | +0.499335 / −0.314743 |
| 3 arrival | +0.000104 / +3.777063 | +0.000109 / −0.813984 |
| 4 response | +0.000104 / +3.777063 | +0.000109 / −0.813984 |
| Free upper endpoint + 1/60 s | −0.005546 / +3.301016 | −0.004016 / −0.818104 |
| 13 arrival, 25 ms | −0.062636 / +2.794325 | −0.061190 / −0.875262 |
| 14 response, 25 ms | −0.000081 / +2.854332 | +0.000149 / −0.813921 |
| Free upper endpoint + 2/60 s | −0.004576 / +2.079296 | −0.003265 / −0.817329 |
| 34 arrival, 66.667 ms | −0.058068 / −0.531956 | |
| 35 response, 66.667 ms | −0.000055 / −0.478496 | |
| 69 arrival, 150 ms | | −0.056393 / −0.870256 |
| 70 response and 73 landed tick | | +0.000119 / −0.813743 |
| 406 landed tick, 2 s | | +0.000094 / −0.813767 |

**Start and first approach.** The unchanged [fixture](../../../../src/ground/fast_ground.rs)
uses a dry 250 kg tank and 800 kg capsule, no thrust or SAS. The surveyed up
directions are +Y and normalized (28500,1737400,2000). Four `Sweep::gap`
corrections along the surveyed normal set a nominal 1 mm gap. This is a
patch-relative initialization. The [launch hashes](launch.csv) pin the
original header and first three data rows including line endings in each
pose and frame file. These capture the actual three solid transforms, COM,
velocities, spin, mass, bed and epoch before tick 1. Whole inputs are also
[pinned](../../strike/audit/stock/inputs.csv). Initial spin is zero in
inertial axes. Relative velocity is −0.5 times the cylinder axis to
1e−10 m/s. The [release cover](release.csv) gives conditional lower
clearances of 4.802 and 0.081 mm for the tanks and >1.63 m for the pod
pieces. See [coverage assumptions](coverage.md).

Gravity alone carries each rigid approach until event 3. The landing case
already has a −0.064127 mm rim witness at 0.5 ms while the patch reads
+0.749943 mm. At 1 ms even a point 20 µm inward and 20 µm up from the lip
is 0.294689 mm below the surface. The first response at 1.993603 ms
therefore missed an earlier real intersection. The sampled low point
changes sign near 0.372 ms. The exact earliest continuous touch is unknown.

On the slope the conditional tank clearance at the end of this first
coast is at least 3.672 mm. The patch response at 2.001759 ms changes
velocity and subsequent motion. Between responses 33 and 35 the low
sample changes sign near 61.064 ms. This is the **already-responded**
path. The initial coast ends at event 3. The audit does not extrapolate an unforced slide past it. Bisection
refines a sign in the finite search only. Nanosecond root accuracy and
continuous extrema are outside the evidence.

**Recovery.** The original free upper patch epochs are 2.0019971371305185
and 1.99383902430112 ms. The 1/2 tick deadlines in seconds are
0.018668663803797184 and 0.035335330470463854 for the slide, and
0.018660505690967787 and 0.035327172357634454 for landing.
They lie inside accepted intervals 11→13 and 19→22. The two slide tank
clearance floors at these epochs are +3.196 and +1.974 mm under the
stated assumptions. Landing retains a submerged interior point at both.
These are evaluations at exact times of the accepted motion model,
not extra game states. No shortened `target` step or `free` pose supplies
a motion observation. No liftoff is required for settled support.

## Why the measurements diverge

The [surface check](surface.py) uses only the [public terrain reader](../../strike/audit/sample.rs)
for heights. It reconstructs the [one-metre survey](../../../../src/terrain.rs)
under the COM, independent of recorded contact points. The sphere of
radius 1,737,400 m is tangent there along the survey normal N. Inertial
positions are relative to the Moon, adding the recorded site origin to
each local solid center. The closest point on the dry tank is the sphere
center projected onto a closed radius 0.625 m cylinder of half-length
0.850000023841858 m, clamping axial and radial coordinates separately.
The gap agrees with the posted solid `gap_m` to 0.94 nm on checked poses.
The separate feature-based `Hull::clearance` in `hull_gap_m` differs
by <0.125 µm across all ordinary records. Its minima are −0.062756 and
−0.061309 mm. Neither small difference explains the measured immersion.

For the low sample q, let S be the sphere gap at q, P the survey plane gap,
F the radial field gap, and L its linearization from the terrain point
under the COM using a ±1 mm Cartesian stencil. [surface.csv](surface.csv)
stores lengths in mm, angles in degrees, time in seconds. Its decomposition
is an arithmetic identity. The derivative attribution is numerical.

| Term | Definition | Slow 34 | Landing 13 |
| --- | --- | ---: | ---: |
| patch | minimum sphere gap | −0.05807 | −0.06119 |
| feature | S − patch | +5.85714 | +0.01264 |
| curvature | P − S | −0.00051 | −0.00011 |
| stencil | L − P, including slope and distance convention | +0.66297 | −0.01233 |
| relief | F − L | −6.99349 | −0.81427 |
| radial | F | −0.53196 | −0.87526 |

On the 27.82° slope the selected support and lowest sampled rim point
are 1.195 m apart. The patch support itself has **+6.512 mm** of true
radial clearance. On the 0.392° landing site the two points are 0.801 m
apart. The patch support itself is 0.413 mm under the terrain. A line
search out along the estimated local field normal gives −0.471 and
−0.875 mm respectively. This is a directional measurement, without
claiming the shortest separating translation. Both sites still show
overlap 20 µm inside the solid in each direction, −0.509 and −0.855 mm.
The dense results refine the [earlier grid](../../strike/audit/stock/summary.csv)
of −0.531863 and −0.875259 mm. The shared terrain snapshots are identical,
unedited and checked against both the old and combined inputs.

[Contact history](contacts.csv) follows the same tank through each
arrival and response. The COM shift on each arrival row measures the
same-time net movement through response, including projection and pose
changes. The [patch projection](../../../../src/contact.rs) corrects
negative patch depth, with a 1 nm allowance. The first impulse alters
speed with under 2 nm COM movement. At landing 13→14 the COM moves
0.06134 mm, removing the patch intrusion while leaving 0.81392 mm
radial immersion. At slow 34→35 it moves 0.05161 mm. The patch point
ends moving at 0.00139 m/s relative to the Moon, the low rim at
0.08083 m/s and the COM at 0.16928 m/s with 0.07714 rad/s relative
spin. These speeds use translation, rotation and member motion at the
indicated sites. The sloping run ends Flying after four ticks.
The supported feature stays on tank 2, solid index 2. The lowest azimuth
can switch sides. It is a per-pose location, not a particle label.

## Sparse discriminator

[sparse.csv](sparse.csv) enumerates each offset of N equally spaced
queries on a 2,048-angle ring, sharing the offline samples. There are
512/256/128 distinct offsets for N = 4/8/16. Angle zero is normalized
axis × Z, increasing toward axis × zero-direction. Entries below are
worst **overestimates of clearance in mm** and counts of false-clear
orientations. `false_within` separately tests the numerical −0.18 mm line
for comparison only. The game limit remains on the patch.

| Pose | 4 queries | 8 queries | 16 queries |
| --- | ---: | ---: | ---: |
| Landing 0.5 ms | 0.244 / 280 | 0.077 / 24 | 0.020 / 0 |
| Landing 13 | 0.244 / 0 | 0.077 / 0 | 0.020 / 0 |
| Slide 62 ms | 3.493 / 442 | 1.050 / 186 | 0.275 / 58 |
| Slide 34 | 3.570 / 334 | 1.062 / 78 | 0.277 / 0 |

A fixed 16-query policy alone still misses the −0.085 mm slide witness
in 58/128 orientations. The narrow follow-up worth testing is to check
the whole loaded footprint before accepting support and refine the
terrain minimum along the motion when the plane is unreliable. Both
early support on the slope and late support at landing need checking.
Lifting from the patch foot alone cannot resolve a discrepancy on the
opposite side. No such policy ran here.

## Reproduce

Run at repository root on the stated base with these evidence files.
Use new output names. The retained `sample` binary SHA-256 is
`36925b1ac1088e9aaf58d6d9d6321f48e8c0f71e401bbfec9af60264b2708c54`.
The terrain source is unchanged from the earlier audit. The two complete
1,077-point-per-solid grid streams are regenerated and checked bytewise
by SHA-256. Retained deployed inputs can be copied elsewhere under the
same directory names.

```sh
a=benchmarks/encounters/lunar/support
s=/private/tmp/astral-11-strike-audit-745014cf-155/target/strike-audit
b=/private/tmp/astral-23-strike-integration-745014cf-7a4/target/strike-integration/bed
o=target/lunar-repeat
python3 -B "$a/export.py" "$o"
python3 -B "$a/check.py" "$s" "$b" "$o" "$o/reports"
for f in "$a"/*.csv; do cmp "$f" "$o/reports/$(basename "$f")" || exit 1; done
python3 -B "$a/test_support.py"
```

To avoid rebuilding, use the retained observer folder
`/private/tmp/astral-20-lunar-support-04ffed92-155/target/lunar/final`
as the third argument of check.py and a fresh fourth argument.
[export.py](export.py) adds read-only logging in a private source
archive. It runs the two existing unaltered tests with Cargo frozen,
offline, single-job. The [checks](check.py) matched all 124 plain
serialized states and both tick logs, the stock and prior observations,
and combined `prior` vs `prior-plain` captures. No lost time, edits,
mass changes, debris, extra owners or eligible interpart pairs.
The 0.05 mm interpart check therefore has no eligible pair in these
controls. [Four tests](test_support.py) cover an exact smooth sphere,
translated support, bad timestamps, identities, stages and bed IDs,
and reported signs, limits and decomposition. No performance measurements collected.

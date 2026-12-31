# Could the ground have loaded the S-II at this arm?

**21-ground-arm** · Original dry parked 500 m/s, model 457 at
`525f8ccf`. This check uses the [saved 21-cut-depth poses](../cut-depth/results/poses.json.gz)
from `a3dbd209`. It concerns only the first ground call on 27 in accepted
advance **53/4133**. It changes no physics.

**No single real contact can produce the recorded impulse and moment.**
A distributed load on real closing sites can reproduce both if the
requirements are positive pressure, the friction cone and no energy gain.
That explanation fails as a simultaneous, settled zero-bounce Coulomb
response. The distinction matters here because the solver's chosen arm
is in air while another part of the tank is deep in the ground.

## What loaded the pair

The whole S-II (27/0, instance 12) is dry, 23,450.73 kg, damage 100. Its
collision cylinder has radius 4.029200 m and half-length 10.716260 m.
Neither its shape, mass, body basis nor inertia changes across the call.
The other tank is the venting fore S-IC (29/0, instance 15). The
[cut and ownership record](../cut-depth/README.md#what-separated-and-when)
separates this free pair from [attached shoulder deformation](../attachment-depth/README.md).

The curved slide accepted 0.8995344002190967 to 0.9053770436753044 s.
The first 27 substep ended at **0.9008047199034023 s**, 1.270320 ms
in. Its ground call changed both centre velocity and spin. All other
free-to-ground pairs in the four substeps of 27 and twelve of 29
preserved position, orientation and velocities. The bodies have separate
internal clocks. Only the endpoints are common. There had already been
a distinct ground impulse on the preceding advance.

At the later direct response (4134), transport each of its two contact
arms in its own body frame and project inertial point velocities along
the final 27-to-29 normal. Positive means closing.

| Contribution | m/s |
|---|---:|
| Start on these arms and this normal | +6.711273 |
| Ground impulse on 27, centre velocity | +21.289365 |
| Same impulse, change in spin | +52.580433 |
| Subsequent rolling damping | −0.022560 |
| Other motion across the advance | −12.697492 |
| Arrival | **+67.861020** |

The ground contribution is +73.847238 m/s, mostly from the lever arm.
The initial cast used different support points and reported 0.005184 m/s
opening. The applied 72.208447 mm translation alone projects 68.032826 mm
along the final normal. The [accepted bounds](../cut-depth/results/advances.csv)
are 381.733–382.062 mm before the 424,176 N s pair response. A subtraction
of observed motion cannot predict the result of changing the ground law.

## Why the chosen point is clear

The raw TER7 bytes for key 7 come from immediately before terrain
selection. Of 359 edits, high energy selects 43 bowls. The full floor
also has 316 skids. At every witness, project that point to the rotating
Earth at its own epoch and subtract the edited floor from radial altitude.
These are dry floors. The centre tangent is the translated sphere in
`GroundPatch`, constructed at the centre with the one-metre slope stencil.
It sees a **−72.208446 mm** gap at the selected point.

At the *same free pose* journal 6 gives the arm +21.156 mm bowl clearance.
Journal 7 extends one remote skid and adds a bowl centred at the preceding
4125 projected ground arm to within 10 nm. Radius is 2.397539 m and
depth is 0.527459 m. The new arm site lies only 73.556 mm from that centre,
so this edit increases clearance by **526.466 mm**. It raises a different
site on the lip, increasing burial there by 134.176 mm. The bowl centre
is 9.665 m from the tank centre's radial site, outside that stencil's
reach. Journal 8 adds two remote skids. The load calculation only uses 7.

| Same material at the call | Free, bowls | Free, full | Projected, bowls | Projected, full |
|---|---:|---:|---:|---:|
| Selected arm | +0.547622 | +0.860059 | +0.620775 | +0.934136 |
| Exact end ring, same azimuth | +0.547622 | +0.860059 | +0.620775 | +0.934136 |
| Other wall witness | −2.855463 | −2.855463 | −2.787292 | −2.787292 |

All gaps are metres. The ground feature extends 2.861 µm beyond the pair
cylinder cap. Keep the solver arm for mechanics and check the exact rim
separately. The wall witness minimizes the substrate gap on the inherited
9 × 64 grid. It proves burial without bounding the global minimum.
At that site substrate-normal speed is −45.719 m/s before the call and
−8.895 m/s after the impulse at the projected pose.
[Material tracks](results.json) carry all three arms back to exterior
4132 and on to the accepted endpoint, holding journal 7 fixed for that
geometric comparison. Those two extra evaluations are not solver calls.

## Recovering the actual impulse

Coordinates use inertial axes with Earth at the origin. During contact
subtract Earth's carry at the projected centre and subtract Earth's
angular velocity from spin. The one point is on the translated sphere
after projection. `Shape::visit` supplies its local normal, slightly
different from the normal at the centre. The tank has no foot, drive or
rebound. Replaying 24 rigid normal and friction projections from rest
in impulse space matches the recorded vector within 0.00001 N s. The
normal push is 517,519.923 N s. Shear is 48,614.274 N s, using 0.09394
of normal load with a 0.45 limit. The incoming normal speed is −77.652 m/s.
Final point speed is 0.00484 m/s with +0.00122 m/s normal residual.

| Quantity about the centre of mass | X | Y | Z |
|---|---:|---:|---:|
| Arm (m) | 9.590638 | −6.251351 | 0.114095 |
| Impulse J (N s) | 73,626.52 | 511,743.44 | 53,740.15 |
| Angular impulse M = arm × J (N m s) | −394,335.86 | −507,001.94 | 5,368,211.14 |
| Later damping (N m s) | −838.64 | 2,468.61 | −1,878.03 |

The perpendicular lever is 10.401151 m. The saved ground state follows
`Debris::check_rest` and `Attitude::settled`. Undo `damp_rolling` by
multiplying the ground-relative spin by 1 + dt. The inertia tensor
times the recovered change in angular velocity then agrees with M
within 0.000001 N m s. Including damping in the contact would give
a 3,213 N m s discrepancy. Contact midpoint work is −20,555,100.64 J,
rolling loss 14,591.46 J, change of surface carry +1.02 J and change
in gravitational plus centrifugal potential +16,456.51 J. The local
mechanical change is **−20,553,234.57 J**. The endpoint dot product
below measures a different condition from midpoint work.

## Which explanations survive

**One point.** Every point giving exactly J and M is on the line through
the recorded arm parallel to J. Even a **100 mm radius tube** about
that line intersects the filled cylinder only where clearance exceeds
33 mm on both floors. This covers the entire translation. Any real
single point at or below a 1 mm contact band applying J therefore
misses M by more than **51,979 N m s**. A centre of pressure need not
itself touch terrain.

**A distributed, passive load.** [Six-point certificates](support.py)
are provided separately at each pose on each floor. Each uses six barrel
sites at exact radial zero crossings, numerically within 0.1 µm. The
first four axial positions measured from the negative cap are 0.2, 0.2,
3 and 5 m. The other two are within 0.5 m. A preliminary positive-basis
search picked angle brackets and tangent directions. Verification
bisects each bracket, constructs the local one-metre terrain normal n,
sets d = n + 0.4 t for a unit tangent t and solves the six linear equations
with columns (d, arm × d) and target (J, M). All weights are positive.
Every force points into the tank. Every site closes faster than 40 m/s.
Normal and tangential midpoint work are separately negative and shear
opposes initial slip. Rechecking the same impulses with a 1 mm stencil
also passes those signs and the 0.45 cone. That smaller stencil is a slope
sensitivity test. Both checks use the solver's projected carry. Using the
unprojected carry changes velocities by less than 0.000006 m/s.

The six loads match J within 0.000001 N s, M within 0.00001 N m s and
total midpoint work within 0.00001 J. On the projected substrate the two
largest pushes are 211.43 and 205.14 kN s. Their final normal speeds are
**+15.78 and −13.14 m/s**. The example passes a unilateral pressure,
friction-budget and work test but fails endpoint nonpenetration and release.

**Any settled simultaneous dry patch.** Use the contact-only final twist
(v, w) before rolling damping. The full barrel and both end disks at all
translations have no real support with point speed ≤0.8 m/s. Such a
point r would obey

```text
distance(r, line through arm parallel to w)
    ≤ (0.8 + |v + w × arm|) / |w| = 0.130374 m.
```

That tube's possible surface points are **over 9 mm clear**. Every
loaded site in a converged inelastic response should have zero final
normal speed. With nonzero slip, the fixed point of the disk projection
opposes that slip at the Coulomb limit. Even relax normal speed to
±0.02 m/s and require only 0.40 times normal load opposing final slip.
Writing p for each positive normal impulse gives a necessary inequality
for any number of sites, independent of their normals.

```text
Σ p ≥ |J| / sqrt(1 + 0.45²)
−(J · v + M · w) = −Σ impulse · final_point_velocity
                 ≥ (0.40 sqrt(0.8² − 0.02²) − 0.02) Σ p ≥ 142,157 J
```

The observed left side is **−567.86 J**. The 0.02 and 0.40 values are
explicit analytical relaxations, not game thresholds. Even the proxy
has a small finite-iteration residual, but at the proxy the speed is
below the stick tolerance. No true surface site qualifies for that
exception. This bound rules out transferring the measured load unchanged
to a settled patch on the actual floors.

[The two covers](bound.py) bisect the line parameter on ±24 m, enough
for the anchor plus the cylinder's reach. Enclose each segment and tube
in a ball with 10 µm extra for geometry rounding. Reject balls missing
the requested cylinder geometry. Add half the pose shift to the radius
about the mid-shift centre. Projection to the reference sphere stretches
distances by less than 1.0001 within 100 m of mean radius. Apply that
bound plus 0.1 µm to each bowl's distance interval. Bound its rising lip
factor at the far end, its falling factor at the near end and its excavation
from below at the far end. Sum these upper heights on the flat apron and
add the maximum skid lip, 32 mm. Subtract a further 1 µm from the radial
clearance bound. Any unresolved interval fails the check. This is a
double-precision calculation with explicit margins.

**Limit.** A changing patch during a finite impact can load one site
before another opens. A finite iteration count can leave residual slip.
The archive cannot determine an alternative time history, compliance or
the result of running a different patch through 24 iterations. That would
require candidate sites and normals through the motion, their order,
per-site impulses and slip histories, and the journal visible to each
solve. No such reconstruction, solver change or later impact test is
included.

## Reproduce

From the repository root with Python 3.11 or later, no build required.

```sh
r=benchmarks/encounters/ground-arm
python3 -B "$r/test_ground.py"
python3 -B "$r/check.py"
```

Use `check.py --show` to print the full record. The input is pinned by
SHA-256. It includes the original ten matched stream digests and 181
request markers, ending tick 53 with state `8138edc72f4c3757`. To check
the original one- and four-worker files in `wt-ad1cbea9-ac1`, run
`python3 -B "$r/test_ground.py" --history dist/21-cut-depth/probe1`.
Both matched 181 markers, 41 audit rows and 22 ground rows including
journals. The portable test does not require those raw files.

The relevant model 457 source at `525f8ccf` is `src/contact.rs`
(`GroundPatch`, `solve_from`, `Motion::support`), `src/impulse.rs`
(`friction`), `src/ground.rs` (`settled`), `src/rotation.rs`
(`damp_rolling`) and `src/terrain/edits.rs` (`Cut::sample`). The
[original observer](../cut-depth/capture.py) preserves each raw
journal before selection. No game or observer was started for this check.

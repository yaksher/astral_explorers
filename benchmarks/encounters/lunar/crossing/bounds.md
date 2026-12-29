# Reconstructing and bounding an incoming coast

## Input contract

[The script](crossing.py) first checks the reviewed [launch manifest](../support/launch.csv)
against its hash and the support public check, then each header and first
three rows of path and frame bytes, including line endings. It checks
the clean [fixture](../../../../src/ground/fast_ground.rs) and the corresponding
four-iteration placement block in the observer source. It clears override
variables, runs both original natural-clock cases using the retained
observer on one worker, and requires the complete paths, frame sets,
origins, events, clocks and all 124 serialized states to agree byte for
byte. The [support verifier](../support/check.py) also binds these data to
[the earlier audit](../../strike/audit/stock/inputs.csv), including the plain
runs and original independent samples. Its post-response data are used
only for identity checks. The incoming predictor takes just the three
launch rows, survey origin, Moon constants and the unedited field.

Both states have a dry 250 kg tank and an 800 kg two-piece capsule on one
craft. No gear, edits, air, burn, SAS, pulse, spin, flex rate or initial
deflection. Gravity acts on the centre of mass. The unforced incoming
branch has constant inertial axes and member offsets. Both the zero
motion terms and their persistence to arrival are checked. Nothing
is inferred by running the impulse backwards.

The [contact profile](../../../../src/contact.rs) stores the bottom ring
at a transformed f32 endpoint, while the cylindrical solid uses a
transformed f32 midpoint plus half the f32 length in double precision.
Here the endpoint extends by 2⁻²³ m, about 0.119 µm. With f for binary32
rounding, the difference is

    f(f(1.6) + f(1.7)) − f(f(1.6) + f(1.7)/2) − f(1.7)/2.

Use the original ring for the patch and the cylinder for the terrain.
Also evaluate the cylinder against the patch. At the original free-hi
the cylinder-to-patch residual is below 50 nm, and the patch ring
has already crossed. [Placement](placement.csv) separately starts at
the surveyed floor, recomputes four 1 mm patch corrections along the
surveyed axis and recovers the launch COM within 28 nm. This independent
relative calculation uses the launch shape and avoids repeated world
round trips. The binary rerun retains those round trips exactly. All
comparisons then start from the pinned launch, without a fifth correction.

## Motion and sign convention

Use primary-relative inertial position C, velocity V and gravity parameter
4.902800118 × 10¹² m³/s². The [coast](crossing.py) translates the complete
shape by Vt − μ C t²/(2|C|³). For t ≤ 12 ms, speed <6 m/s and radius
>1.73 × 10⁶ m give gravity jerk ≤1.14 × 10⁻⁵ m/s³ by the central force
Jacobian. Taylor position error is below 4 pm. A two-half-step
[RK4 comparison](../support/motion.py) stays within 1 nm at 1, 2, 6
and 12 ms. Reconstructed arrival COM and all three centers agree with
the accepted arrival within 50 nm, axes within 10⁻¹². See [residuals](compare.csv).
Only the segment up to arrival is checked against accepted motion.
The continuous extension after arrival defines a diagnostic trajectory.

All material queries use the retained public terrain reader at the
actual time in the original primary frame. In rotating coordinates
the Moon spins at −2.649072327251152 × 10⁻⁶ rad/s about Z in inertial
space. Apply its inverse to positions, including the whole origin.
The initial COM moves at −0.5 times the nose relative to this field.
Levers <3 m add less than 8 µm/s. Gravity, Coriolis and centrifugal
terms together stay below 1.7 m/s², so all rotating-frame speeds stay
below 0.53 m/s through 12 ms.

Use the [support field conditions](../support/coverage.md#spatial-coverage)
for these unedited equatorial sites. For radial gap F = |X| − R − h(X),
take gradient norm ≤64, Lipschitz gradient constant ≤16/m and aggregate
numerical allowance 1 µm per bound. R is 1,737,400 m. These are local
real-arithmetic assumptions using the atlas, crater and noise derivative
budgets there. They do not constitute directed rounding, a proof for
other terrain, or a bitwise bound on an uncommitted game step. The
short coast, solids and stencil stay within the 5 m neighborhoods.
The probe transforms, world round trips and independent contact
construction have finite precision. The bracket widths below should
be read subject to that allowance.

## Field bounds in space and time

For an interval of length d and scalar acceleration magnitude at most M,
the value at fraction s is bounded below by the chord between the true
endpoint values minus M d² s(1−s)/2. The code minimizes that quadratic
exactly. For endpoints a,b and c = M d²/2 > 0 the result is

    min(a,b) − max(0, c−|a−b|)²/(4c).

Use the smaller endpoint for c = 0. Negation supplies an upper bound.
This also works when the slope changes sign. For any one material point
take M = 114 m/s², above 16 × 0.53² + 64 × 1.7. This time bound applies
individually to each spatial vertex. No bound on the acceleration of
an optimizer that jumps between sites is needed.

Parameterize each cap from center to rim and each side from bottom to
top along a straight meridian. Bound a cell of meridian length ds,
angle span dθ and maximum radius b by the smallest temporal lower
bound at its four corners less

    [16 ds² + (16 b² + 64 b) dθ²]/8 + 0.000001 m.

At fixed azimuth the material line is straight. At fixed meridian
coordinate the position's first and second angular derivative norms
are ≤b. Successive chord interpolation gives the two charges without
assuming a mixed derivative of zero. Subdivide the larger charge
until all cells pass. Each solid's minimum lies on the boundary,
since an inward radial ray from any interior point reaches a boundary
point with smaller radial gap. All nine bands including the interior
of every cap participate, and none is culled from the time prefix.

[Cover rows](cover.csv) record each band's terminal cell count,
queries, lowest vertex sample and charged floor. The prefix runs
from launch through the lower bracket endpoint. A negative sample at
the upper endpoint establishes a crossing by continuity. The at-patch
rows are an additional static check at the solver estimate. The conflict
rows independently cover the slide interval. On landing, the conflicting
interior witness lies 20 µm above and 20 µm inward from the lip at the
interval midpoint's winning angle. Its fixed material position has a
negative upper bound from the two endpoints plus M d²/8 and 1 µm.

For the tilted rows only, apply the same procedure to
F + rate × (t − reference_s), from the start of the field bracket through
the last layout upper endpoint. A known affine addition leaves every
curvature charge unchanged. Subtract that term at the epoch of interest
to bound penetration. Remove the largest tilt in the field bracket
to locate [all possible touching cells](feature.csv). The tilt does not
assume a measured or fixed velocity. Before the lower bracket endpoint
the independent prefix already excludes contact.

Each fixed layout has its own positive temporal lower bound from launch
to its lower endpoint and a negative sample at its upper endpoint.
For disjoint brackets, one fixed rim point also has a negative upper
bound for the entire intervening time. Neither endpoint-only signs
nor the numerical bisection width alone would establish a missed interval.

## Moving tangent bounds

At each epoch reconstruct the [offset](../../../../src/terrain/edits/patch.rs)
from the COM floor g and the [centered normal](../../../../src/terrain.rs)
n at one-metre offsets. Minimize |R n + X − g| − R analytically on the
tank by projecting the translated sphere center onto the cylinder
with independent axial and radial clamps. The active point is on
the lower rim at every sampled knot. An enclosing ball about each
capsule frustum leaves >0.8 m after the time charge. For a whole-interval
lower bound, every fixed material point is at least as clear at each
knot as that knot's minimum. For a negative upper bound carry just
one solid material point from the midpoint. Neither calculation
interpolates a refreshed minimum as if it were one point.

Here is the conservative time charge in rotating coordinates. Primes
denote derivatives with respect to seconds. The ratios are loose to
allow for the normalized stencil basis.

* For u = unit(C), |u′| < 3.1 × 10⁻⁷ and |u″| < 1.1 × 10⁻⁶ using the
  speed, acceleration and radius above. The local height h has gradient
  norm ≤65 and Hessian norm ≤17/m from |X|−R−F. Thus g = (R+h)u
  has speed <35 m/s and acceleration <120 m/s².
* For either horizontal unit vector e, |e′| < 2 × 10⁻⁶ and
  |e″| < 10⁻⁵ from |u × Z| >0.99. The two sample directions are
  unit(u ± e/(R+h)). Evaluate h on these directions at the constant
  site radius, since h depends on direction alone. The denominator
  exceeds 1.73 × 10⁶ m, its derivatives are below 35 and 116 in SI
  units, and the unnormalized vector has length ≥1. Differentiating
  the quotient and normalization gives sample speed <0.55 m/s and
  acceleration <2.4 m/s². This avoids charging the radial motion of
  the stencil origin as horizontal travel.
* Each half-difference of sample heights therefore has derivative
  magnitude ≤35.75 and second derivative magnitude ≤162.
  The two slopes have magnitude <66 each by the height gradient.
  Before normalization the sum of u and the two tangent contributions
  has length ≥1 and derivative norms below 75 and 400. Normalization
  gives |n′| ≤75 and |n″| ≤400 + 3 × 75².
* Write x = X − g and D = |R n + x|. The knot checks leave |x| <4.9 m
  and between knots use |x| <5 m, |x′| <36 and |x″| <122.
  For z = n·x + |x|²/(2R), D² = R² + 2Rz. Then
  D″ = (R z″ − D′²)/D. With D ≥ R−5, the above bounds give
  |D′| <412 and |D″| <120,000 m/s². This form cancels the rotation
  of the radius before bounding the derivative.

Charge 120,000 d²/8 plus 1 µm on knot spacings d ≤10 µs. This remains
below 2.51 µm. The moving patch and the physical field have separate
prefix and conflict checks. No projection, clipping, contact tolerance
change or replacement response enters the calculation.

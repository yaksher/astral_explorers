# Evidence and limits

## Accepted motion

The [observer](export.py) wraps `structure.respond` in the ordinary
[flight advance](../../../../src/flight.rs). It records initial COM and
velocity in primary coordinates, gravity parameter, applied force and
torque, body basis, center, angular momentum and inverse inertia columns.
It logs both members’ displacement, rate and acceleration at each accepted
[midpoint segment](../../../../src/transient.rs), immediately before commit.
No extra game evaluation or time split is inserted. The measured inputs
are coefficients, not distances to a contact solution. All 28 arc durations
agree with the accepted durations. The parser checks contiguous substeps,
the next substep's initial displacement, and the original time grid.

[Independent evaluation](motion.py) integrates the unpowered point-mass
equation and the two body axes plus their cross product using fourth-order
Runge–Kutta. Each axis e obeys e′ = ω × e with ω = B I⁻¹ Bᵀ L at fixed
inertial momentum. This differs numerically from the game's coast and
[rotation methods](../../../../src/rotation.rs). First bind the ordinary
response and arrival endpoints. Across 9 slide and 19 landing arcs,
the maximum COM residual against the accepted local arc is 0.233 nm.
Conversion through the full world position leaves up to 30 nm against
recorded COM and cylinder centers. Cylinder axes agree within 4e−16.
Halving the independent integration step at each deadline changes the
evaluated positions and axes by less than 1e−9 in SI units.

The body-frame motion between structural substeps uses the actual
quadratic x + v τ + a τ²/2 for both translation and rotation. Use the
tank member center, whose mass and geometric centers coincide here, and
the [orthogonal rotation](../../../../src/frame.rs) with quaternion
proportional to (1, rotation/2). The arriving pose precedes impulses
and projection. Neither the last incoming velocity nor a straight chord
through an impulse gives the interior pose. Both deadlines fall strictly
inside recorded advances and use their own subsegment. The pose estimate
assumes simultaneous evaluation of the coast, rigid turn with the interval's
fixed inertia and accepted member polynomial. The game commits no new
state at those times. No claim of bit-exact intermediate state, no
interpolation across projection and no continuous dynamic maximum.

## Settled support

The [support rules](../../../../src/ground.rs) require idle supported
quiet motion below 0.025 m/s and 0.01 rad/s relative to the Moon, with
0.15 s for broad support or 0.5 s otherwise. The landing fixture reaches
0.15 s and ends tick 9 Landed. Its interrupt reaches the requested time.
The #69→70 response moves the COM 0.056513 mm and ends at surface speed
and spin. The parked anchor preserves the corrected position and basis.
[Settling](../../../../src/structure.rs) clears rates, vibration and pending
pulses without removing structural displacement. The cylinder retains
its shape and submerged witness.

The [previous 333 missing spans](../../strike/audit/stock/sweep.csv)
are the 111 tick transitions after tick 9 for all three solids. The parked
branch uses `follow_support` instead of a body arrival record. The private
log identifies exactly 111 calls to that path. All carry the same anchor
position, basis and epoch 0.15 s, with no thermal failure or wake. All
three world records per transition have the right epoch and geometry.
For each solid rotate the original primary-relative center and axis by
−2.649072327251152e−6 (t − 0.15) radians around +Z. No rotation about
the local survey origin and no incremental accumulation. The predicted
basis matches both logged basis directions within 1e−13. Centers agree
to 31 nm, axes to 4e−16, velocities to 1.3e−13 m/s and spin to 1e−12
rad/s. All members have zero recorded drift and turn. Patch variation
is below 31 nm. Heights at one transported low point from step 73
agree to 10 nm at all 111 endpoints. Holding that point fixed in inertial
space while advancing terrain time gives an error larger than 1 mm.

**Continuous in the ideal parked model.** Rotation preserves radial
length, and the unedited Moon field queries the inverse rotation at
the same time. The two rotations compose to the same body-fixed point
for all intermediate times. The survey basis away from the poles is
covariant under this rotation as well. Thus both the entire body-fixed
shape and its relation to the terrain and patch are invariant over all
333 spans. The finite submerged point persists. Repeating the polar
search at 2 s includes world roundoff and a refreshed azimuth basis.
The exact global minimum remains unknown.

## Spatial coverage

The primary independent search evaluates the lower face center and
six rings at fractions 0.25, 0.5, 0.75, 0.95, 0.999 and 1. Each detailed
pose uses 512 angles per ring and six nine-point refinements of the
winning azimuth. Other contact history rows use 128 angles per ring.
The independently rerun earlier grid covers both caps and sides of
all three solids. The newer dense minima are finite witnesses. A
positive finite minimum alone cannot establish separation.

[Release and selected slide covers](release.csv) add a conditional
lower bound. Sample both caps and the complete side on a tensor grid
of meridian length s and azimuth θ, with extra rows by the lip. For
maximum radius b and spacings ds, dθ subtract

    (16 ds² + (16 b² + 64 b) dθ²) / 8 + 0.000001 m

from the smallest gap on each band. This follows by successive
one-dimensional linear interpolation. At fixed azimuth the meridian
is straight. At fixed meridian position the first and second θ
derivatives of position have magnitude at most b. A field with
gradient norm ≤64 and Hessian norm ≤16/m has the indicated
second-derivative bounds. The argument also works with a Lipschitz
gradient across smoothstep or spline knots. Positive boundary clearance
excludes solid overlap because every point inside projects radially
inward to the near face, remaining on the same ray from the Moon center.

**Conditions on this estimate.** Only the unedited equatorial Moon,
within 5 m of these rotating sites. No new terrain formula is used to
evaluate a height. The following deliberately loose derivative budgets
come from [the field](../../../../src/terrain.rs) and [atlas](../../../../src/terrain/atlas.rs).
They are real-arithmetic estimates with a 1 µm numerical allowance,
not a directed-rounding proof.

* Radius exceeds 1.73 million metres. The two directions are far outside
  both [approach tiles](../../../../src/terrain/atlas/landing.rs). This leaves
  the 2,048-wide global atlas at 0.5 m/count, four crater scales and five
  noise bands. The angular map is away from seams and poles. The cubic
  coefficient absolute sums for value and first and second derivatives
  are bounded by 1.25, 3 and 12. With posts ≤16384 m in magnitude and
  ≤1/5200 cell per metre on either horizontal axis, the atlas contributes
  <18 to the gradient and <0.03/m to the Hessian, including the angular
  coordinate curvature. The centered spline derivative is shared at edges.
* A crater band's scale D is 14000, 3150, 675 or 155 m. At most eight
  sites contribute per band. One normalized radial profile of radius
  r ≥ 0.056 has derivative ≤0.63 and second derivative ≤6/r after
  multiplying by r, from smoothstep derivative bounds 1.5 and 6.
  The radial Hessian also contains derivative divided by distance,
  bounded by the same 6/r since the inner bowl is flat. The absolute
  profile is ≤0.19r, r ≤0.24. The strength multiplier derivatives are
  ≤1.5/0.29 and ≤6/0.29². In the active region the offset length is
  below 0.625. Differentiating its transverse projection and radial
  coordinate gives first derivative norms ≤1.02/D and second derivative
  norms ≤12/(1730000 D). Applying the product rule and scaling back by
  D gives <1 gradient and <140/D Hessian per site. The distance cull
  is outside support since 0.52² + (1.4 × 0.24)² < 0.39.
* Each 3D smooth noise interpolation has gradient ≤3√3 and Hessian
  row sum ≤12 + 2 × 9 in cell units. Across the five scales ≥21 m,
  after the 0.021 gain, normalization and rescaling, allow 1 and
  0.2/m respectively. Adding radial distance itself and all the above
  stays below 64 and 16/m. The field around −1 km is thousands of
  metres from either height clamp even after allowing 5 × 64 m.
* On the first slide coast the entire tank is rigid. The rotating-frame
  speed and acceleration of every point stay below 0.52 m/s and
  1.7 m/s² from the 0.5 m/s launch, local gravity and lunar spin.
  The same interpolation estimate in time subtracts at most
  (16 × 0.52² + 64 × 1.7) × 0.002002² / 8 < 0.057 mm from
  the smaller endpoint floor. This leaves over 3.61 mm for the whole
  tank through the first response's incoming epoch. The capsule starts
  more than a metre clear, far beyond the corresponding travel budget.
  This argument stops at the impulse. The later slide covers are
  instantaneous estimates on the reconstructed motion only.

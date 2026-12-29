# Conditional bounds over one moving craft

These are real-arithmetic majorants evaluated in binary64, with the
[earlier 1 µm numerical allowance](../crossing/bounds.md) per gap bound.
They depend on the pinned inputs, exact terrain formulas, smooth pieces
with continuous first derivatives and the stated short rigid motion.
The guard margins and parity tests do not provide directed rounding.

## Source footprint

[footprint.py](footprint.py) encloses a 2.5 m ball about the starting
centre of mass in Moon-fixed coordinates. Write ρ = |X|, u = X/ρ,
R = 1,737,400 m, P = R u and F = ρ − R − h(u). For ρ > 1,730,000 m,
derivative norms of u are at most 1/ρ and 3/ρ². Those of P are at most
1.005 and 1.8 × 10⁻⁶/m. For a procedural band of size D, cover the
box around P/D with half-width 1.005 × 2.5/D + 10⁻⁸ on each axis.
The same radius in Euclidean norm bounds the material displacement
used to cull sites. Enumerate all intersected cells even across a seam.

* **Atlas.** Use the [original angles and Catmull–Rom interpolation](../../../../src/terrain/atlas.rs).
  East is atan2(x,y), north is −asin(u.z). In the accepted equatorial
  strip |north| < 0.1, |east| < 0.2 radians, either angle changes by
  at most distance / 1,700,000. The interval check includes 10⁻⁹ rad
  slack. The [regional footprint](../../../../src/terrain/atlas/landing.rs)
  must be wholly absent at zero spacing. This excludes its nested tile
  too. Require one full-resolution, mask-free atlas cell over the ball.
  No longitude wrap, polar clamp or resolution blend occurs. For texel
  coordinates the derivative norms are below 0.00020/m and 10⁻⁹/m²
  from scaling the angles by 2048/(2π). The longitude Hessian is bounded
  by 1/(x²+y²), the latitude Hessian by differentiating asin with
  |u.z| < 0.1 and the u bounds above. Subtract one constant post.
  With maximum remaining magnitude d, the L1 bounds on value, first and
  second cubic weights (1.25, 3, 12) give slope ≤2 × 1.25 × 3 × d × 0.00020.
  Curvature includes both pure terms, both mixed terms and the angular
  second derivatives.
* **Smooth noise.** For the [five nonzero height bands](../../../../src/terrain.rs)
  use the real seeded posts in each intersected cell. The remaining
  two bands require a fine survey. Rock colour does not enter h.
  Each axis uses S(t) = 3t² − 2t³ on [0,1]. Bound |S′| at the closest
  allowed t to 1/2 and |S″| at an endpoint. For axis i, the largest
  absolute post difference in i times its first or second weight
  derivative bounds the first or pure second derivative. Mixed entries
  use the four-post mixed difference times both first derivatives.
  Other weights are convex. Take the gradient norm and maximum absolute
  Hessian row sum over all cells. Scale by 0.021 D and compose with P/D
  including its second derivative. Adjacent cells share values and
  gradients because S′ vanishes at both edges.
* **Craters.** Enumerate distinct jittered corners at all four scales.
  For fixed site H, q = P/D, d = H − q, a = d·u and v = d − a u.
  With profile radius r ≤ 0.24, nonzero depth needs |a| < 0.52 and
  |v| < 1.4r. Thus |d|² < 0.39. Jitter ≤0.275 leaves all relevant sites
  inside the eight corners of the sample cell. Reject a site only when
  its distance minus possible travel exceeds √0.39 or a support interval
  cannot contribute. For every survivor require |d| < 0.70 throughout.
  Since a = H·u − R/D, its derivatives are bounded by 0.70/ρ (only the
  tangent component remains) and 3|H|/ρ². Since v = H − (H·u)u,
  use (R/D + 1.4)/ρ and 8|H|/ρ². Replace |H| by R/D + 0.70 from above.
  Enclose the radial strength on |a| and the bowl and two rim transitions
  on |v|/r with their actual smoothstep intervals. The rim transitions
  have disjoint interiors. For combined profile p, include the larger of
  |p″| and |p′|/t in the radial Hessian at t = |v|/r. The profile is
  constant through 0.16, so no singularity remains. Strength is constant
  near a = 0. Compose with v/r, multiply by strength and D r, including
  the mixed product term. At switches the derivative joins continuously.
  A bound on each open piece therefore bounds gradient changes along
  the whole segment.

Reject a possible height clamp using the centre reconstruction, ball
radius times the summed height slope and 1 m of guard at either limit.
Sum the [band bounds](bands.csv), add 1/1,730,000 for radial curvature,
pad derivative bounds by 0.1% and 10⁻⁷, and use orthogonality of the
height gradient to u for the gap gradient norm. The resulting [bounds](bounds.csv)
on |∇F| and its Lipschitz constant K are below (1.090, 0.01667/m)
and (1.351, 0.04332/m), respectively, versus (64, 16/m) before.
No sampled second difference supplies a curvature bound.

## Motion and time interpolation

Reuse the [incoming coast](../crossing/crossing.py) from the original
start, X = Q(−ωt)(C + L + Vt + At²/2), with Q a Z rotation, constant
inertial material offset L and A = −μC/|C|³. Duration is 12 ms.
The two placements have zero spin, initial flex and flex rate. Rigid
tilts rotate L and the profile basis, preserving the COM motion.
The separating control adds 0.75 m/s along the axis. The chart rotation
changes only the angular coordinates. Actual queries use the retained
reader in the original inertial frame at the requested epoch.

All starts have rotating COM speed <0.501 m/s, |V| <6 m/s,
1.62 < |A| <1.63 m/s², |ω| <2.7 × 10⁻⁶ rad/s. The code checks both end
disks of each frustum plus 7 mm of motion fit in the ball. This covers
their convex hull. Rotation of a lever adds <8 µm/s. Acceleration terms
from frame rotation are bounded by 2|ω| × 6.02 + ω² × 1,740,000
<4.6 × 10⁻⁵ m/s². Hence all speeds stay below 0.53 m/s, with <6.36 mm
travel, validating the ball. The direction of C and that of C + L +
Vt + At²/2 differ by <2 × 10⁻⁶ in unit-vector norm. Rotating A by
the same Q therefore leaves inward radial acceleration >1.61 m/s² and
total transverse acceleration <6 × 10⁻⁵ m/s² including frame terms.
The earlier jerk bound puts constant-gravity position error below 4 pm.

At every fixed material point ∇F·u = 1. With acceptance gates |∇F| <2,
K <0.2/m, the **signed upper bound** is

    F″ ≤ −1.61 + 2 × 0.00006 + 0.2 × 0.53² < −1.5 m/s².

This sign matters. For endpoint lower bounds x,y, duration d, fraction
s and F″ ≤ M, the lower interpolant is
(1−s)x + s y − M d² s(1−s)/2. Its first nonpositive fraction,
rounded down by 1 ns in time, gives a prefix. It can be positive inside
even when an endpoint is zero. Synthetic controls supply their own M
of zero or +2, including cases with an interior time minimum.

## Reducing the solids

[search.py](search.py) uses a centre check against the reader and six
symmetric field probes at ±5 cm along the starting basis. Each central
derivative has error at most K × 0.05/2 + 10⁻⁶/0.05. Pad the resulting
gradient vector by √3 times that, plus K × 2.5 and a basis rotation
of 4 × 10⁻⁸ times the gradient bound. This gives a lower axial derivative
U and upper transverse gradient norm W over the swept ball. For each
frustum require U > W times the absolute radius change per axial metre.
At fixed normalized radius and azimuth every line from bottom to top
then strictly increases in gap. This includes the side, full volume and
both faces. It also handles a cone apex by continuity. If the inequality
fails the experiment returns unresolved.

Exclude a bottom disk cheaply when Taylor expansion at the initial COM
stays positive throughout its volume of motion. For disk centre offset
d, radius b, estimated gradient G, its initial error e and
l = |d| + b + 0.007 use

    F(C) + G·d − W b − 0.007 |G| − e l − K l²/2 − 10⁻⁶.

Remaining disks start as four quarter sectors from centre to rim.
For radius width Δr, maximum radius b and angular width Δθ, subtract

    10⁻⁶ + [K Δr² + (K b² + W b) Δθ²]/8

from each vertex gap before the temporal chord. The meridians are
straight and the angular first and second position derivatives are
transverse with norm ≤b. Successive linear interpolation bounds the
whole cell by the smallest charged corner, with no requirement that
the minimizing point stay fixed. Exact synthetic plane metadata
supplies U = 1 and W = |slope| independently. Only W = 0 permits one
site to represent that disk.

Process the earliest possible cell, splitting the largest spatial or
positive time charge. Carry the maximum of already excluded prefixes.
A fixed-site bisection only improves the upper witness. No bisection
step excludes another site. All equal-time candidate cells remain
eligible, with deterministic solid and point ordering for the reported
negative witness. A bracket needs a positive prefix, a real sample
below −1 µm and width ≤40 µs. Without a witness, only an empty queue
after complete coverage yields clear. If a budget interrupts child
generation, keep the parent prefix and return unresolved. Uncertain
near-zero contacts stop when the largest refinement charge falls to
0.05 µm. The floor remains 1 µm. Unsupported domains, missing metadata,
nonparallel profiles, initial penetration, edited terrain, nonrigid
motion and excess speed cannot yield clearance.

## Cost and qualification

Each cold pass reads 52 header bytes and 16 two-byte atlas posts at
cell (1028,511) or (1023,511). The landing enumerates four crater cells,
32 hashed sites and no active profiles, plus six noise cells and 44
hashed posts. The slide enumerates 16 crater cells, 72 sites, three
active profiles, 24 noise cells and 99 posts. That is 76 and 171 hashes,
respectively, before the reader calls. Source traversal retains ten
band summaries, with scratch per layer up to 27 noise posts, 18 crater
sites and eight cells in these runs. There is no cross-search cache.
The [24 extra parity probes](parity.csv) at radius 2.49 m at 0 and
12 ms agree to within 0.26 nm. They audit sign, registration and
reconstruction after the searches. They cannot establish smoothness.

The [reported bytes](results.csv) count distinct Python objects reachable
from the query cache, pending queue and source summaries at return.
The two nominal successes retained 157,740 and 88,788 bytes. Peak queue
sizes are separate. These figures exclude transient interpreter and
file buffers, source scratch, reader process, shared terrain assets,
observer replay and audit work. Reference query counts are separate
in [comparison.csv](comparison.csv) and [layouts.csv](layouts.csv).
No rate or game-frame cost is inferred.

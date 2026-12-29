# What the interval actually encloses

This calculation targets the real-valued extension of the stored,
unforced trajectory and terrain formulas. It uses the original f32-based
solids as exported. The [patch ring](../crossing/bounds.md) extends
2⁻²³ m beyond the cylinder in the earlier solver and belongs only to
the patch comparison. Replacing the cylinder by that ring would move
a witness by a substantial fraction of a microsecond.

## Point and trajectory

[directed.py](directed.py) represents closed intervals by two integers
in units of 2⁻¹²⁸. Products take all four endpoint products, then floor
and ceiling. Division by a positive interval encloses the reciprocal
first. Squaring handles a zero inside the interval, and square root
uses integer square root with an additional unit on the upper end.
An input token contributes the hull of the decimal rational and its
exact parsed binary64 value. This includes the original exported angle
basis, origin and component positions, dimensions, COM and velocity.
The spin uses the signed value returned by the pinned reader and the
decimal representation of that binary64. The gravity parameter is
exactly 4,902,800,118,000 in SI units. The mathematical terrain constants
use the displayed decimal rationals, including the jitter and profile
coefficients. This interpretation of the model does not enclose every
rounded intermediate of the compiled implementation.

Time is integer ns at query knots and continuous between them. The
1/32-turn phase and fractional dyadic radii and angles are exactly
representable at the permitted depths. Convert them to rational
intervals before projection. Compute 2π as 32 atan(1/5) − 8 atan(1/239).
The alternating atan expansion through degree 61 has error at most
0.21⁶³/63 < 2⁻¹²⁸ on the admitted range. Sine and cosine through degrees
73 and 72 have Taylor remainder at most 7⁷³/73! < 2⁻¹²⁸. Through
degrees 17 and 16 on |x| ≤0.01, the common bound is 0.01¹⁷/17!
< 2⁻¹²⁸. Add one unit at both ends after interval evaluation.

[model.py](model.py) reconstructs every solid centre by adding its local
offset to the recorded origin. It normalizes the stored common axis,
forms the transverse basis and applies the requested tilt about the
right vector through the COM. Launch is fixed. No post-impulse point
enters the predictor. For COM C and initial world material point P the
rotating position used in the queries is

    Q(−ωt) [P + V t − μ C t²/(2|C|³)].

The 12 ms arc stays above radius 1,730,000 m. With inertial speed below
6.02 m/s, central-force jerk ≤ 2μ × 6.02 / 1730000³ < 1.15 × 10⁻⁵ m/s³.
The cubic remainder is below 4 pm, including the separating trajectory.
Rotation preserves the norm. A 20 pm scalar pad on each material gap
covers that displacement under the 1.5 slope bound. Probe positions
are at t = 0. Reject a raw arithmetic gap interval wider than 1 nm.
Across the tested lunar searches the largest was below 90 pm before
the two 20 pm pads. Width is checked per point. No tightening is
inferred from reader agreement.

## Terrain and spatial bounds

[field.py](field.py) evaluates F = |X| − R − h(X/|X|) on the Moon
with R = 1,737,400 m. Use east = atan(x/y), north =
−atan(z/√(x²+y²)) in the positive-y strip. Evaluate the 4 × 4
Catmull–Rom stencil from the signed half-metre DEM posts. Reject
ambiguous atlas cells. Require no regional survey, no clamp, no terrain
edits and no polar region. For each procedural size D project q =
R X/(D |X|). Evaluate the unmodified seeded integer hash. On a possibly
straddled cell edge, clip local noise coordinates independently to
each possible cell, evaluate all combinations and take their interval
hull. For craters use the union of unique corner sites. A site outside
the active cell's eight corners would be at least 1 − 0.275 cells away,
whereas its support is within √0.39. An extra site contributes zero
when absent from the true cell. Clip each smoothstep argument to [0,1]
and retain all supported bowl, lip and strength terms. Reject spans
wider than two cell indices on any axis. The first slide cap centre
hits the seam where a single cell selection was insufficient.

Setup uses the [earlier footprint](../local/bounds.md) on a 2.5001 m
ball for screening. Before accepting a result, [derivatives.py](derivatives.py)
independently checks the actual 2.5 m ball with outward arithmetic.
It enumerates the atlas, four crater layers and five nonzero noise
layers, and encloses the active branches, derivative maxima and clamp
margin. For unit direction u use derivative bounds 1/ρ and 3/ρ².
The bounds for R u are 1.005 and 1.8 × 10⁻⁶/m. The atlas uses angular
coordinate bounds 1/1700000, texel bounds 0.00020/m and 10⁻⁹/m²,
and cubic weight L1 norms 1.25, 3 and 12 as in the original derivation.
Subtract a common post before bounding. With remaining absolute
maximum d, the atlas slope and curvature allowances are

    7.5 d / 5000
    48 d / 5000² + 7.5 d / 10⁹.

For noise, use actual first post differences times the smoothstep
derivative bounds, and mixed post differences for cross terms. Bound
the Hessian by its maximum absolute row sum, compose with q and add
the projection curvature. For a crater site H write a = H·u − R/D
and v = H − (H·u)u. The checked surviving offsets stay below 0.70.
First derivatives are bounded by 0.70/ρ and (R/D+1.4)/ρ. Second
derivatives are bounded by 3|H|/ρ² and 8|H|/ρ². Bound the profile's
radial Hessian with max(|p″|, |p′|/t), using the constant bowl for
t ≤0.16. Include the strength product's cross terms. Both transitions
of the lip meet at zero derivative. Continuous first derivatives
across procedural switches permit piecewise second derivative bounds.
Use the same centre-height check to exclude the hard height clamps
with slope times ball reach. The radial term contributes 1/ρ to K,
and its gradient is perpendicular to the height gradient.

Before 5% slack, the independent gradient and curvature bounds are
below (1.089, 0.01666/m) and (1.351, 0.04327/m). Require 1.05 times
each to fit the admitted 1.5 and the selected K, respectively 0.02/m
and 0.05/m here. Thus the final audit does not rely on the precision
of the screening pass for the derivative comparison.

## Why the full time prefix is clear

Require both cap disks of every frustum inside 2.493 m of the COM.
The convex hull covers the whole solid. With |ω| < 2.7 × 10⁻⁶ and
|V| < 6, rotating-frame acceleration stays below 1.64 m/s² including
Coriolis and centrifugal terms. Initial rotating velocity differs
from −0.5 or +0.25 times the starting axis by <0.001 m/s. Lever motion
adds <8 µm/s. During 12 ms, material velocity differs from those
nominal multiples of the rotating axis by <0.022 m/s including the
basis rotation, so displacement is below 7 mm. This closes the ball
check and includes both tilts.

Probe ±5 cm about the origin in each basis direction. A central
difference has component error ≤K × 0.025 from the gradient Lipschitz
bound. The transverse pair needs √2 times that. Use 2.54 K + 10⁻⁶
for total padding including the ball and basis rotation. Require
axial gradient ≥0.8 and transverse norm ≤0.16. Independently repeat at
±1 cm with K = 0.06/m, padding 2.51 K + 10⁻⁶, requiring ≥0.79 and
≤0.18. A line at fixed normalized radius and azimuth has derivative
per axial metre at least axial lower minus transverse upper times
absolute taper. Check positivity for every solid in both passes.
The lower disk, **including its interior**, therefore dominates sides,
volume and top. No particular lip or angle is assumed to win.

By the weaker test the derivative of F at **every** descending material
site is at most −0.5 × 0.79 + 0.022 × 1.5 < −0.35 m/s, and closing
speed is below 1 m/s. In separation it is at least
0.25 × 0.79 − 0.022 × 1.5 > 0.1 m/s outward. These uniform bounds allow
the minimizing site to switch. Exact synthetic planes use their own
analytic monotonicity checks.

[detect.py](detect.py) covers every bottom disk from centre to rim.
At time t take the minimum lower vertex gap on a polar cell and subtract

    (K Δr² + (K b² + W b) Δθ²) / 8

where b is the maximum cell radius and W the transverse gradient
limit. This follows by successive chord bounds on straight radial
lines and circular arcs. For descending motion a positive resulting
g is clear through times strictly before t + g/(1 m/s), a nonpositive
g through times strictly before t + g/(0.35 m/s). Round down and
subtract one ns. A zero-clipped result confers no prefix. Keep the
earliest possible sector in a heap. Refinement may inherit earlier
whole-craft exclusions. A vertex bisection improves only the observed
negative upper, with a target sampling epoch 990 ns before that upper.
A budget interruption always returns open, including midway through
splitting. Known separation requires a complete positive launch cover.

[audit.py](audit.py) uses a fresh model and checks the exact claimed
frontier without reusing the detector's samples or time formula.
Begin with 16 sectors shifted by 1/128 turn, use 6.284 as an upper
bound on 2π in the arc charge, fixed K = 0.06/m and W = 0.18. Subdivide
both coordinates unless one charge exceeds four times the other.
Every terminal cell must be positive. The monotonicity check transfers
that positivity to every earlier time. Reevaluate the same material
upper point and require its upper bound negative. By continuity this
brackets first touch. For the separate spatial gate subtract 1 m/s
times the duration from the global positive floor and bound above by
the observed upper site's gap at the frontier. The signed gaps in
[audit.csv](audit.csv) are displayed in floating units. The point and
cell sign decisions use integers. The 1 mm comparison has more than
0.99 mm slack across all eight successful intervals.

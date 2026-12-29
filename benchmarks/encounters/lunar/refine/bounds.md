# Search method and limits

[Detector](detector.py) and [input and reference driver](trial.py) are
separate. The search receives immutable frusta with distinct stable solid
IDs, a function evaluating a material point at a time, declared domain
bounds and a deterministic query cap. It has no access to the original
patch, reference times, sparse layouts or case names. The comparison
driver separately evaluates the signed radial and moving patch gaps.

## Conditions on the detector

Use the [same unforced rigid motion](../crossing/bounds.md) through 12 ms.
COM motion in primary-relative inertial axes is C + Vt + a₀t²/2, where
a₀ = −μC/|C|³. Each material lever L in those axes is constant. There is
no bending, impulsive load, rotation of the craft or support in that
incoming model. The ±0.1 mrad cases change the lever orientations at
launch only. The shifted grid changes only the coordinate chart. All
terrain queries rotate at the real lunar rate using the retained reader.
The finite coast approximation, local smoothness budget and 1 µm
aggregate arithmetic allowance are conditional assumptions. This is
not a directed-rounding certificate.

### Why a scalar curvature of 7 m/s² suffices here

The [reference](../crossing/bounds.md) uses 114 m/s² by multiplying
the full acceleration magnitude by a bound of 64 on the gradient norm.
For the detector, separate radial and transverse acceleration. In rotating
coordinates let X = Q Y, with Y = C + Vt + a₀t²/2 + L, Q the inverse
lunar rotation and Ω the inertial spin vector. Then

    X′  = Q (V + a₀t − Ω × Y)
    X″  = Q (a₀ − 2Ω × (V + a₀t) + Ω × (Ω × Y)).

The launch COM moves relative to the field at 0.5 m/s, or 0.25 m/s
in the separating variant. With |Ω| < 2.65 × 10⁻⁶ /s, |L| < 3 m,
|V| < 6 m/s, |a₀| < 1.7 m/s² and radius between 1.73 and 1.74 million
metres, all tested lunar points have |X′| < 0.53 m/s. The transverse
component of a₀ relative to Y is bounded by
1.7 (3 + 6 × 0.012 + 1.7 × 0.012²/2) / 1,730,000 < 3.1 × 10⁻⁶ m/s².
Coriolis contributes at most 2 × 2.65 × 10⁻⁶ × 6.1 and centrifugal
acceleration at most (2.65 × 10⁻⁶)² × 1,740,000 m/s². Together the
transverse terms stay below 0.00005 m/s². Central gravity for the stated
radius and μ is below 1.64 m/s², leaving |X″| < 1.7 m/s² after both
rotation terms. These estimates use the entire lever enclosure, including
the tilted capsules. All profiles remain within the local 5 m region,
as the launch solids lie within 3.7 m of their survey origins and
rotating travel is below 6.4 mm.

For the [unedited local field](../support/coverage.md#spatial-coverage)
F(X) = |X| − R − h(unit(X)), the derivative along unit(X) is exactly
one. The height term depends on direction alone. Taking gradient norm
≤64 and Lipschitz gradient constant ≤16/m gives

    |F″| ≤ 16 × 0.53² + 1.7 + 64 × 0.00005 < 6.20 m/s².

The search rounds this up to 7. The independent checks keep 114, also
for the tilts and separating control. Synthetic flat and near-level runs
have either exactly linear scalar gaps or the specified parabola, with
second derivative 0 or 2. They do not rely on the lunar derivation.

This argument would not apply to rapidly spinning bodies, new edits,
terrain seams, arbitrary accelerations, flexing members or an unbounded
motion model. Speed above 0.53 m/s, edited terrain, nonlocal, nonsmooth
or nonrigid input, and scalar acceleration outside [0,7] return unresolved
without queries. These are declarations by a trusted provider. The
detector cannot infer their validity from samples. No certificates
carry over to different trajectories, surfaces or epochs.

## Lower bounds and upper witnesses

Start with a filled bottom cap, filled top cap and side on each frustum.
Each starts in four azimuth quadrants for the full horizon. A meridian
coordinate runs from center to rim on caps and between the two end
circles on the side. Shared rim and center evaluations reuse the same
material coordinate and time. A lower bound for the complete boundary
also bounds the volume, since following a lunar ray inward to its first
exit from the solid decreases F. On the synthetic planes use the
decreasing vertical direction. The exact horizontal-plane shortcut
requires a separate guarantee of flat terrain, vertical axes and common
translation. Each solid then has an entire minimizing bottom cap.

For meridian length ds, angular interval dθ in radians and larger endpoint
radius r, subtract from the smallest corner value at **each** time endpoint

    E = 16 ds²/8 + (16 r² + 64 r) dθ²/8 + 0.000001 m.

Straight meridians and circular arcs permit the same successive chord
bounds as in [the original study](../crossing/bounds.md). The two minima
may be different sites. Both still bound every material point at the
respective endpoint. Given these charged endpoints x,y and duration d,
the entire cell at fraction s has the lower bound

    x (1−s) + y s − c s (1−s),   c = M d²/2.

A positive minimum excludes the cell. A nonpositive x leaves the time
interval open from its start. Otherwise the first possible contact is
bounded from below by the smaller root, evaluated as
2x / (q + √(q²−4cx)) with q = x−y+c, then rounded down by 1 ns
and clamped to the cell start. This includes positive endpoints with
a possible interior dip. The numerical allowance is much larger than
the root rounding at these speeds. No exact arithmetic guarantee is made.

A priority queue takes the earliest lower time, then the largest error
term, then stable cell coordinates. Bisect the largest of meridian,
azimuth and temporal charges, where the last is M d²/8. Preserve the
already excluded prefix even if a child bound is looser. No feature
is removed because another feature had a negative sample. The earliest
actual sample below −1 µm supplies an upper witness. Ties use stable
site order. Bisect that site's signs to a ≤10 µs interval, repeating
if the upper time improves by more than 10 µs. This bisection only
tightens the upper bound. It does not establish a clear prefix or assume
that the same material point remains first.

* **Clear** requires all cells excluded to 12 ms. No negative witness
  is permitted.
* **Bracketed** requires a nonzero globally excluded prefix and a
  negative material witness within 40 µs of it.
* **Unresolved** covers budget exhaustion, initial overlap, unsupported
  requests, invalid samples, depth 64 or maximum remaining charge below
  0.05 µm on the first cell without a decision. A zero prefix means no
  positive time was certified. During an incomplete split the parent
  frontier remains binding even when its children are not yet enqueued.
  The ledger's pending count is the stored heap length, excluding that
  in-flight parent and any as-yet unvisited roots.

For the [independent separation checks](comparison.csv), the full-solid
cover tests the lower side of the ±1 mm gate throughout each successful
slide bracket. For the upper side use one fixed witnessed material point
at both endpoints, adding 114 d²/8 and 1 µm to the larger gap. No
patch tolerance is used in this calculation. The old patch column
`patch_within` checks only the signed penetration at the upper witness.
It does not certify a patch interval.

## Work and storage

At 20 queries the general search cannot even seed all 36 cells. On the
nominal landing the ceiling buys 22,532 meridian splits and 17,524
azimuth splits, no temporal splits, 1,272 excluded cells and 38,818
pending entries. The largest spatial charges still admit launch-time
contact even though the independent reference establishes a clear start.
On the slide, 6,209 meridian, 5,281 azimuth and 701 temporal splits
exclude enough possibilities to advance the common frontier.

[Per-run storage](results.csv) includes query cache count, peak heap
entries, max depth and split counts. The 81,920 landing reads and peak
38,819 heap entries correspond to a conservative **packed payload**
of 10,280,224 bytes using 48 bytes per read, 96 per heap entry and
32 bytes for a potential tie per read. This is a hypothetical scalar
layout without container overhead. The slide uses 25,710 reads and
peaks at 9,090 heap entries, giving 2,929,440 bytes by the same rule.
Actual Python objects retained in the query dictionary, queue and
tie set at return occupied 26,839,248 and 8,171,632 bytes respectively
by recursive `sys.getsizeof` with shared identities counted once. These
exclude the reader, inputs, allocator overhead, temporaries and reporting
process. They are neither measured peak RSS nor Rust allocation estimates.

[Control rows](flat.csv) separate the six-read known level case from
the expensive unmarked surfaces. The same 81,920 reads on unmarked
rest and near-level clearance leave 38,825 pending cells each. At these
costs and with unresolved first contacts, no further budget escalation
or response trial is warranted.

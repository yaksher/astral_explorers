# Independent audit of moving ground contacts

`11-strike-audit` started from 745014cfc0dc218d7e23eb528278aedfe56a8138,
models 451/452. All observations come from ordinary 1× steps. The reader
links the same public terrain field and evaluates its own material
witnesses outside the game. It never calls collision detection, changes
the accept/retry clock or feeds a result back to a trajectory.

[Candidate and trial results](trials.md) compare the original motion,
a wider deposit, the endpoint wall checks and the measured prior-pose
gate on identical inputs. [The shared geometry contract](witnesses.md)
fixes the spatial sampling rule before the comparison.

## Two distinct stock failures

* At 6.250000 ms the entire posed surface of the pilot's
  125 kg **fore tank half** is over 1 mm clear, assuming the stated
  terrain slope envelope. The next motion sample at 6.260320 ms has
  a rim point 20.428 mm below terrain. Both samples use the same third
  edit. This brackets a real crossing on continuous motion. At the
  incoming step 1009 (6.334051 ms) the patch reads 0.041 mm penetration.
  The older ray measures **210.796 mm** and the new fixed rim reaches
  **210.996 mm**. The spatial lower bound on signed radial gap is
  −230 mm at that pose. The 125 kg aft half is already a different
  moving body. See [fixed poses](stock/witnesses.csv) and
  [adaptive enclosures](stock/cells.csv).
* In the oblique run, steps 824 and 825 at 2.244383 ms preserve the
  capsule's pose and dimensions. Before the edit its first solid
  clears 100 mm over the whole surface under the same slope assumption.
  The new bed submerges a rim point by 118.526 mm immediately. The
  [patch jumps](stock/changes.csv) from +143.330 to −119.294 mm.
  After 3.213 µs of accepted motion the translated-sphere patch reaches
  **130.473 mm** and the radial grid reaches 129.408 mm. Finer motion
  alone cannot fix the instantaneous part of this error.

[All eight controls](stock/summary.csv) cover 147 publications and 117,763
natural solid poses. Each case retains both shortened probes and
free-reference diagnostics in its producer inputs where available.
Neither enters the ordinary peak. [The frozen grid](witnesses.md) adds
126,830,751 evaluations on the nominal poses. The substrate and full bed
agree throughout those eight controls. The terrain selector is frozen
during a body advance. At common world snapshots it is an estimate.
A bed ID names encoded terrain bytes within one case. A revision count
alone cannot identify a bed, since extending a groove can preserve that count.

All 40 original ground file digests match [the prior observation
contract](../../high-speed/checks/baseline/inputs.csv). In a separate
test-only source copy, all 56 records from the 14 small-craft controls
matched [the accepted pair paths](../../high-speed/checks/deadline/links.csv).
The 32 retained geometric witnesses and 12 conditional pair deadlines
recheck on that identity. The motion coefficients for these pair bounds
are the earlier retained coefficients. This audit does not export them
anew or transfer them to a changed path.

## What is bounded

The geometric first-contact clock is the upper endpoint of the producer's
free patch bracket. The [offline geometry check](../../high-speed/checks/)
verifies opposite signs on those two finite posed solids against the
recorded patch. The Moon uses an unforced incoming coast and Earth only
a local twist continued around the observed strike. This clock labels a
local model crossing. An earlier terrain witness may exist. The actual
response epoch and the actual end of each interrupted request stay
separate. The low-speed patch limit remains 0.18 mm and the external
part limit 0.05 mm. At landing the independent terrain grid reaches
0.875 mm even though the patch remains within the original limit.

For a cap split polar angle and radius. For the side split angle and
axial fraction. A cell centered at radius r has maximum radial deviation
dr, axial deviation dz and angular half-width a. Its Euclidean reach is
at most the square root of

    dz² + dr² + 4 r (r + dr) sin²(a/2).

For a terrain ray at distance R from the primary centre, add the assumed
motion reach to this cell reach and a 0.1 µm arithmetic allowance to get
d. All points in the ball deviate by at most asin(d/R) in direction when
d < R. Subtract d plus that angle times body radius times the relief slope
from the measured gap. Allow another 0.1 µm for the gap computation. Use
the [game's relief envelope](../../../../src/ground.rs) of 50 m/m on the
Moon and 10 on Earth plus one per edit. The radial depth/radius ratio
is at most 1/4 and the dimensionless derivatives of these isolated
profiles are bounded by four. This calculation assumes that envelope
and numeric allowance. It is not a proof of the terrain generator's
global derivatives. Subdivide until every cell clears the requested
floor, a contrary point is found or the search budget expires. Open
cells never produce a zero. For a filled body outside the primary, the
innermost material on any radial line lies on its surface.

[One- and two-tick deadlines](stock/recovery.csv) are measured from the
free upper endpoint with ticks of 1/60 s. A synchronized world snapshot
can leave a wide time gap. Instead, find each solid's own accepted
interval containing that exact time. Reject changed ownership, bed
changes, non-frozen endpoints and missing motion. From the nearer
boundary, the explicit **conditional** displacement budget is

    2 µm + |time to deadline| × 1.25 × rate proxy.

Use the larger of a shape chord rate and both endpoint speed estimates.
The chord charges centre motion, axis chord times enclosing radius,
half-length change and radius change. The speed estimates add COM
speed, flex drift, the two angular rates times a bounding arm, and
body rotation. This covers both inertial and rotating comparisons
**if** the stated rate bounds the intervening material motion.
The 25% reserve defines a sensitivity test. Endpoint rates alone cannot
establish it. The angular cells cover every azimuth independently of
axial roll. The interpart check subtracts both displacement budgets from
a separating-plane lower bound. Both the full bed and the substrate must
clear over the corresponding solid. Blank pair bounds mean one owner.

All 16 fast solid checks retain positive conditional ground separation
at the two-tick deadline. The two low-speed tank checks remain open.
These bounds concern the radial terrain and external parts. The exact
moving solver patch and the continuous maximum through the entire
trajectory remain unresolved. A sampled result under 300 mm does not
certify the continuous ceiling.

[Asynchronous pair spans](stock/spans.csv) use the intersection of
the two solids' own accepted intervals. For each positive-duration
intersection, test a separating plane from the two left poses. Debit
both assumed travel budgets to the far end. If this fails, try the
other three endpoint combinations. For mixed endpoints the sum of
absolute time distances weighted by the two rate budgets is convex,
so its maximum lies at an end. A positive result from any of the four
planes suffices under the same assumptions. Same-time states remain
separate, with no invented motion between them. Of 143,332 intersections,
[68 remain open](stock/unresolved.csv). A negative lower bound in this
table is inconclusive. For comparison, the independent geometry at
synchronized world samples already shows 68.895 mm of external overlap
in the Earth breakup case. Normal has one ambiguous pre-cut mapping
when a whole tank becomes two sections. That transition has no
unique rigid continuation.

[Response details](stock/response.csv) show the same solid at arrival,
after the measured COM shift alone, after placing its original dimensions
at the new centre and axis, then at its actual new dimensions. Only the
first and last are recorded poses. These diagnostics cannot assign work
or energy to the individual operations. The additional 4,096-angle scan
on both rims starts at zero azimuth. [Footprint rays](stock/support.csv)
test 16 body-fixed directions at each listed multiple of the impact
radius, before and after isolated appends. At 1.75 radii and farther
all of these stock checks give zero extra elevation.

## Reproduce from retained inputs

Use Python 3.10+ and the offline locked Rust toolchain. Choose a fresh
output root for each reader build. The shared producer owns the private
Flight and Debris observer, test-only hypotheses and case inputs. The
nominal ground root for this run is
`/private/tmp/astral-20-strike-bed-745014cf-08b/target/bed`. A second
copy is kept under `target/strike-audit/raw` in the audit worktree.
For a new export supply the directory that contains the case folders.
Every case needs `frame.csv`, `frames.csv`, `path.csv`, `events.csv`,
`pairs.csv`, `ticks.csv`, snapshots under `beds/` and the per-tick
serialized states. The input digest table includes the complete per-pose
minimum stream produced by the reader.

From the checkout root run these untimed checks sequentially.

```sh
A=benchmarks/encounters/strike/audit
B=/private/tmp/astral-20-strike-bed-745014cf-08b/target/bed
O="$PWD/target/audit-recheck"
python3 -B "$A/build.py" "$O"
python3 -B "$A/controls.py" "$O/pairs" --collect
python3 -B "$A/review.py" "$O/sample" "$B/stock" "$O/stock" --stock --verify "$A/stock/inputs.csv"
python3 -B "$A/spans.py" "$O/sample" "$B/stock" "$O/stock/reports"
python3 -B "$A/incident.py" "$O/sample" "$B/stock/ground-normal" "$O/stock/reports/response.csv"
python3 -B "$A/support.py" "$O/sample" "$B/stock" "$O/stock/reports"
python3 -B "$A/ground_intervals.py" "$O/sample" "$B/stock" "$O/stock"
python3 -B "$A/lens.py" "$O/sample" "$B" "$O" stock
diff -ru "$A/stock" "$O/stock/reports"
(cd "$A" && python3 -B -m unittest -v)
```

The reader is built with one Cargo job and no default features. It reads
the public terrain API at the original primary-relative inertial
coordinates and SI epoch. Shape generation and subdivision are in
[sample.rs](sample.rs) and [cover.rs](cover.rs). The [reducer](review.py)
rejects a mismatched epoch or material identity, checks the complete
1,050 kg at each world state, reconstructs centre speeds including
frame rotation, drift and turn and checks each saved material minimum.
A change to an arm requires a fresh grid. Reuse is allowed only with
a matching input and output manifest. For a new arm omit both
`--verify` and `--stock` and specify a new output folder. Supply
`--extras` when each case has an extra directory naming the starting
phase. Keep stock and trial readers separate when terrain definitions
change. The TER07 record layout alone cannot detect changed crater
semantics.

## Between observations

[The interval check](ground_intervals.py) intersects a motion budget
with the geometry sampled at each end. On a cap each point is within
0.1875 of a sampled fractional radius. On the tapered side each axial
fraction is within 0.0625 of a sampled station when the two rims are
included. Add the corresponding meridional distance in quadrature
with the angular chord for half of a 33-point sector at maximum radius.
This covers the surface independently of the choice of basis and roll.
For each half of the interval expand the nearest epoch's spatial cover
by its motion budget. Query the two bed identities separately when
they differ.

In [the stock counts](stock/sweep.csv), `clear` means conditional
positive separation throughout. `below_300mm` counts additional intervals
whose conditional radial lower bound exceeds −0.30 m. `open` counts
inconclusive estimates. `unknown` counts motions lacking usable endpoints,
including 333 per-solid spans on the settled landing path. Exclude those
from views and include them in spans. [Grid signs](stock/signs.csv) show
changes between finite samples on unchanged beds. Entry means that a
grid point became submerged. A positive grid alone does not prove that
the earlier shape was entirely clear. Motion samples omit the instantaneous
changes reported separately in the edit and response tables.

A second test uses both endpoints when a released 125 kg aft singleton
straddles a two-tick deadline. Its dry geometry must match within
one picometre, centre and COM within 10 nm, and both logged drift and
turn rates within 1e−10 of zero. Assume a rigid body and bound inertial
centre speed and spin separately by 1.25 times the larger of the
corresponding endpoint norms and chord rate. For either the centre
or the unit axis, let L be this rate, h the interval duration, x and y
the endpoints and f the deadline fraction. A point z at that epoch
obeys

    |z − ((1−f)x + fy)|²
        = (1−f)|z−x|² + f|z−y|² − f(1−f)|y−x|²
        ≤ f(1−f)((Lh)² − |y−x|²).

[The second test](lens.py) enlarges the axis ball by the distance
required to normalize its centre. Multiplying the resulting axis chord
by the enclosing radius bounds shape displacement, since a minimal
rotation suffices for the axisymmetric solid. Add the centre ball and
2 µm, then check the whole expanded shape against the terrain at the
exact deadline. This is a separate conditional estimate. The centre
of the ball is never recorded as the actual state. The terrain query
uses the requested epoch, so rotation of the primary is included.

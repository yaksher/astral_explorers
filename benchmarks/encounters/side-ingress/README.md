# Does the turning wall enter new ground?

**21-side-ingress · Stop before any trial impulse.** At 0.983104024 s,
tank 27 actually advances into ground cleared by the preceding position
correction. All eight occupied sites on the endpoint stencil were already
occupied more deeply before that correction. Axial spin alone can also
take the painted mark through the floor while leaving the cylinder fixed.
The mark fails the test for a distinct leading support.

This is the ordinary dry parked 500 m/s run at `525f8ccf`, model 457.
The [previous study](../floor-feasible/README.md) showed that late
translations cannot keep this material point above ground and prevent
the subsequent 27/29 overlap. Here the question is whether its **earlier**
sign change justifies adding a velocity constraint. The original archive
at `a3dbd209` matched at one and four workers. No new simulation ran.

## The split clears an occupied patch

Use journal 12 throughout. The observer in `impact-depth/record.py` keeps
the incoming terrain before `Debris::step_piece` selects `for_contact`.
The `cut-depth` observer records that snapshot for 27. Its 389 records
include 43 impact bowls and 346 skids. High-energy selection retains the
43 bowls. Re-evaluating the full journal and the selected bed at identical
coordinates gives identical heights at every site tested here. Each logged
centre height also agrees with the reconstructed selected bed within 1 µm.

At 0.9819117016021458 s the accepted 4397 pose persists through the direct
rows at 4398 and wear at 4400. Both the pair and coupled floor rows open,
with zero physical impulse. The [position pass](results/split.csv) moves
27 by 100 mm and 29 by 35.209 mm by 4401. Those poses persist through
the cut at 4403. Orientation, spin, mass and inertial velocity hold fixed.
Rotating-frame kinetic energy plus gravitational and centrifugal potential
increase by 2.905 kJ and 177.296 kJ respectively. The position multipliers
are excluded from impulse totals.

The [wall label](results/material.csv) is azimuth 109/256 of a turn and
axial fraction 6/64, named once on the last free 4404 shape. Transport
its rigid local arm (1.123390309, −8.682887748, 3.923146878) m at every
pose. Use the **first** free substep of 4404 for the new observation.
The last two columns below stay at one fixed Earth site, directly under
the label at that first substep.

| Phase | Time (s) | Moving label gap (mm) | Fixed bed point to solid (mm) | Lower side above bed on fixed ray (mm) |
|---|---:|---:|---:|---:|
| prior, 4397 penultimate | 0.980768073 | +1.852 | −10.858 | −26.170 |
| before, 4397 final | 0.981911702 | −32.280 | −39.069 | −92.335 |
| split, 4403 | 0.981911702 | +9.149 | +18.837 | +46.780 |
| first, 4404 | 0.983104024 | −26.330 | −10.839 | −26.330 |

Positive distances mean clear. The moving label and the fixed point
answer different questions. The fixed ground point is inside the
cylinder before the correction, then outside, then inside again.

## Check the footprint independently

For each anchor, offset its Earth-fixed site in x and z by −10, 0 and
+10 mm and renormalize to the planet radius. Evaluate both ground
heights. Rotate each fixed bed point back into the inertial frame at
each pose, subtract the displaced cylinder centre and resolve into
axial coordinate z and transverse vector q. The signed side and cap
excesses are |q|−radius and |z|−half-length. Inside, the larger excess
is the signed distance. Outside, use the length of the positive excesses.

[The same rays](results/sites.csv) also measure the occupied interval.
With unit radial direction u, intersect the quadratic side inequality
|q + λ u_transverse|² ≤ radius² with |z + λ u_axial| ≤ half-length.
The interval origin is the actual bed. All upper ends are positive.
At each anchor the lower end independently recovers the label gap
within 10 nm.

| Fixed stencil under label at | Prior inside | Before inside | Split inside | First inside |
|---|---:|---:|---:|---:|
| 4397 final | 0 | 9 | 0 | 0 |
| 4403 | 9 | 9 | 3 | 9 |
| 4404 first | 8 | 9 | 0 | 8 |

The earlier 4397 interval gives a local positive control for real
advance into sites that were clear at the preceding sample. Those
sites are clear after the split and at the first observed 4404 pose.
Conversely, on every reoccupied ray of the 4404 stencil the earlier
4397 solid extended at least **64.70 mm deeper**. One corner still
clears the cylinder by just 0.085 mm at the first 4404 pose. These are
discrete comparisons. They establish neither prior clearance elsewhere
nor the detailed trajectory between samples.

## Why the label fails the support test

Use Earth-relative velocity and spin, with the local upward normal
from centred 1 mm differences of actual clearance in three world axes.
At 4403 and the first 4404 pose the mark closes along this normal at
28.610 and 28.509 m/s. The outward wall speed is 24.919 and 24.854 m/s.
Rotation about the cylinder axis contributes zero to outward speed,
yet contributes 23.551 and 23.384 m/s to material closing.

The [pure spin control](results/spin.csv) holds centre and axis fixed
relative to Earth. Rotate just the label through −0.009649590 rad,
the initial relative axial rate times 1.192322433 ms. The gap falls
from +9.149 to −20.002 mm. The destination bed point was already
8.256 mm inside the unchanged solid. This control demonstrates turnover.
The actual motion also has measurable outward advance.

For distinct leading support, compare adjacent material labels at
azimuths 108–110 and rings 5–7 against the bed and along the centre
label's local bed normal. At both endpoints (108,6) and (109,5) are
already buried and each extends over 70 mm farther along the inward
normal. At the first 4404 pose their gaps are −99.519 and −164.017 mm.
The old tangent point is separating at +0.168 m/s. Its −1.146 m
tangent gap produces no accepted shift or impulse at that substep.

This fails the distinct support and fresh occupancy conditions. Stop
with zero local refinements and zero shadow solves. The archive records
one separating row, unchanged coast and no continuous contact. It lacks
direct pre-solve `stamp` and `last_push` values. A cold start therefore
remains unverified. Passing a fresh touching row to `Hull::solve_from`
can publish its entire projection. No such row was tried. There is no
counterfactual work, pair response or recovery claim. The earlier
[4133 mismatch](../floor-feasible/README.md#how-the-failure-develops)
remains separate. Its pole was clear while another wall site was
2.855 m below the selected surface.

## Reproduce

Use Python 3.11 or newer and the original local Git objects. Reuse
the two read-only input directories from `21-floor-feasible` if already
extracted. In a clean checkout prepare them once.

```sh
d=dist/21-floor-feasible
mkdir -p "$d/inputs"
echo '*' > "$d/.gitignore"
git archive a3dbd209 benchmarks/encounters/{cut-depth,impact-depth} | tar -x -C "$d/inputs" --strip-components=2
```

The [five checks](test_ingress.py) read the pinned archive, recompute
the four tables and compare the committed values without writing files.
For a separate CSV export, pass a new directory to [ingress.py](ingress.py).

```sh
r=benchmarks/encounters/side-ingress
python3 -B "$r/test_ingress.py"
python3 -B "$r/ingress.py" dist/21-side-ingress
```

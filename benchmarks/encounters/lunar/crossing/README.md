# First contact on the two undisturbed lunar approaches

`20-lunar-crossing` · Offline geometry only, on the reviewed [support study](../support/)
at `70711cf5` over `04ffed92`, runtime models 453/454. These are the 0.5 m/s
dry tank and capsule controls. No change to response, contact limits, fixtures,
orbital motion, mission, model, deployment or performance tests.

**The same tangent construction responds too late on the landing and too
early on the slope.** The two surfaces disagree by more than the entire
0.18 mm allowance over [continuous intervals](conflict.csv). These bounds
use the [motion and curvature conditions](bounds.md). Signed gaps are
positive outside, negative inside.

| Approach and elapsed time from placement | Physical field | Moving tangent patch |
| --- | ---: | ---: |
| Landing, 1.0–1.8 ms, still on the accepted incoming coast | One interior point ≤−0.2845 mm | Entire craft ≥+0.0948 mm |
| Slide, 2.6–3.0 ms, extending the incoming coast without impulse | Entire craft ≥+2.0000 mm | One solid rim point ≤−0.2974 mm |

These statements hold throughout the indicated windows. The slide comparison
uses the actual cylinder lip, including its small difference from the solver
ring. The original solver has already responded by then. Sampling the two
surfaces more often cannot make their first contacts agree. This is the
stopping point for the study. No new contact rule is proposed.

## Which touch and which clock

[First-zero brackets](brackets.csv) in ms, rounded outwards. The lower
endpoint ends a clear prefix starting at zero, the upper has a negative
witness. [Both gaps](gaps.csv) in mm and the angles are estimates at the
central search times, without the interval charges. Field values are radial
differences to terrain, patch values are distances to the translated sphere.
Each uses its own minimizing point.

| Case | First zero sought | Time bracket | Estimate | Field gap | Patch gap | Winning rim azimuth |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| ground-landing | Field | 0.36893–0.37494 | 0.37193 | ≈0 | +0.81395 | 151.7° |
| ground-landing | Solver patch | 1.98560–2.00161 | 1.99360 | −0.81397 | ≈0 | 231.2° |
| ground-slow | Solver patch | 1.99375–2.00976 | 2.00176 | +3.77708 | ≈0 | 228.3° |
| ground-slow | Field | 8.60836–8.61257 | 8.61047 | ≈0 | −3.34236 | 274.5° |

The field winner is a finite lower-rim witness. The [all-solid cover](cover.csv)
places the true field minimum at the estimate within −3 to +1.001 µm of
zero. At the patch estimate, the field minimum can lie up to 3 µm below
the reported sample or 1 µm above. At field onset, the patch foot itself
still has about +0.462 and +3.172 mm radial field clearance respectively.
Testing only the patch foot against real terrain would miss the low sector.

[Possible first-touch sectors](feature.csv) include the adjacent face
interior and side. On landing they fall within 146.88–156.49°, at most
1.221 mm inboard or 0.416 mm up the side. On the slope the corresponding
ranges are 273.07–275.85°, 0.306 mm inboard and 0.416 mm up. The opposite
cap and both capsule frusta are excluded. The exact azimuth and whether
the first point lies precisely on the lip remain open.

[Arrival #3 and response #4](../support/contacts.csv) share an epoch on
each accepted trajectory, 1.993603459 ms landing and 2.001759344 ms slide.
The velocity changes at #4. Every comparison after #3 above continues from
the untouched start, **without** that change. In particular 8.61047 ms is
a counterfactual first contact. The original sliding craft goes through
multiple impulses before its roughly 61 ms field crossing.

[Clock ledger](clocks.csv), ms from the original start, one game tick =
1/60 s. The old free-hi is a geometric diagnostic and differs slightly
from the solver ring arrival. The last two columns are arithmetic deadlines
with the same uncertainty as field onset. No response or recovery trajectory
has been simulated from the replacement epoch.

| Case | Old free-hi | Old +1 | Old +2 | Field +1 | Field +2 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Landing | 1.993839 | 18.660506 | 35.327172 | 17.038598 | 33.705264 |
| Slide | 2.001997 | 18.668664 | 35.335330 | 25.277132 | 41.943799 |

## Fixed material points

Each set samples the tank bottom centre plus equally spaced outer and
half-radius rings. Zero azimuth is the actual launch right axis, positive
toward nose × right. Phase ½ shifts each ring by half its own spacing.
The layout remains fixed on the material throughout the coast. The global
reference also checks both caps, sides and other solids independently.

[Layout measurements](sparse.csv). Estimated delay and gap error refer
to the finite field zero above. The minimum confirmed miss is the duration
with a negative field witness while all layout points stay clear, rounded
down. The last column bounds maximum full-solid radial penetration at the
layout's estimated zero, rounded up. These are spatial query counts and
geometry results only.

| Case | Outer + inner + centre | Phase | Delay µs | Gap error µm | Confirmed miss µs | Depth ≤ µm |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Landing | 16+8+1 | 0 | 10.86 | 5.44 | 5.46 | 7.67 |
| Landing | 16+8+1 | ½ | 9.55 | 4.78 | 4.15 | 7.01 |
| Landing | 32+16+1 | 0 | 9.55 | 4.78 | 4.15 | 7.01 |
| Landing | 32+16+1 | ½ | 0.01 | 0.01 | unresolved | 2.21 |
| Slide | 16+8+1 | 0 | 66.17 | 38.17 | 61.97 | 40.74 |
| Slide | 16+8+1 | ½ | 155.91 | 90.00 | 151.71 | 92.61 |
| Slide | 32+16+1 | 0 | 66.17 | 38.17 | 61.97 | 40.74 |
| Slide | 32+16+1 | ½ | 4.55 | 2.63 | 0.35 | 5.13 |

Doubling the unshifted layout leaves the slide's winning site unchanged.
Seven layouts have distinct clear and penetrating intervals. The shifted
dense landing intervals overlap, so the nominal delay there does not
establish a miss. These two starts give no guarantee for another attitude,
terrain or post-impact history.

Each zero search uses 2 endpoints and 23 bisections. A 25 or 49 point
layout uses 625 or 1,225 queries, then 75 or 147 for its own prefix
and penetrating endpoint. The separate rim search uses 256 azimuths
and six 9-point refinements per pose, hence 7,750 queries per search.
The patch uses five queries per pose, 125 per search. Additional costs
to fence the first crossing are in [brackets.csv](brackets.csv), with
[per-band counts](cover.csv) for the independent covers. Numbers of
height evaluations do not estimate elapsed gameplay cost.

## Reproduction

From this checkout, with the retained local arm64 observer and terrain
reader and Python assertions enabled. Choose a fresh output directory.
No build, network or timing run is involved.

```sh
set -e
P=benchmarks/encounters/lunar/crossing
A=/private/tmp/astral-11-strike-audit-745014cf-155/target/strike-audit
B=/private/tmp/astral-23-strike-integration-745014cf-7a4/target/strike-integration/bed
L=/private/tmp/astral-20-lunar-support-04ffed92-155/target/lunar
O=target/crossing/reproduce
python3 -B "$P/test_crossing.py" -v
python3 -B "$P/crossing.py" "$A" "$B" "$L" "$O"
for f in "$P"/*.csv; do cmp "$f" "$O/${f##*/}"; done
```

All five offline tests passed. Two full evaluations reproduced all eleven
CSV files byte for byte. See [input identities](identity.csv), [placement](placement.csv),
[original comparison](compare.csv) and [controls](controls.csv). A deliberate
+0.25 mm axial shift leaves roughly +0.250 and +0.249 mm patch gaps at
the respective actual arrivals. Keeping the bed at time zero while the
craft moves instead gives −0.03956 and +4.14136 mm. The latter slide
case has no opposite endpoint signs by 12 ms. A blank control estimate
means unbracketed, with no claim about intermediate signs.

# Independent high-speed checks

Run `python3 -B -m unittest -v` in this directory. Only the standard library is needed. The [capture contract](schema.md) defines clocks, units, part identities and output conventions for both production studies. Nothing here changes a simulation call.

## Reference calculations

For a convex pair the signed translation distance is the largest separating gap over unit directions. Positive means clear. When negative its magnitude is the least translation needed for separation. The [geometry checks](geometry.py) use an analytic meridian for two parallel round solids. Adding axial slices of one frustum to the reflection of the other gives a piecewise linear radius profile with the larger radius slope first. Distance to either cap disk or a side segment gives the exact signed distance in that meridian. A sphere offsets this distance by its radius.

For skew axes, enclose the result by rotating one solid into alignment and charging the maximum surface travel. Include direct separating planes. For boxes test face and edge-cross axes. Optional refinement subdivides the unit sphere and bounds every direction in each triangle with one witness in the Minkowski difference. A fixed subdivision budget leaves an interval. These are geometric bounds evaluated in double precision, without outward rounding. A bed plane uses the minimum of the two cap projections about the posed centre. A local terrain projection is not a bound on intervening terrain.

The [chronology checks](oracle.py) minimize the convex gap along a translating, fixed-orientation pass before seeking the approaching root. A projected crossing on this hypothetical free path is distinct from the subsequent accepted motion. Analytic thin-slab and sphere controls begin and end clear. The tests also force a missed hit, invented hit, moving near miss, skew overlap, cap reversal, timing error, late publication, fracture and missing identity.

For endpoint lower gap bounds *a* and *b* and a certified upper bound *s* on total relative surface travel, every interior gap is at least (*a* + *b* − *s*) / 2. Apply this only across a continuous interval with known geometry. Endpoint velocities alone cannot establish *s*. A measured violation suffices to reject a trajectory, whereas sampled compliance leaves uncovered spans unresolved.

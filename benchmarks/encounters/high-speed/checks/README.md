# Independent high-speed checks

Run `python3 -B -m unittest -v` in this directory. Only the standard library is needed. The [capture contract](schema.md) defines clocks, units, part identities and output conventions for both production studies. Nothing here changes a simulation call.

## Reference calculations

For a convex pair the signed translation distance is the largest separating gap over unit directions. Positive means clear. When negative its magnitude is the least translation needed for separation. The [geometry checks](geometry.py) use an analytic meridian for two parallel round solids. Adding axial slices of one frustum to the reflection of the other gives a piecewise linear radius profile with the larger radius slope first. Distance to either cap disk or a side segment gives the exact signed distance in that meridian. A sphere offsets this distance by its radius.

For skew axes, enclose the result by rotating one solid into alignment and charging the maximum surface travel. Include direct separating planes. For boxes test face and edge-cross axes. Optional refinement subdivides the unit sphere and bounds every direction in each triangle with one witness in the Minkowski difference. A fixed subdivision budget leaves an interval. These are geometric bounds evaluated in double precision, without outward rounding. A bed plane uses the minimum of the two cap projections about the posed centre. A local terrain projection is not a bound on intervening terrain.

The [chronology checks](oracle.py) minimize the convex gap along a translating, fixed-orientation pass before seeking the approaching root. A projected crossing on this hypothetical free path is distinct from the subsequent accepted motion. Analytic thin-slab and sphere controls begin and end clear. The tests also force a missed hit, invented hit, moving near miss, skew overlap, cap reversal, timing error, late publication, fracture and missing identity.

For endpoint lower gap bounds *a* and *b* and a certified upper bound *s* on total relative surface travel, every interior gap is at least (*a* + *b* − *s*) / 2. Apply this only across a continuous interval with known geometry. Endpoint velocities alone cannot establish *s*. A measured violation suffices to reject a trajectory, whereas sampled compliance leaves uncovered spans unresolved.

## Auditing a capture

Pass one or more complete case directories to `audit.py`. Write to a new directory outside the source and capture trees. All operations are offline and untimed.

```sh
python3 -B audit.py --out "$OUT" "$PAIR"/pair-* "$PAIR"/tank-* "$GROUND"/ground-*
python3 -B witnesses.py "$OUT" "$PAIR"/pair-* "$PAIR"/tank-* "$GROUND"/ground-*
```

The [reader](capture.py) expects the [shared schema](schema.md), plus the producer-specific auxiliary records listed below. It recomputes the geometry from posed dimensions. In particular the pair check does not use the supplied nearest index, direction, depth or gap to choose a candidate. It tests cross-owner pieces with an enclosing-sphere rejection. The local ground reconstruction uses the supplied instantaneous bed model. It does not independently regenerate the terrain.

- Pair `steps.csv` gives requested and published clocks. `bodies.csv` gives the mass ledger per sample. Group pieces by sample, retain equal-time ordering, count each physical slot once, compare all source identities to the initial inventory and distinguish dry mass from discharged propellant. A newly split joint is audited on the previous geometry at the same epoch by assigning the later partition to the former solids. Original owner and solid index remain in the evidence.
- Ground `ticks.csv` provides the publication clock. Group path rows by step. Body observations can locate a violation on an individual fragment but cannot establish simultaneous separation of all pieces. For each posed frustum recover the local sphere centre as bed point minus body radius times the normal. Use the analytic point-to-frustum distance less body radius. The reported direct radial depths at selected points sample a different surface. A single plane at release would miss the ridge.

## What each result means

In [summary.csv](baseline/summary.csv), `free_lo_s` and `free_hi_s` bracket a *reference* zero. `near_s` is the first accepted geometric sample with gap lower bound ≤1 µm and upper bound ≤20 µm. This is a screening rule for locating the observation, never a relaxation of the timing or overlap tolerances. `response_s` is the reported first ground response or first positive normal impulse. `logged_speed` and `logged_closing` refer to the incoming witness. `centre_speed` uses the participating shape centres. Closing at a rotating witness can differ. Timing gates use the worst of bracket width and absolute errors at its two ends, and charge full approach speed against 1 mm.

- [Pair translation](sweep.py) starts with every original posed piece and each centre velocity. For the 8 s preset use the last published pre-impact pose. Find the first possible intersection and first proven overlap under linear translation. Axis projections remove impossible times. Skew pairs use spherical directional bounds at interval midpoints and a translation speed bound. Earlier unresolved intervals widen the bracket. Fixed pose and velocity are a reference, not the exact gravitational orbit.
- The [ground producer](../ground/) supplies two extra poses on either side of a free zero. Recompute the signed gap at both. The Moon reference coasts without spin from the initial release. Earth uses only an incoming twist over ±100 ns, after any prior breakup. This checks a local zero and cannot rule out an earlier unobserved contact. The supplied pose, terrain patch and physical model are shared inputs, so the sign test is independent of the collision flag but cannot validate their construction.
- `patch` is the instantaneous locally translated sphere versus the filled taper. `min_radial_m` is the producer's signed radial sample against edited terrain. `external` compares distinct original craft. `released` compares separated pieces from one craft. `precut` compares those same members immediately before separation at the same epoch. `seam` separately tracks the original pilot or ground capsule/tank interface while still attached. All `peak` fields exclude permanently welded pairs and include the pre-cut state. A solid that itself tears into fore/aft halves cannot be mapped backwards as two distinct previous solids. That transition increments `ambiguous_cuts`.
- `*_lo_m` and `*_hi_m` bound the maximum over the **recorded samples**, with separate witness and upper sample IDs. They can come from different observations. `max_accepted_dt_s` is the largest adjacent epoch spacing in this stream, including individual-body samples. It does not certify coverage for each body. A missing reference or group remains blank. `last_outside_s` records the last **proven** violation of ordinary contact tolerance in an observed group. The aggregate `samples` count includes shortened diagnostics, separately counted under `diagnostic_count`. The two free poses are excluded.
- [Targets](baseline/targets.csv) use both the upper end of the reference bracket (`free_hi`) and the first geometric observation (`near`). Only full synchronized observations within 2 ps count as co-timed, using the final state at an equal epoch. The before/after columns show actual times and upper depths on the recorded boundaries. A separate shortened ground probe never substitutes for a natural sample. T + 1/60 and T + 2/60 are half-ticks 2 and 4.

## Baseline findings

The 22 cases contain 767 natural calls, including early returns, and 79,976 observation groups excluding shortened diagnostics. No published step stalled. All original part IDs survived, including the lunar tank split into two 125 kg halves. Dry mass remained accounted for. Ejected fuel is not missing hardware. All 19 positive responses met the two reference timing gates. The two-mover cases used one physics worker.

| Case | First observed response | Peak observed penetration | Interpretation |
|---|---:|---:|---|
| Opposed ±8 km/s | 9.375 ms | **392.392 mm** | Exceeds 300 mm at the first severance |
| Head, bulk and warp | 18.750 ms | 240.257–240.258 mm | First severance 240.180 mm, then additional travel |
| Rendezvous preset | 7999.199909 ms | 159.901 mm | Already present at cut |
| Glance and mirror | 19.101609 ms | 68.72–72.60 mm | 8 km/s relative, 5,822 m/s normal closure |
| Lunar normal | 0.992842 ms | 12.175 mm | Sampled radial terrain depth separately reaches 210.796 mm |
| Lunar oblique | 1.050145 ms | 130.473 mm | Exceeds preferred 100 mm on the active collision surface |
| Lunar ridge | 20.676036 ms | 0.00370 mm | Later slope intersects an initially clear path |
| Earth | 1.008751 ms | 68.895 mm | Released parts, not bed depth |
| Earth intact | 0.007547 ms | 0.1771 mm | Unsevered joint separately compresses 68.564 mm |

Opposed samples 5→6 go from a touching joint to 392.392 mm overlap while pilot solids 6 and 7 still share an owner. At sample 7 the second changes to owner 2 solid 0. The same depth survives correction and publication at sample 11. A later external correction cannot prevent this earlier violation. Warp publishes practically no overlap despite its 240 mm internal peak.

Earth has a different sequence. At 1.002159 ms, before contact, the tank separates about 52.5 mm above the bed. It reaches the moving patch at about 7,965 m/s as owner 1. Retaining only the pilot would miss it. At the two gentle lunar controls, sampled active-patch depths are under 63 µm while direct radial terrain samples reach 0.528 and 0.875 mm. The stock slow pair has zero observed external depth and 0.474 mm internal elastic joint motion. The dry-tank controls stay within 50 µm.

Every positive case has compatible observations before and after both control deadlines. Only opposed had a synchronized natural observation within 2 ps of `free_hi + 2/60`. Only head, bulk and opposed did at `free_hi + 1/60`. All seven shortened ground checks found zero eligible depth at both deadlines. **The time between observations remains unresolved.** These data cannot establish a universal continuous peak or exact recovery for all cases.

## Negative controls

The two orbital passes retain 5 mm measured Y clearance. For the fixture's unpowered, unspun constant pose in vacuum, allow 2 km centre separation for 1/6 s (under 160 m initially plus 8 km/s travel), with radius above 6,000 km. Central gravity has derivative norm at most 4 × 10⁻⁶ /s² there. Charging differential acceleration across the entire interval still leaves at least 4.88 mm. Both are clear under those assumptions.

The independent lunar miss bound uses the [terrain slope envelope](../../../../src/ground.rs) of 50 m/m. Over the 50 ms unpowered pass the minimum radius exceeds 1,730 km. Allow a factor 52 for radial clearance change including angular scale. Start with a measured radial point on each piece, charge the distance from this witness to the centre plus the enclosing radius, then charge 8,010 m/s between endpoints. This allows 10 m/s above the initial relative speed on a lunar coast shorter than 0.051 s. The endpoint inequality leaves at least 9.95 m for all three pieces. This bound depends on the recorded terrain points, the slope envelope, unedited terrain and the stated unforced fixture.

## Retained evidence

The [pair baseline](../pair/) is 79a9288a on 4d371a11. The ground capture is `verify1/observed`. The raw directories are `target/fast-pair` in the pair checkout and `target/fast-ground/verify1/observed` in the ground checkout. Reproduce with the two producer drivers and the commands above. Compare [input hashes](baseline/inputs.csv), summary and targets. The reducer also writes each complete ordered observation table to the specified output directory. To check the 51 retained [witness groups](baseline/witnesses.csv) without a simulation or full logs, run `python3 -B witnesses.py baseline`. This re-evaluates the selected observations only.

## Fracture retries

The [first trial](split-v1/summary.csv) retried a large proposed material increment. The [second trial](split-v2/summary.csv) checked accumulated compression instead. Both used the stock call sequence. These are independent measurements from accepted poses, with the peak taken across the full captures, including stressed geometry at the instant **before** separation. No per-case penetration limit entered the reduction.

| Case | Stock peak (mm) | First trial (mm) | Second trial (mm) | Second trial pilot seam (mm) |
|---|---:|---:|---:|---:|
| Opposed | 392.392 | 161.703 | 171.854 | 155.886 |
| Head | 240.258 | 166.804 | 166.804 | 160.179 |
| Bulk | 240.258 | — | 166.804 | 160.179 |
| Warp | 240.258 | — | 168.757 | 168.757 |
| Preset | 159.901 | 163.671 | 159.901 | 159.901 |
| Glance | 68.72–72.60 | 68.72–72.60 | 68.72–72.60 | 0 |

In the second trial, the opposed pilot joint opens first. The largest intrusion is on the other craft, solids 6 and 7 at sample 15, 9.921 ms. Head and bulk also peak on that craft at sample 20, 19.564 ms. On separation the same depth is present, then falls. No later **observed** peak undoes the reduction. These axial cases exceed the preferred 100 mm. The worst sampled second trial is below 300 mm. Overshoot between samples is still possible. The low-speed cases retain the 50 µm external gate. All original sources and dry mass remain accounted for. Changes to damage, fuel loss and subsequent collisions are outside this geometric test.

For each trial run the capture commands above with its own set of input directories, omitting ground. In the pair checkout the two retained inputs are `target/split-v1` and `target/split-v2`, with matching `target/split-v1.rs` and `target/split-v2.rs` for the transient response on 79a9288a. Their respective source SHA-256 values are `509ec0c381e19871600841d5a44078b93859f5b610730705ac58516bf2d94e7c` and `56c3b53d8e1601a3ed92f58e31e2853c6fb23d6f9b8ef0de4cc55db9c5ff8687`. Run `python3 -B witnesses.py split-v1` and `python3 -B witnesses.py split-v2` here to verify the retained geometries offline.

### Sensitivity to the starting distance

Run `python3 -B shifted.py "$PAIR_TARGET/joint-phase" "$OUT/shifted.csv"`, where `PAIR_TARGET` points to the pair checkout's target directory. The [15 checks](shifted.csv) use plain pose and clock records from the stock, second and finer trials. Hashes include the material logs for attribution. The logs do not supply the geometric answer. These are the five requested leads per arm, a subset of the wider producer sweep.

| Lead (m) | Stock peak (mm) | Second trial (mm) | Finer trial (mm) |
|---|---:|---:|---:|
| 126.57 | 174.504 | 161.428 | 156.330 |
| 126.58 | 174.098 | 174.098 | 155.930 |
| 127.07 | 154.442 | 154.442 | 154.442 |
| 127.08 | 652.906–652.907 | 167.059 | 157.265 |
| 259.00 (opposed) | 960.882–960.883 | 173.495 | 158.602 |

The 1 cm change at 126.57–126.58 m crosses the retry threshold. At 127.07–127.08 m the stock result jumps by almost half a metre. Its two deepest cases already measure 634.696 and 960.553 mm before the cut. In the second and finer trials the bracketing observations around two ticks were clear on all five leads. These 15 exact deadlines are unsampled. The finer response illustrates step sensitivity and does not supply a physical reference solution.

## What happens between the samples at two ticks

The [deadline check](deadline/) covers the natural accepted interval containing `free_hi + 2/60` in all 12 positive small-pair cases on stock and the second trial. Under the recorded motion assumptions, the preset retains at least 51.887 mm clearance throughout the interval. The original sampled observations above remain unchanged. The interval calculation is specific to those poses, coefficients and calls. It does not bound earlier unsampled peaks, shifted leads or terrain.

The [corrected guard](deadline/README.md#linking-the-corrected-guard) reproduced every recorded step, pose, body, event and interval coefficient in those 14 small-pair captures, including the two clear controls without deadlines. The 12 conditional deadline bounds apply to those matching trajectories. The separate shifted-distance table remains specific to its original trials.

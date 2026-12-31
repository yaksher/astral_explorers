# Why two separated Saturn V fragments became embedded

**21-cut-depth** · Offline evidence for tasks 14, 20, 21 and 23. Dry
craters at `525f8ccf`, model **457**, parked pair, 500 m/s unless
specified. This continues the [earlier material check](../impact-depth/README.md)
at `73b15770`. No game changes, model 459 observations or performance measurements.

**The first impact was detected. The solver then repeatedly deferred
the next response to the end of a loaded or sliding interval.** Ground
impulses drove the pieces back together inside those intervals. Discrete
position corrections could remove only part of the accumulated overlap.
After the pair nearly cleared, a ground translation caused a second deep
overlap. These are real intersections of the game's collision solids,
verified independently of the support query.

## What separated, and when

[Cut poses and bounds](results/controls.csv) show that the 500 m/s
collision did not inherit the depth. The original S-II and S-IC have
at least 7.978 m of projected clearance on both stacks. The two fragments
have already taken damage 100 when they detach.

| Time (s) | Parent feature and released feature | Failed slots | Lower bound on clearance on both sides |
|---|---|---|---:|
| 0.474457117493 | S-II 12/5 becomes 27/0 against fore S-IC 13/2 | 12, slots 2–3 | 48.257 m |
| 0.548892737479 | Fore S-IC 13/2 becomes 29/0 against 27/0 | 13, slots 1–2 | 39.265 m |

Neither cut moves a cap centre at recorded precision. Through ticks 52–62
these are single members with no joints, no pose replacement and unchanged
cylindrical shapes. Whole S-II instance 12 has radius 4.0292 m and
half-length 10.71626 m. Fore S-IC instance 15 has radius 5.0292 m and
half-length 9.11606 m. S-II stays dry at 23,450.73 kg. S-IC vents gradually
from 602,306.11 kg at first contact to 561,181.35 kg at the peak and
533,764.84 kg on re-entry. Its local centre varies by less than a picometre
per sample, with zero fuel shift. [End centres and mass records](results/endpoints.csv)
retain the inertial transforms. The earlier 11/29 event involved a
different S-IC and had already cleared by publication 35.

At **250 m/s**, the S-IC and F-1 on each intact stack start 4.739 µm
inside one another. At 0.025868984058 s, the damaged engine (100) is
already **568.529–568.578 mm** inside the tank, both on body 10. Slots
8–9 have failed. The cut from 10/12 and 10/13 to 10/12 and 11/0 moves
the end centres by under 1 nm. The opening peak is 619.361–619.411 mm.
Publication 0 still has 306.713–306.755 mm. The [earlier complete scan](../impact-depth/results/ticks.csv)
reports zero at publication 1. This control needs a separate examination
of attached geometry before release.

## Which motion was accepted

[Advances](results/advances.csv) join each accepted world swap to its
actual pre-solve pose and subsequent cut. The following bounds are in
metres. Negative values certify at least that much projected clearance.

| Tick | End (s) | Seq | Accepted before pair solve | After resolution and cut | Decision |
|---|---:|---:|---:|---:|---|
| 53 | 0.891628743 | 4075 | ≤−0.181726 | ≤−0.181726 | Last clear |
| 53 | 0.893396996 | 4078 | 0.001398–0.002021 | 0.001398–0.002021 | First hit, shortened trial |
| 53 | 0.905377044 | 4133 | 0.381733–0.382062 | 0.281734–0.282062 | Curved slide |
| 56 | 0.941628743 | 4276 | 1.401813–1.402114 | 1.301734–1.302114 | Curved slide |
| 56 | 0.947541661 | 4287 | 1.557720–1.558050 | **1.464075–1.464405** | Loaded |
| 56 | 0.950840690 | 4308 | 1.275269–1.275341 | 1.275269–1.275341 | 16/17 selected |
| 58 | 0.981911702 | 4397 | 0.049362–0.051441 | 0.001883–0.002022 | Curved slide |
| 58 | 0.986680991 | 4404 | 1.078665–1.079070 | 0.978665–0.979070 | Curved slide |
| 60 | 1.010613738 | 4485 | ≤−0.120061 | ≤−0.120061 | Clear again |

* At **4078** a 2.918366 ms trial predicts a hit 1.768253 ms in.
  The accepted prefix has at least 21.253 mm clearance just before
  the last ground call. That call moves 27 by 26.985 mm. The retained
  impact row has zero depth, 90.484 m/s closing speed and 899,192 N s
  normal impulse. No position split runs on that row. Six more
  positive-duration pair solves follow before the long advance.
* At **4133**, initial opening is 0.005184 m/s with a 50 µm support
  reading. No prior load is active. Over **5.842643456 ms**, the cast takes
  the curved `Pair::first` slide at [swing.rs](../../../src/swing.rs)
  line 458. In [intercraft.rs](../../../src/intercraft.rs) line 1717,
  `slide_end` returns on normal dot 0.998218 > 0.95, ahead of the
  small-depth check and the subsequent curved shallow proof. Closing
  speed by arrival is 67.861 m/s. The 424,176 N s pair response and
  100 mm split leave 282.061 mm. By publications 54 and 55 this
  grows to 624.159 mm and 1.217698 m.
* At **4286**, a same-epoch follow-up to the 1.302114 m residual
  supplies 269.636 N s and reduces closing speed to about 4e−12 m/s.
  It cannot split again at zero elapsed time. **4287** takes the
  prior-load branch at `swing.rs` lines 375–393 over 5.912917890 ms.
  Normal dot is 0.99999918. Static support allows positive gaps up to
  120 µm and admits deeply negative gaps. The endpoint is closing.
* At **4404** the curved slide accepts a 4.769290 ms endpoint with
  normal dot 0.999812 while opening at 15.296 m/s. It is much deeper
  than the 50 µm threshold for clearing a separating pair.

For all three long decisions the cast returned **positive time equal
to dt**. The support travel limit at `intercraft.rs` line 2820 requires
both a supported epoch and a hit at the initial clock increment. Only
4287 was supported. All three saw infinite `support_limit` and
`earliest == dt`. Each cast matches the next accepted time, normal and
depth in the direct constraints. Across 49 such positive-time pair
selections, 28 took curved slide, 9 uniform slide, 11 loaded and 1 the
first-hit path. The separate 4308 acceptance ends at another pair's
event. There is no direct or carried 27/29 row at that instant.
The observer does not distinguish early rejection from culling on
unselected candidates.

## How ground reloaded the pair

[Ground witnesses](results/ground.csv) use the unfiltered TER7 journal
from immediately before terrain selection and the same high-energy
bowl substrate as the solver. Earth-fixed sites are computed at each
accepted substep's own time. Full terrain includes skids. At each of the
19 selected calls there is one returned arm and no coast before or after.
A 9×64 cylinder-wall sample finds another witness where applicable.
The full-floor wall column evaluates the same site as the substrate
minimum. It is not a global minimum on the full floor.

* At **0.900804720 s** inside 4133, the tangent says −72.208 mm.
  The arm is actually 0.548 m above the substrate and 0.860 m above
  the full floor. Elsewhere the cylinder is at least 2.855 m buried
  on both. The ground call translates 27 by 72.208 mm and delivers
  519,798 N s. [Transporting the eventual pair arms](results/loading.csv)
  in the two body frames along the final normal, ground changes closing
  speed by +73.847 m/s. Those arms start at +6.711 m/s closing, and
  other motion contributes −12.697 m/s. The initial cast uses its own
  normal and nearest points.
* In **4287** three ground corrections totalling 90.047 mm travel on
  27 add 33.463 m/s closing on the transported arms. Removing only
  the observed translation vectors from the final poses still leaves
  **1.468040–1.468369 m** of overlap. The corresponding check at 4133
  leaves 311.354–313.974 mm. These geometric subtractions retain all
  velocity changes and rotations. They cannot predict a replay with
  ground contact disabled. The loading table also separates centre
  motion, translation and rotation on one fixed plane. Its start value
  may exceed the initial minimum depth.
* At **4404**, three separating substeps leave the tangent gap at
  −1.146 to −1.151 m. At the final substep the pair has at least
  **59.837 mm clearance** immediately before ground. The point becomes
  active. Its tangent gap is −1.154095 m and its actual clearances are
  −3.283 m on substrate and −3.293 m on the full bed. A 1.154095 m
  translation of 27 puts the pair back through one another. The sampled
  wall is still 2.346 m below the substrate afterwards. The ground
  operation adds 241.542 kJ. The opening pair receives zero impulse and
  separates by only 100 mm. A further 1.256630 m translation of 27 on
  tick 61 still leaves at least 244.351 mm of pair clearance.

## Impulses, position limits and recovery

The [57 velocity solves](results/contacts.csv) include eight at zero
elapsed time, 34 positive normal impulses and 26 reported collision
starts. Forty-seven positive-duration position splits run. The peak
32.143 m/s hit delivers **235,234.791 N s** along the normal in a
16-iteration pair-only velocity solve, dissipating 4.042192 MJ.
The 12-iteration translation pass requests 100 mm of pair relief, with
a 47.649 mm floor clearance limit on 27. It proposes translation lengths
112.395 and 42.372 mm, then [caps each body](../../../src/intercraft/separation.rs)
at 100 mm. Only 93.645 mm of depth is removed. Mechanical energy rises
217.522 kJ during that split. At 0.950272989 s the pair then carries
6.641 MN s against a simultaneous 6.682 MN s floor row on 27.
That 48-iteration solve dissipates 107.920 MJ including the floor.

Across all 57 solves the pair and simultaneous floor dissipate
448.775 MJ. The position splits add **8.804 MJ net**. In the rotating
Earth frame the check uses translation and spin relative to Earth,
the full inertia tensor, gravitational potential and centrifugal
potential. For each instantaneous solve the signed total change
matches negative row losses within 0.00001 J. The largest linear
impulse residual per body is below 2e−8 N s. These are local,
fixed-mass differences. Standalone ground work is separate in
`advances.csv`. No whole-crash energy balance across fuel venting,
drag or deformation is inferred.

[Recovery](results/recovery.csv) follows each tick's highest accepted
pre-solve reading to the first actual cut at or after each elapsed
1/60 s boundary. Times use the simulation clock. The requests begin
at 1/60 s, and their actual durations need not equal 1/60 s.

| Peak tick | Publication (m) | First cut after +1 tick (s, m) | First cut after +2 ticks (s, m) |
|---|---:|---|---|
| 53 | 0.282061 | 0.922043710, 0.624159 | 0.938710377, 1.217698 |
| 56 | 0.776179 | 0.964208327, 0.557954 | 0.981911702, 0.002022 |
| 58 | 0.849250 | 1.004563229, 0.352726 | 1.021041037, ≤−0.611822 |

Publication 57 is 326.483 mm. Publication 59 is 264.034 mm. All sampled
accepted endpoints after 4484 are clear through tick 62. The full
181-request cut and publication scan finds no later 27/29 support.
This does not bound every continuous interior pose.

## Offline reproduction and limits

[Portable poses](results/poses.json.gz) contain exact decimal state
fields, both control marker streams, raw stream hashes and source pins.
The top-level keys `250` and `500` contain the selected clocks, solids,
tanks, joints and support rows. In `500.audit`, cast sequence numbers
refer to the sample immediately **before** acceptance. Steps use the
accepted sequence, with free and ground on either side of each
`Debris::contact`. Velocity and split entries use the preceding sample
before the solve and translation respectively. Only velocity rows
carry physical impulses. For a floor row with a journal key, look up
`500.journals[key]` for the hex TER7 bytes. Full journals are kept for
27. Body 29 contributes step poses and selected terrain rows.

The [independent hull method](../impact-depth/hull.py) checks separating
axes of inscribed polygons and exact circular support on a candidate
plane. Positive inner depth certifies overlap. Negative plane depth
certifies clearance. A blank lower field leaves the inner test
inconclusive. The report uses 96 sides for ordinary endpoints, 256
for selected witnesses, 192 at cuts in the topology comparison and 128
for ground subtractions. The calculation uses double precision and
addresses collision solids, without drawing conclusions about rendered
skin or metal thickness.

From the repository root with Python 3.11 or later, run the portable
checks without a build.

```sh
r=benchmarks/encounters/cut-depth
python3 -B "$r/../impact-depth/test_hull.py"
python3 -B "$r/test_report.py"
python3 -B "$r/report.py" "$r/results"
```

The retained worker `wt-ad1cbea9-ac1/dist/21-cut-depth/probe1`
holds the observer, four raw exports, logs and pins. Recreate the
tables from those records into a fresh directory as follows.

```sh
d=dist/21-cut-depth
python3 -B "$r/export.py" "$d/probe1" "$d/replay"
python3 -B "$r/report.py" "$d/replay" --write
diff -qr "$r/results" "$d/replay"
```

To rebuild separately, use matching content, a fresh name and the
[previous observer's prerequisites](../impact-depth/README.md#rebuild-and-compare-raw-records).
The build helper archives `525f8ccf`, injects private hooks, takes the
shared Cargo lock, verifies the fresh manifest path, pins the test binary
and removes the source copy. Captures use isolated homes. Never benchmark
the observer.

```sh
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
python3 -B "$r/capture.py" build fresh
python3 -B "$r/capture.py" run fresh
python3 -B "$r/export.py" "$d/fresh" "$d/fresh-results"
python3 -B "$r/report.py" "$d/fresh-results" --write
```

A rebuilt executable may have a different hash. Compare the seven CSV
tables and all decoded stream hashes. At both speeds all ten streams
match byte for byte across one and four workers after decompression.
All 181 request markers per run match the original crater controls.
The earlier observer's marker and collision-start hashes also match.
All clocks advance without reversals or a reported limit.

## Next diagnostic gates

Test aligned loaded and sliding deferrals separately against a bounded
relative-motion check, including accelerated motion with shallow endpoints
and deep interior return. Test projecting terrain with the other body
present, carrying the displacement into a coupled constraint before
accepting the state. Keep an explicit progress check when the starting
pose is already deeply embedded. Re-run both large crashes and the
earlier 11/29, separating-rim and slow support controls. Track every
accepted pre-solve and post-split peak, two elapsed ticks, missed
contacts, injected work and solver limits even if IDs change. The
300 mm brief high-speed ceiling and 100 mm target fail here.
Keep strict slow-contact tolerances. No candidate is enabled.

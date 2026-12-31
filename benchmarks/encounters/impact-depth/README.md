# Why two S-IC tanks overlapped by 4.42 m

**The ground solver translated an entire tank through its neighbours.**
At 0.541690617701888 s in the ordinary parked 500 m/s run the accepted
flight contains a real overlap of the collision solids. The previous
duration experiment at `bc2d0b97` saw the support depth and two starts
in `benchmarks/encounters/duration/results/outlier-starts.csv`.
The winning pair is the two tanks.
The simultaneous J-2 and fin contact is small.

This is an offline investigation for `21-impact-depth`. Both archived
sources use stock model **457**. `before` is `e786fb05`, `after` is the dry
crater correction `525f8ccf`. No model 459 run, gameplay edit, timing or
change to orbit propagation is included.

## First operation that creates the large overlap

In [geometry.csv](results/geometry.csv), IDs are body / solid index. The
whole S-IC 11/0 is a dented cylinder of radius 4.659868 m and half length
18.232121 m. Its opposite is 12/3, the fore S-IC cylinder of radius
5.029200 m and half length 9.116060 m. Both are part 28, original instance
15, from **different** stacks. Both have damage 100. The full poses,
crush offsets, velocities, angular velocities, members and joints are in
[the saved witnesses](results/witness.json.gz).

| Operation in tick 32 | Time (s) | Independent translation to separate (m) |
|---|---:|---:|
| Previous accepted state | 0.5416872291585504 | ≤0.000000072 |
| Free endpoint, before the last ground translation | 0.541690617701888 | ≤0.000000098 |
| Accepted motion after ground response | same | 4.521356–4.521739 |
| After transmitting interbody impulses and wear | same | 4.521356–4.521739 |
| After position correction and cuts | same | 4.421356–4.421739 |

1. The previous direct 11/12 contact closed at 46.525 m/s and delivered
   5.29325 MN s normal impulse. During the next 3.389 µs the two end-cap
   centres on 11 move 2.833 and 1.346 mm before projection. Those on 12/3
   move 1.637 and 1.862 mm. See [motion.csv](results/motion.csv).
2. In [Hull::solve_from](../../../src/contact.rs), the tangent under 11's
   mass centre gives a gap of −5.178865793 m. No building, alternate rim
   strike, new damage or continuous-support drift was involved.
   `GroundPatch::project` proposes a displacement of `(1e-9 - gap) * normal`.
   The only point ceases separating. The assignment to `local.r` under
   `result.touching` applies **5.178865794 m** to the centre and both ends
   of 11, with impulse (−809.994, 427.061, 59.817) N s. The other tank
   stays put during this correction. It happens inside the motion accepted
   by [intercraft](../../../src/intercraft.rs), before contact resolution.
3. The sole direct row at that time is 11/0 against 19/0, the aft half
   of the other S-IC. Its cast depth is zero, closing speed −9.196 m/s
   and push zero. This pair went from ≥226.55 mm projected clearance
   before the jump to ≥3.15997 m overlap. No carried rows entered the
   solve. Completing the touching island adds 11/12, 11/23 and 12/25.
   The solver **does respond** to 11/12 at 43.079523 m/s, with
   1.746179 MN s normal impulse and 45.383 MJ loss. See
   [impulses.csv](results/impulses.csv) and the same-time contact rows.
4. The translation solve in `separate` caps correction per constraint at
   0.1 m. The tank centres move 93.274 and 6.726 mm. The static query
   now reads **4.421738547049566 m**, unchanged at the cut. The aft
   overlap remains 3.072833 m. J-2 12/1 against fin 25/0 was only
   50.450 µm deep before correction, closed at 0.266260 m/s with
   258.686 N s normal impulse, and clears by ≥5.12 mm afterwards.

### Mass and topology

The paired `lineage-*` snapshots follow the parked tank through bodies
1 → 5 → 9 → 11 and the incoming one through 0 → 3 → 7 → 12. Body 11
separated at 0.033075190 s. Body 12 formed at 0.051048234 s. At
0.379753569 s its worn whole tank split into the fore on 12 and aft
on 19. At that cut 11 was still more than 22 m from both sections.

At the jump, 11 weighs 65,936.37 kg with empty propellant stores, zero
fuel shift and no active rupture. Its material pose and local mass centre
are unchanged. Body 12 also holds the aft S-II, J-2 cluster and collar.
Its mass is 914,327.363 kg. The gradually rupturing fore tank has
261,185.041 kg fuel and 592,890.042 kg oxidizer. No member loses mass
over the 3.389 µs interval. The cluster's local mass centre changes by
7.62 nm, then stays fixed through the solve. No tank is replaced there.

The collar joint breaks **1.613 ms later**. The fore becomes 28/0 at
0.5433034732902697 s. Its body centre changes by 533.744 mm while its
material ends stay in place. Independent depth is 3.508409 m on both
sides of the cut. Tracking 11/0 against that same fore gives 1.247060 m
at publication 32, then projected clearances ≥4.06, ≥306 and ≥897 mm at
33–35. The first cut or publication at least 1/60 s after the event is
at 0.558370728 s, depth ≤48.52 µm. At least 2/60 s later the first
sample at 0.575639035 s is clear by ≥41.45 mm. These samples do not
bound all intervening motion.

## A ground crossing happened earlier

The projected sphere tangent is determined at the centre of mass.
A long cylinder can present a different end to that tilted sphere
than to the actual terrain. [bed.csv](results/bed.csv) compares the
sole solver point and a material point on the low cap, **before**
projection. Negative means buried. The two numbers in each clearance
column use the full edited floor and the high-energy substrate, in
that order. The stock rows agree on both.

| Source, time (s) | Tangent gap (m) | Solver arm over floor (m) | Low cap over floor (m) | Applied shift (m) |
|---|---:|---:|---:|---:|
| Stock 0.538305426 | −0.92238 | +10.98602 / +10.98602 | +0.00853 / +0.00853 | 0 |
| Stock 0.538345233 | −0.91781 | +10.98545 / +10.98545 | −0.01689 / −0.01689 | 0 |
| Stock 0.541690618 | −5.17887 | +10.98060 / +10.98060 | −2.06885 / −2.06885 | 5.17887 |
| Dry 0.587599434 | −0.83639 | +5.68948 / +5.41342 | +5.04893 / +5.04893 | 0.83639 |
| Dry 0.592014812 | −0.73838 | +6.41796 / +6.16552 | +5.86103 / +5.86759 | 0.73838 |

* The stock trace has 385 contiguous logged ground substeps for 11
  from 0.522492653 s through the jump. The first 304 clear a conservative
  whole-cylinder check. The last clear lower bound is +0.122 mm. The
  next sample has a buried point near fixed east −14.721 m, Z +3.251 m
  on a raised lip. Following that **same material arm** gives +8.535
  to −16.895 mm in 39.807 µs. Both poses belong to accepted sequence
  3263. The full terrain journals are byte-identical. The prior 11/12
  pushes occur at 0.537349924 s, the next 10/11 push at 0.539043631 s.
  No intervening pair impulse or cut causes this crossing. Earlier
  impulses can of course set the incoming motion.
* At the crossing the solver's single point is separating and its
  tangent gap is getting less negative. The low rim is descending into
  the actual bed without a ground response. The alternate edited-rim
  test requires a positive gap above the skin. Here the tangent gap is
  already negative. Later the substrate revision changes from 11 to 12
  at 0.538903592 s. The centre floor rises from −0.855 to −0.611 m.
  The tangent gap jumps from −0.857 to −5.484 m as the local slope
  changes. The low-cap clearance changes from −0.348 to −0.428 m.
* All 384 separating-only attempts leave position and velocity identical
  across `solve_from`, with zero ground impulse. The saved coast option
  stays unchanged across `Debris::contact`. It is empty here, so a
  populated coast still needs its own regression. The final change to
  touching follows a real pair impulse on the preceding advance.
  The evidence isolates a missed **material–ground** crossing and
  a later discontinuous projection. It does not demonstrate a missed
  free-flight tank–tank sweep.

## Corrected dry craters and the second speed

[All 724 ordinary requests](results/ticks.csv) use zero-based indices.
Each cell below is maximum interbody support depth at post-cut or
published samples, then depth at publication, in metres.

| Tick | Stock 500 m/s | Dry 500 m/s |
|---:|---:|---:|
| 31 | 0.023140 / 0.000050 | 0.301429 / 0.000050 |
| 32 | 4.421739 / 1.247060 | 0.447623 / 0.091462 |
| 33 | 1.185332 / 0.000050 | 0.057781 / 0 |
| 34 | 0.895478 / 0 | 0.734228 / 0.622715 |
| 35 | 0.000000192 / 0 | 1.028147 / 0 |

Stock tick 34 involves 10/11 with a 0.928 m ground projection on 10.
The corrected run has a different history. At tick 32, translating 10
by 0.774286 m takes 10/11 from ≥85.33 mm clear to ≥447.33 mm deep.
The solve row is opening at 62.422 m/s with no push.

At dry ticks 34 and 35 the **entire solid** of 11 is conservatively
clear of either bed by ≥0.771 and ≥1.538 m when translated. Independent
depth against fore section 29/0 increases from 0.01236 to 0.73423 m
and from 0.41429 to 1.02815 m, respectively. Both instants solve
only 11/19 among the involved bodies, with zero push. The next
11/29 rows are opening at 6.07 and 14.21 m/s with zero push.
This exposes uncorrected overlap without establishing a lost closing
impulse. The pair clears by ≥5.36 mm at publication 35, then ≥470 mm
and ≥1.159 m at 36 and 37.

The dry run's largest post-cut reading is **1.464404 m** at 0.947541661 s
on tick 56, S-II 27/0 against fore S-IC 29/0. It was already 1.302114 m
deep at the previous cut and reaches 1.558049 m before resolution.
There is a direct solve at 32.143 m/s and 235,235 N s, with no large
ground shift at the final instant. Depths at publications 56–58 are
0.776179, 0.326483 and 0.849250 m. First samples after 1/60 and 2/60 s
are 0.557954 and 0.002022 m. The later increase matters. Publication
60 is clear. The origin of this sustained overlap remains open.

At **250 m/s**, both sources stay within 51 µm throughout the sampled
post-cut and published states of ticks 31–35. They both exceed 300 mm
within the opening tick. The large initial overlap is inherited from
the crushed S-IC and F-1 attachment. The seated instances 15/16 start
with only 4.739 µm overlap. The attached engine already has damage 100
and the joint has failed before the cut that creates the pair. Independent
depth changes by less than 0.1 µm across that cut.

| Source | m/s | Before and after cut (m) | Tick 0 peak (m) | Publication 0 (m) |
|---|---:|---:|---:|---:|
| Stock | 500 | 0.499777 | 0.501067 | 0.024526 |
| Stock | 250 | 0.526762 | 0.527525 | 0.070603 |
| Dry | 500 | 0.524316 | 0.563808 | 0.001650 |
| Dry | 250 | 0.568578 | 0.619411 | 0.306754 |

These opening failures remain separate from the later ground jumps.

## How to replay the evidence

The quick check needs only Python 3.11+ and this folder. Run from the
repository root, with assertions enabled.

```sh
r=benchmarks/encounters/impact-depth
python3 -B "$r/test_hull.py"
python3 -B "$r/reduce.py" "$r/results"
```

The second command reads the committed gzip JSON and rebuilds the
geometry, motion and bed tables in memory. It checks the event, topology,
coast and mass assertions and compares the CSV bytes. The original run
used Python on arm64 macOS. Last-bit trigonometric differences elsewhere
can affect the byte check.

* `samples` saves original rows and exact clock fields. `accepted` is
  after swapping in a successful trial. `direct` is before support
  expansion, `carried` before completing the island, `solve` before
  transmitting the impulse, `wear` afterwards and `settled` after
  separation. `uncut` and `cut` straddle piece cuts. `publish` is after
  the request. Contact rows include other contacts involving either
  owner at the same instant. Use prepared `solve` rows for closing speed
  and push. `rigid_closing` uses only centre velocity and spin at the
  static support arms. It omits internal and actuator motion.
* Each `free` comparison undoes only the **last** recorded translation
  at that time, using the observed pre-projection centre and the
  unchanged basis and mass reference. The comparison isolates that
  one displacement. Motion deltas are in metres from the preceding
  row of the group. The relative centre and axis of B are expressed in
  A's two transverse directions and axial direction as built in
  [hull.py](hull.py). No game support direction enters the bound.
* The independent test inscribes 256-sided polygons at both ends of
  each circular solid, keeps the exact boxes and checks all face and
  edge-cross axes in both directions, including containment. Positive
  inner depth lower-bounds translation to separate the original solids.
  The refined plane uses full analytic disk or box extrema. Negative
  plane depth proves at least that magnitude of projected clearance.
  Negative inner readings alone give no metric bound. These are
  floating-point estimates of collision envelopes, with no claim about
  rendered skin thickness or the entire swept path.
* `bed.before.ground` rows 303 and 304 in the JSON bracket the crossing,
  383 and 384 bracket projection. `bed.after.ground` rows 0 and 1 are
  the dry cases. Select `shapes[row["com"]]` for the matching dent and
  rotate its axis into that substep's right/nose frame. The terrain
  field `journal` is the hex-encoded original TER7 from
  `Debris::step_piece` **before** selecting the high-energy view.
  Observations are carried on each cloned hull and discarded with its
  rejected trials. The ground log filters to gaps below −1 mm or
  position shifts above 1 mm. Earlier unrelated intervals and crossings
  between sampled poses remain outside the bracket.
* For direct comparison with `20-rest-pair`, use the original arm in
  `before + arm`. These vectors are Earth inertial. The launch frame is
  `carry(-time)` minus Y times 6,371,008.4 m, with X east and −Z north.
  Subtract surface velocity before rotating velocity. Rotate the
  normalized position onto the fixed reference sphere for bed samples.
  `tangent` measures the recorded arm relative to the translated sphere,
  `direct_pole` and `pole_gap` measure that arm on full edits and substrate.
  `direct_rim` and `clearance` evaluate the other low cap. `tracked_*`
  holds one material arm fixed across the crossing. The late dry study
  uses the common clock and a low-energy selector. These early
  observations use ordinary requests and the high-energy selector.
* [bed.py](bed.py) evaluates full bowl and skid relief from each retained
  pre-selection journal, matching its bowl sequence against the archived
  immutable bowls. Other logged steps use that prefix and conservative
  stroke reaches. The direct ground ring differs from the reconstructed
  circular pole by 3.815 µm. The observed arm is authoritative there.
  The cap search starts with 64 angular samples and refines locally
  with 20 halvings. A separate Rust check samples 9 × 64 wall points
  when touching at depth over 0.1 m. These searches can miss lower
  points. The whole-solid clearance test instead subdivides enclosing
  boxes, rejects exterior volume and uses projected altitude against
  a sum of maximum possible rim rises, including a possible 80 mm
  skid lip. It ignores all excavation. Its bounds apply only at the
  checked instants on the flat launch apron.

### Rebuild and compare raw records

The private builds require the archived commits, the original worker
content at `9dc18878`, and the sibling read-only
`wt-90e808c5-73e/dist/20-crater-coast` inputs from `565f9873`.
Use fresh output names. Each build exports the pinned observer under
the shared lock and deletes its private source archive on exit.
Never time an observer.

```sh
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
r=benchmarks/encounters/impact-depth
d=dist/21-impact-depth
python3 -B "$r/record.py" build before replay-stock
python3 -B "$r/record.py" run before replay-stock
python3 -B "$r/record.py" build after replay-dry
python3 -B "$r/record.py" run after replay-dry
python3 -B "$r/reduce.py" "$d/replay-stock" "$d/replay-dry" "$d/replay"
```

The original pins and raw files are in `dist/21-impact-depth/{stock3,dry3}`
in `wt-ad1cbea9-ac1`. The [control hashes](results/controls.csv) cover
the local pins and uncompressed streams. Build paths can change binary
hashes. Early sandbox and compiler-wrapper setup failures are retained
in the local logs. The successful builds use the shared Cargo directory,
a private home and scratch directory, and no compiler wrapper.

Each run uses the existing parked setup and digest. After seating, call
`step(1/60)` 181 times and keep any shortened return. All 1,448 request
markers match the pinned source-specific controls byte for byte, including
serialized-state hashes, starts, events and counts. All nine observation
streams match across one and four workers. No limit, reversal or
mismatched body clock was accepted. The comparison uses state hashes.
Full save files were not compared. The two sources follow different clocks.

Every cut and publication is screened for near interbody solids. The
detailed windows are ticks 0–2, 22–23, 30–37 and 52–62. Only those
windows have all intermediate phases. [ticks.csv](results/ticks.csv)
reports the post-cut and publication screen, excluding intermediate
pre-correction depths. Its pair column is A, solid, B, solid.

## Bounded follow-up for 21-impact-shift

1. Reuse these stored substeps, plus the late dry 10/11 case at
   44.683333333 s from `20-rest-pair`. Require simultaneous checks
   of both cap ends against the same edited surface used for that
   substep. Detect the descending stock rim even while the tangent
   pole separates. Reject a shift into empty space on both early dry
   poses. Keep genuinely separating, clear grazes exactly unchanged,
   including a separate case with populated coast.
2. Test a guarded material check on long damaged pieces near relief.
   Bound spatial and temporal refinement and count the extra queries.
   If the sweep cannot certify a step, expose that failure. Recheck
   ground and neighbouring solids together after any pose correction.
   Check potential and impulse work as well as depth. A smaller cap
   alone can leave the low rim buried.
3. Replay both parked speeds on the ordinary and common clocks with
   one and four workers. Keep the initial attachment overlap and
   late 27/29 case visible as separate failures. Record the worst
   accepted state, first two subsequent ticks, re-entry, starts, cuts,
   remaining fuel and any progress limit. Target 100 mm with a 300 mm
   brief fast-impact ceiling and recovery by two ticks. Preserve strict
   slow contacts, the small high-speed encounters, lunar impacts and
   mission replays. Compare uninstrumented performance separately only
   in an authorized isolated run. No activation follows from this study.

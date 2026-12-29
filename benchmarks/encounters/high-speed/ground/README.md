# 23-fast-ground · native Flight strikes

Based on `4d371a116782c2a6d87f27c48b97ba2ba857f063`. This is an untimed
regression and measurement of the existing solver. All setups use the
[stock capsule and dry tank](../../../../src/ground/fast_ground.rs)
(`KSP7 0 AaBa`, 800 + 250 kg), ignition with zero throttle, inertial zero
spin, SAS off, no initial terrain edits and ordinary 1× `Run::tick` calls.
The fixtures move the starting craft to a survey site. There is no
synthetic floor, forced contact, repair, object deletion or change to the
game loop.

## Reproduce

From the repository root with the stock locked dependencies available
locally, choose a fresh output directory. Keep the plain and copied
builds within this run sequential.

```sh
P=benchmarks/encounters/high-speed/ground
OUT=target/fast-ground/verify1
python3 -B "$P/run.py" --out "$OUT"
python3 -B "$P/summarize.py" "$OUT"
diff -ru "$P/reports" "$OUT/reports"
```

[run.py](run.py) builds the library tests with one Cargo job, no default
features, frozen/offline, no incremental or debug information and test
opt-level 0. Each case runs in its own process with a 45 s external limit.
Use `--case normal` for a single reproduction, omitting the whole-suite
summary. To run just the uninstrumented regression without saving any
checkpoints, use a fresh target or rebuild the unmodified source.

```sh
CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= \
  CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_PROFILE_TEST_DEBUG=0 \
  CARGO_TARGET_DIR="$PWD/target/fast-ground-build" \
  cargo test --frozen --offline --no-default-features --lib \
  flight::ground::fast_ground::fast_ground -- --exact --nocapture
```

`plain/` holds complete serialized Flight publications and the tick
counters. The driver copies source into a fresh disposable `source/`
and adds [an observer](capture.rs) only there. It stores samples in
non-serialized trial state, so a rejected advance discards its samples
and the accepted body carries its own journal. It drains the live pilot
and surviving fragments after a normal tick. The script requires
`observed/` to match every plain tick byte for byte including the CSV
of work and stop flags. Never time this copy. The substitutions fail
if their source anchors are ambiguous or missing.

## Reading the records

All measurements use SI. The epoch is launch at time zero. `frame.csv`
places the fixed origin at the initial survey point in primary-relative
inertial axes. Each `path.csv` row is a posed finite taper at `end_s`.
Its centre velocity is relative to rotating ground there, including
spin and the part's frame velocity. The axis points from the base radius
to the top radius. The two capsule solids share source 1 and the tank
is source 2. Their kinds are unique in this fixture. `part` includes
Whole, Fore or Aft. Count mass once per (owner, part), even for two
solids. Owner 0 is the pilot, 1 the sole released vehicle. The observer
checks no other kinds occur and the summary verifies 1050 kg at each
common epoch and complete external pair enumeration.

* `scope=body` records each call to the ground solver before response
  (`motion` or `arrival`). An arrival uses the pilot's last-touch stamp
  or a fragment's change of velocity in contact. `response` is the
  corresponding pose at the same time. The method does not identify a
  fragment contact that leaves velocity exactly unchanged.
* `scope=world` records common states at release, accepted advances, both
  sides of deferred cuts, external solves (`pair-in/out`), terrain changes
  (`accepted` then `edit`) and published `tick`. Same-time states matter.
  `pairs.csv` checks every combination of different owners with
  `encounter::support` and a separating-plane bound. Bonded interfaces
  become eligible only on release. No pair means blank, not zero.
* `events.csv` includes the start, actual end and contact speed at the
  closest witness. Closing is positive inward. [All arrival
  rows](reports/contacts.csv) include the part, atmosphere density and
  contemporaneous terrain revision. [Native ticks](reports/ticks.csv)
  preserve early interruptions, status, actual time, mass and encounter
  work. [Frames](reports/frames.csv) and [transfers](reports/transfers.csv)
  identify sites and material across ownership changes.
* The solver uses a [translated sphere](../../../../src/contact.rs)
  matching the local height and normal under each body. For each posed
  taper, `gap_m` is the signed distance to that sphere, `depth_m` its
  negative part, `s` the nearest craft point, `g` the patch point, `n`
  the outward normal and `g − n × body_radius_m` the patch centre.
  `hull_gap_m` also records the production hull query at natural samples.
  The independently placed taper and hull profile can differ by fractions
  of a micrometre. No changes to engine slop or contact acceptance.
* `terrain_gap_m` samples signed **radial** distance from craft material
  to actual terrain at that direction, epoch and revision. `rx,ry,rz`
  identifies the lowest sampled point by this measure. `natural_gap_m`
  repeats against pristine ground, which may already have been removed.
  Always test the patch witness. Within 6 m of either bed add cap centres
  and 32 sites per rim. Within 0.5 m of the current bed use 128 per rim
  plus 32 samples each on two half-radius circles and three intermediate
  wall rings. These are sampled minima, not bounds on the whole surface.

## Impact clock and recovery

The first `arrival` is the accepted response epoch. The geometric reference
T is the upper end of a separate zero-gap bracket on the local patch.
`free-lo/hi` (`scope=free`) record the actual posed candidates. On the
Moon propagate the release state with Kepler motion, retaining the
unpowered, unspun approach geometry. Refresh the rotating height and
normal at every query. On Earth air loads and pre-impact breakup prevent
this reconstruction. Continue the incoming pose locally using measured
translation, spin and frame rates for ±100 ns. That is an estimate,
with no independent full aerodynamic trajectory. Bisect the local
crossing to a bracket narrower than 10 ps. This precision describes
root finding on the model only. All response offsets are below 1 µs
and below 1 mm at the measured speed. Largest absolute offset on a fast
case is 22.13 ns (0.177 mm) on intact Earth. The reference does not
exclude an earlier crossing outside the bracket.

[Recovery](reports/recovery.csv) records requests at T + 1…4/120 s.
The primary trajectory always advances by normal control ticks, even
when a crash interrupts the request. For each target take the preceding
and following common epochs and check all natural samples in that
closed interval. Pair depths are measured only at simultaneous world
states. A separate clone of the preceding
publication calls `step_to` once per target. These `target` rows are
**diagnostics** with both requested and achieved time. They never feed
the primary trajectory or the natural peaks. The checks fail on
unreached targets, stalled clocks, missing mass, missing external pairs
or an unresolved publication count.

## Observed baseline

[Summary](reports/summary.csv) and [extreme samples](reports/peaks.csv)
cover the whole run, including events after two ticks. Depths below
are in mm. The release velocities are relative to rotating ground and
the speeds in the table are measured at first contact.

| Case | T (ms) | Speed / closing (m/s) | Patch | Edited or original bed | External | Internal steps |
|---|---:|---:|---:|---:|---:|---:|
| Moon normal | 0.992842 | 8000.001 / 7999.650 | 12.175 | 210.796 | 0 | 3,727 |
| Moon oblique | 1.050145 | 8000.002 / 4751.521 | 130.473 | 129.382 | 0 | 46,983 |
| Moon ridge | 20.676036 | 8000.015 / 2417.368 | 0.004 | 46.978 | 0 | 20,087 |
| Moon clear | — | — | 0 | 0 | — | 45 |
| Moon slow | 2.001997 | 0.503 / 0.503 | 0.063 | 0.528 | — | 10 |
| Moon landing | 1.993839 | 0.503 / 0.503 | 0.061 | 0.875 | — | 20 |
| Earth breakup | 1.008751 | 7964.749 / 7964.749 | 0 | 0.071 | 68.895 | 17 |
| Earth intact | 0.007525 | 7999.740 / 7999.740 | 0.177 | 0.233 | — | 12 |

Internal steps count accepted pilot and debris ground evaluations,
including motion without contact. Common world snapshots can repeat at
one time. Four natural ticks include 352/205/119 encounter trials for
normal/oblique/ridge respectively. These are work counts only.

**Two different 100 mm misses.** The lunar survey ray is +Y on a
roughly 26° slope. Start normal at an 8 m patch gap. The tank tears
into two 125 kg pieces and the fore half remains with the pilot. At
6.334051 ms on revision 3 the incoming fore half is 0.041 mm into the
patch while a rim sample is 210.796 mm below actual edited terrain.
After response, refitting leaves 12.175 mm patch depth. The aft half
later hits again at 38.326584 ms. Traversing the original, now missing
bed by 2.864 m is a separate measurement.

Start oblique near 4.8 m with 4800 m/s normal and 6400 m/s tangential
speed. The detached tank impacts at 2.244383 ms. In the [same-position
comparison](reports/crater.csv), its crater changes capsule clearance
from +143.330 to −119.294 mm at identical time, pose and dimensions.
After 3.213 µs of motion the capsule is 130.473 mm into the patch. A
shorter flight step alone cannot prevent the first 119 mm. The two
specific follow-up checks are occupied volume during a terrain edit
and footprint error across a steep crater. A global contact margin
would obscure these separate errors.

**Ridge and clear.** At about 50 m, 20 m/s inward and 7999.975 m/s
along the initial slope, the first tick clears and the next hits a
ridge. For the negative control start 650 m along the initial normal
and approach at 8000 m/s. Over 50 ms, 500 midpoint cells bound the
moving lunar surface. With initial radius r, bound speed by initial
speed plus 4μΔt/r² over the entire run and check travel stays below r/2.
Add half a cell of travel to a 3.314401 m sphere enclosing the craft.
At each midpoint subtract this reach and the relief envelope of
50 m/m over the subtended arc plus lunar rotation from the measured
radial gap. The minimum lower bound was **+57.644697 m**. Every tick
retained the same free coast, with no response or excavation.

**Slow controls.** From 1 mm at 0.5 m/s the matched slope allows a
slide. On the gentler site the same vehicle landed on tick 9 at 0.15 s
and stayed landed through 2 s. Both retained mass and produced zero
edits. Both stayed inside the 0.18 mm patch skin. The sampled bed
reached 0.875 mm under the landing footprint, including about 0.814 mm
at the shortened two-tick target. The two surface definitions differ
even before excavation. The low-speed collision tolerance is unchanged.

**Earth.** At unpaved soil, 111.892 m above sea level, the 8 m start
separates in atmosphere at 1.002159 ms. The 250 kg tank is still
52.506 mm above the patch. At birth its overlap with the capsule is
68.893 mm. Only the tank strikes terrain during the observation, at
7964.749 m/s in air of density 1.212 kg/m³. The coincident pair solve
reduces 68.895 mm to 0.0499996 mm. Starting just 8 mm above the patch
instead retains the assembly. The first frame deformation increases
the gap before the strike. Both cases excavate once.

### Limits on recovery claims

| Fast case | Minimum patch gap near T + 1/60 (m) | Minimum patch / sampled bed near T + 2/60 (m) | Natural common epochs around T + 2/60 (ms) |
|---|---:|---:|---:|
| Normal | 1.188 | 0.613 / 0.711 | 34.3182–34.3750 |
| Oblique | 5.560 | 20.305 / 20.997 | 31.6805–35.5809 |
| Ridge | 3.489 | 5.823 / 5.830 | 51.5251–57.7046 |
| Earth breakup | 1.219 | 1.460 / 1.433 | 34.3421–42.6754 |
| Earth intact | 1.691 | 1.772 / 1.757 | 33.3333–50.0000 |

No sampled fast depth exceeded 300 mm. All fast cases were clear at
the samples bracketing both deadlines, including eligible external
pairs. All 28 shortened requests reached their targets. Those five
fast cases also had zero residual depth there. Recovery means loss of
overlap, not a stationary vehicle. Body samples can be asynchronous,
and the measurements do not bound every intermediate pose, instant
of structural change or point on the terrain. The continuous 300 mm
ceiling and exact natural-time residual remain unproved. The only
whole-interval clearance claim is the independent clear approach.

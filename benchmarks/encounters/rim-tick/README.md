# First rim contact during an uninterrupted flight tick

**20-rim-tick · Offline only.** Stock let the two tanks overlap by
**10.198 mm** before correcting their positions in one ordinary tick.
The isolated trial delivered a single impulse at **160.017413478 µs**
after the start, kept the finite overlap below **0.031 µm** for two
ticks and published clear poses. It took more work. The reverse offset
still has no certified contact, and the late velocity reflection check
still fails. No change to gameplay, orbital motion, models or recordings.

## Stock first

Replayed [20-rim-arrival](../rim-arrival/README.md) at `34a1c73f`.
The test archive uses `f34db77ec63fcea617abd1d968f1c1e148b600e1`,
identical game inputs to that report. The harness advances one real
formation tick with SAS off, then places two separate `KSP7 0 Ba`
tanks at the resulting nonzero epoch. Both have the same translational
velocity. Either has transverse spin ±1 rad/s. Placement and spin are
synthetic. The clock, propagation, collision solver and publication
are the ordinary 1× `Run::tick` path. Calls run from 1/60 to 2/60
and 3/60 s with **no imposed cut**. The third-body case adds another
identical tank.

The initial stock invocation ran 32 histories at both worker settings.
All four owners/sign combinations per row below failed the 120 µm
pre-correction limit. Only then did [capture.sh](capture.sh) enable
those three routes. Each stock cast had the whole first tick and
returned its endpoint. The four centred and flush negative-spin cases
pushed there before publication. The other eight first pushed at that
same simulation time at the start of tick two. All 12 first publications
measured 49.999999943 µm, hiding the approach. Angular momentum changed
by up to 1.50444 kg·m²/s during stock pose correction alone.

| Initial geometry | Stock finite lower at first commit | Trial delay | Normal impulse | Loss |
|---|---:|---:|---:|---:|
| 100 µm, centred | 10.198131929 mm | 160.017413478 µs | 326.422770 N·s | 196.793309 J |
| Receiver 250 µm toward rim | 10.198131929 mm | 160.017413478 µs | 326.471305 N·s | 196.811409 J |
| Flush and coaxial | 10.298131929 mm | 0 | 326.423993 N·s | 196.805821 J |

## What was accepted

[observe.py](observe.py) preserves the complete first sweep, including
all its candidate casts and ordinary work. [trial.rs](trial.rs) consults
that result once. Only a fresh free pair of intact, unpowered single
cylinders can qualify. It rejects additional participants, prior support,
active deformation, ground, warp and nonuniform motion. The selector
returns the existing stock decision on any veto, without retrying
or touching the original candidate list. Assertions in the harness
check the fixture and exports. The decision uses fallible checks.

- Search only `min(dt, 1 ms)` on the full trial. The extra uniform cast
  with ordinary `TOL` seeds 159.994582251 µs with **14.266 nm of real
  clearance**. It cannot authorize contact. The signed
  [plane test](../rim-arrival/README.md#how-the-private-experiment-works)
  uses live starting velocity for the short search. Its lower closing
  bound exceeds 0.622 m/s. Two Newton evaluations and a ±1 ps bracket
  enclose the independent 160.017412472501 µs crossing, including initial
  placement rounding and 10⁻⁵ m/s² of relative tidal acceleration.
- The prior sign and the upper endpoint must prove a crossing earlier
  than the stock result. The mover's rim lands 136.023 or 386.022 µm
  inside the receiver, well beyond motion over 2 ps. An exactly flush
  start requires coincident disks, a zero-time hit and a material point
  closing at the rim. No positive clearance uses that branch.
- For a positive arrival, advance a private copy once to the verified
  upper endpoint. Rebuild the actual features, slots, arms, normal and
  surface speed, check topology and prior loads, and require nonnegative
  depth below 10 pm. The largest measured depth was 0.625 pm. Only
  then can this copy and its single row enter the ordinary solve. Flush
  rechecks in place and never advances a prefix. No 1 ms step is taken.
- All 12 delivered one push, one loss and one collision start in tick
  one. The first absolute times were 0.016826684080144573 s for
  clearance and 1/60 s for flush. All later casts cleared. There was
  no retry or angular correction. The measured 0.45 friction component
  opposed sliding. Residual normal speed stayed below 1.92 × 10⁻¹² m/s
  in magnitude. Net momentum, per-body transfer, angular momentum and
  kinetic loss agreed within 2.85 × 10⁻¹⁴ N·s, 7.26 × 10⁻¹⁰ N·s,
  2.28 × 10⁻¹³ kg·m²/s and 4.09 × 10⁻¹⁰ J respectively.

## Bounds and strict checks

[check.py](check.py) checks the 48 selected free arcs before correction
with [both support planes](../rim-extreme/check.py), reconstructed
from each pose's momentum and tensor. The relative chord and exact
symmetric axis turns use spacing at most 100 µs. The support enclosure
adds `16 step²/8 + 10⁻⁵ duration²/8 + 10⁻⁸` metres for curvature,
relative acceleration and rounding. The finite depth on an arc is
bounded by the **smaller** of its two independent plane upper bounds.
Either cap can supply a separating plane. The worst finite upper was
0.030268 µm. The larger individual bound reached 129.187 µm. At the
second publication in that case one infinite plane showed 129.156 µm
of excess while the opposite plane separated the tanks by 106.027 µm.
Both published finite upper bounds were zero in every selected history.

The endpoints are checked at their recorded epochs, including the
last tick's one-ulp subtraction difference. In the stock incoming case
only, a rebuilt tank has a tiny Ixy of magnitude 3.878 × 10⁻³³ kg·m².
The check verifies pure Z momentum, zero Ixz and Iyz and the Z moment
before using the planar turn. The axial control's initial spin rounds
one ulp above 1 rad/s in magnitude.

**Six sign comparisons still exceed the earlier 10⁻¹¹ m/s screen** by
tick two. The mirrored contact impulses match exactly, the immediate
per-body Y jumps agree within 1.4 × 10⁻¹⁷ m/s, and the relative jump
within 2.78 × 10⁻¹⁷ m/s. The two spin signs keep the same Earth orbit,
so reflecting only their local Y displacements does not reflect their
gravity field. [mirror.py](mirror.py) independently integrates Cartesian
inverse-square motion with 42-digit RK4 from the 180 km formation
orbit, recorded relative placement and starting velocities. It inserts
only the measured impulse at the recorded hit and never fits the end
state. Four versus eight steps per interval change predicted relative
Y velocity by less than 10⁻²⁰ m/s.

| Centred Y velocity reflection residual | Recorded | Independent coast |
|---|---:|---:|
| Immediately after solve | 4.6380 × 10⁻¹⁴ | 4.6447 × 10⁻¹⁴ |
| Tick one | 7.21756 × 10⁻¹² | 7.21767 × 10⁻¹² |
| Tick two | 1.92594 × 10⁻¹¹ | 1.92596 × 10⁻¹¹ |

The difference from prediction stays below 2.84 × 10⁻¹⁶ m/s for
both owners and all three geometries. The original screen is unchanged.

## Vetoes and competition

All **32** rejected comparisons preserved the serialized run and
ordered start array byte for byte at both publications. The reducer
also compares the complete interleaved history, excluding only the
extra private decision record and parity flags. Event reconstruction
groups rows **within each solve**, since multiple solves can share
an epoch. It checks event order, IDs, parts, time, closing speed, impulse
and loss. The streams retain the reported positions as well.

- On the centred gap, each of four poses forced a late veto after
  revalidation, an invalid seed time, and a changed collision history
  in the private prefix. All 12 preserved stock, including its failure.
- With the receiver 250 µm away from the rim, the projected point
  misses by 113.977 µm. All four reject before advancing. Stock still
  reaches 10.198 mm before correction. No other face was tried.
- Both spin signs with the forward tank rotating had a real aft tank
  approach the pilot at 1 m/s across 50 µm. The ordinary sweep found
  0–2 at +49.999999 µs. The private route rejected all three-body
  work. Stock then started 0–1 and 0–2 in that order at +111.115330 µs.
  Repeated stock support impulses are retained. The two adjacent
  finite bounds stayed below 17.278 and 10.001 µm respectively.
  The outer two tanks stayed more than 3 m apart. All three momentum
  transfers and kinetic losses were checked per solve, including the
  two at one epoch. Maximum kinetic residual was 1.73 × 10⁻⁹ J.
- Axial spin, stationary and +1 m/s opening stayed clear. The −0.05 m/s
  incoming control still pushes immediately. With pilot spin, stock
  still has one retry and a second 0.226481 J loss 1 µs into tick two.
  All four incoming controls retain strict first-publication excess
  of 2.95 × 10⁻¹⁴ m or less. With debris spin the second publication
  is high by 1.633 × 10⁻¹² m. No control failure was rounded into a pass.

## Work over two ticks

Counts include the full preceding sweep, static checks and ordinary
continuation. A prefix is an additional private forward evaluation,
tracked separately from the game's motion trial count, even if vetoed.

| Route | Charged casts | Game trials | Private prefixes | Scalar evaluations | Rechecks |
|---|---:|---:|---:|---:|---:|
| Centred or flush stock, negative spin | 2 | 2 | 0 | 0 | 0 |
| Centred or flush stock, positive spin | 4 | 3 | 0 | 0 | 0 |
| Toward stock | 4 | 3 | 0 | 0 | 0 |
| Centred or toward accepted | 7 | 5 | 1 | 5 | 1 |
| Flush accepted | 4 | 3 | 0 | 1 | 1 |
| Late veto or changed history | stock + 1 | stock | 1 | 5 | 1 |
| Invalid seed | stock + 1 | stock | 0 | 1 | 0 |
| Reverse | 3 | 2 | 0 | 5 | 0 |
| Third, either arm | 22 | 7 | 0 | 0 | 0 |

The extra precise cast is charged outside game counters so rejected
state bytes remain comparable. The successful gap path uses five
ordinary casts on tick one, one on tick two and the extra precise
seed. The ordinary post-impact spans end at +1.548906, +7.104462
and +16.666667 ms. All other controls pay stock counts alone.
[work.csv.gz](results/work.csv.gz) preserves every encounter counter
per tick, including limits, retries, release, trials, casts and the
catch-up stop flag. [proof.csv.gz](results/proof.csv.gz) records all
private charges. [casts.csv.gz](results/casts.csv.gz) records candidate
outcomes and excludes ordinary static queries. The
[summary](results/summary.csv) totals charges for all 76 histories.
These are work counts only. No performance or release claim follows.

## Reproduce

From the checkout root, Python 3.10 or newer, assertions enabled.

```sh
b=benchmarks/encounters/rim-tick
python3 -B benchmarks/encounters/rim-arrival/check.py
python3 -B "$b/test_check.py"
python3 -B "$b/check.py"
python3 -B "$b/mirror.py"
```

The seven compressed CSVs preserve the full export. The event header
uses `speed` twice. The loader names the second field `closing`.
At worker requests 1 and 4 every byte matched across exports. Within
each history the harness also compared uninterrupted records with
pause/resume and KSS round trips at each tick boundary. The two
paused histories agreed in serialized bytes at both publications.

To regenerate on the project Mac use `34a1c73f` with this directory
added and an unused `dist/20-rim-tick`. The scripts reuse the earlier
harness templates. They require the original game content and the
shared target. Coordinate the single locked build first.

```sh
b=benchmarks/encounters/rim-tick
d=dist/20-rim-tick
bash "$b/prepare.sh"
bash "$d/build.sh"
bash "$b/capture.sh"
python3 -B "$b/check.py" --raw "$d"
```

The retained observer SHA-256 is
`8ab08a76089b23aa415995144bdb31e7d289edda8a49e7dc52dbcf8543556bf7`.
Six existing contact tests passed at each worker setting. The retained
stock-only screen matches the stock subset of the final exports exactly.

**Source scope.** Compared `f34db77e` with `ef21a49a`. The Tank catalogue
stanza, `src/pilot.rs` and `src/encounter.rs` match. The intercraft
difference adds an air-start exclusion to grounded rest. The swing
diff changes a gear test. Flight, debris, structure, contact geometry,
rotation and snapshots also changed upstream. The results establish
the older isolated case only. They do not verify the newer build.

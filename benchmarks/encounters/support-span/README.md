# Accelerating face contacts can exceed both depth limits

**20-support-span** · Offline diagnostic for [20](../../../tracker/20.md),
[21](../../../tracker/21.md) and [23](../../../tracker/23.md). Stock model 457,
`e2bc690b`. The contact files checked by [build.sh](build.sh) are identical at
`525f8ccf` and `c522446d`. Ground code and other parts of those trees differ.
No game code, tolerance, recording, clock or orbital change.

**A positive endpoint hit can commit deep overlap before resolution.**
In two isolated powered pairs, both the loaded and sliding paths ran to
5.843 ms. The support band was already crossed by 3.318 ms. The later
correction explains why the published pose looks much shallower.

## Powered controls

[The test](span.rs) uses Earth orbit, formation mode, SAS off and the
stock designs `KSP7 0 BaDa` or `KSP7 0 Ga` facing `KSP7 0 ~FF03a`. After
one warm-up control tick at full throttle, place the target just flush
along +X and set its velocity relative to the pilot. Only this initial
placement and speed are prescribed. `Flight::step_to` then supplies the
force integration, pair discovery, prior load, trial, acceptance and
response. Neither body receives a ground correction. The first alignment
dot is 1. Positive normal speed means opening.

| Pilot | Initial m/s | First positive sweep | Opening at start → end (m/s) | 50 µm (ms) | 120 µm (ms) | Committed depth (µm) |
|---|---:|---|---:|---:|---:|---:|
| BaDa | 0 | curved slide | 0 → −0.127500 | 2.140748 | 3.316431 | 372.489 |
| BaDa | −0.05 | aligned loaded | +2.73e−12 → −0.127509 | 2.142003 | 3.317686 | 372.329 |
| Ga | 0 | curved slide | 0 → −0.229223 | 1.596610 | 2.473451 | 669.662 |
| Ga | −0.05 | aligned loaded | 0 → −0.229223 | 1.596610 | 2.473451 | 669.662 |

At −0.05 m/s an immediate impact solves first, leaving a genuine load at
essentially zero relative speed. No further solve or retry occurs before
either crossing. At zero there is no earlier impulse at all. The table uses
the actual point velocities and [cast crossing times](results/crossings.csv).
The latter come from the axial cubic of the selected `Pair::at`, with
separate chord, drift and burn terms and zero quartic. Each of 65 direct
[shape queries](results/path.csv.gz) per curve matches that gap within
4.36e−16 m. The recorded point velocity can differ from the slope of the
interpolated gap, particularly after a load. These times describe the
solver's path within this trial. A fresh shorter integration can differ.

The [acceptance observer](observe.py) reads the committed solids before
`Workspace::resolve`, after it and after `step_to` returns. It repeats
`encounter::support` across the solids. The deepest row and fresh query
agree within 1.47e−14 m at acceptance. [Raw steps](results/live.csv.gz)
also record an X extent gap, which can differ as a body turns. The row
depth remains the original contact record after a solve. Use
`static_depth` for the new pose. Only solver rows carry workspace load
and contact information. Start and publish observations use an empty
workspace. All targets were reached without a limit stop.

[Independent runs with 1, 2, 4 or 8 calls over the same duration](results/powered.csv)
give these peak depths at committed boundaries before resolution, in µm.
Each range covers the two initial speeds. Later calls start from the last
resolved pose and renew contact by sliding. In Ga's loaded 4 and 8 call
cases the first positive sweep uses uniform slide.

| Pilot | One | Two | Four | Eight |
|---|---:|---:|---:|---:|
| BaDa | 372.329–372.489 | 142.911–142.975 | 73.265–73.267 | 46.536–46.538 |
| Ga | 669.662 | 217.422 | 91.856 | 60.464 |

Of 60 positive advances, **30 exceed 50 µm and 10 exceed 120 µm**.
After correction 18 publications still exceed 50 µm, by at most
3.20e−14 m. These strict comparisons include roundoff. Subdivision
reduces the peaks here but does not establish a safe fixed step.

## Exact cap controls

Use unspun flush caps. Measure signed gap along the actual normal from
the first argument to the second. Negative gap means penetration.
Set `T = 0.005843 s`, `u = t/T` and depth `D` to 20 or 200 µm.

* For `g = −D u²`, chord velocity is `−D/T`, drift is `+D/T` and
  `g' = −2D u/T`. The first time at depth `L ≤ D` is `T sqrt(L/D)`.
* For `g = −16D u²(1−u)²`, supply only the quartic `−16D/T`.
  `g' = −32D u(1−u)(1−2u)/T`. Peak depth is at half time and the
  first crossing is `T (1−sqrt(1−sqrt(L/D)))/2`.

| Curve | Peak (µm) | 50 µm (ms) | 120 µm (ms) | Direct full cast | Enclosing sweep |
|---|---:|---:|---:|---|---|
| quad20 | 20 | — | — | endpoint | uniform slide, endpoint |
| quad200 | 200 | 2.921500 | 4.525968 | endpoint | curved slide or loaded, endpoint |
| return20 | 20 | — | — | clear | constant path, clear |
| return200 | 200 | 0.855688 | 1.534469 | clear | constant path, clear |

The [512 direct casts](results/pair.csv.gz) cover 32 spans in both orders,
with and without a prior normal, at four horizons. The four primary curves
are each tested whole, by halves and by quarters. Each piece uses the
original curve's boundary positions and velocities. No impulse connects
these analytic subspans. The remaining four controls are described below.
The measured normal flips on reversal, the signed opening and decisions
agree, and 65 gap samples per span agree with the prescribed path within
4.45e−16 m. Reversal is imposed in the test. Ordinary candidate IDs are
sorted. Results comprise 80 immediate hits, 72 endpoint hits and 360 clears.

[Limits and decisions](results/limits.csv) use seconds since the current
piece began, metres and m/s. The checker splits at derivative roots,
selects the deepest point of each prefix and bisects each first crossing.
Zero time includes a piece starting at or beyond that depth. Blank means
no crossing. The two sweep columns show full-span decisions with neither
history flag and with both flags. [All 256 sweeps](results/sweep.csv.gz)
also exercise the flags independently. `prior` supplies a matching loaded
feature and normal. `supported` means the current epoch has already had
a simultaneous solve. The mixed flags test branch conditions. Only the
powered controls above establish which sequences the integrator produced.

The direct return is an adversarial `Pair` input. Its full-span endpoints
are identical with zero relative speed. For these unpowered, airless
views `first_sweep` derives drift from pose and initial velocity and
generates no burn or drag correction. It sees a constant full return.
For split returns it reconstructs different intermediate motion too.
In [intercraft.rs](../../../src/intercraft.rs) the drag reversal fit needs
air, no prior pair and sufficient relative motion. Its quartic is tied to
a cubic. A vacuum burn supplies a cubic. This experiment **does not
establish a naturally generated deep returning quartic**. The accelerating
quadratic is representable from the supplied states. A 5 µm deviation
from the chord goes through the uniform approximation on quad20. The
50 µm deviation on quad200 selects the curved path.

## Where the depth check is lost

1. In [Pair::first](../../../src/swing.rs), an aligned prior, initial
   opening ≥ −0.025 m/s, both normal dots above 0.995 and negative final
   opening can yield `Hit(dt)`. A shorter horizon yields `Clear`. A
   support query bounds positive separation, leaving depth unbounded.
2. Without the matching load, the initial hit at zero proceeds through
   [slide_end](../../../src/intercraft.rs). A dot above 0.95 returns the
   endpoint immediately, before the different-face depth check. This
   precedes `shallow` and `rolling_clear` in the curved path. A shallow
   endpoint opening at least −1e−5 m/s also clears the full return.
3. For quad200, horizons 0.25, 0.5 and 0.8 all clear. Their depths are
   12.5, 50 and **128 µm**. A [disjoint competing pair](results/prefix.csv.gz)
   selected the requested prefix in either traversal order, with four
   competitor rows and no focus row. This is an enclosing sweep decision.
   A positive shortened prefix still needs reintegration by the caller.
4. `first_sweep` sets `support_limit` only if already supported **and**
   the returned hit rounds to the starting epoch. For full quad200 both
   routes return a positive time and skip this check. The uniform
   −0.05 m/s control does return an immediate hit. Without support it
   triggers a simultaneous solve. With support it requests 2.380 ms
   (119 µm), before 120 µm at 2.400 ms but after 50 µm at 1.000 ms.
5. Even on that zero-time branch the test is initial closing speed times
   duration. Quad200's second half begins 50 µm deep at −0.034229 m/s.
   Predicted travel is 100 µm. Actual added depth is 150 µm. The
   supported sweep returns the 200 µm endpoint. Across all 256 sweeps
   there are 20 immediate hits, 156 endpoint hits, 72 clears and 8
   retries. The retries come from the uniform speed control and the
   second quarter of return200, each in both orders and both histories.

## Independent 27/29 evidence and next check

The separate `21-cut-depth` record at `a3dbd209`,
`benchmarks/encounters/cut-depth/results/advances.csv`, confirms the
branches on dry model 457. Casts 4132, 4286 and 4403 map to accepted
rows 4133, 4287 and 4404. At ticks 53, 56 and 58 respectively the paths
were curved slide (dot 0.998218), loaded (0.99999918) and curved slide
(0.999812). Each returned the full duration with infinite support limit.
All three involve projection of body 27. In particular, tick 58 has an
opening final velocity despite deep overlap.

`stress53/56/58` borrow only the durations, initial and cast depths and
signed point velocities. The direct tests fit axial Hermite cubics with
parallel caps. The outer synthetic sweeps reconstruct different interiors
from the same endpoints. They reproduce those route choices with the
corresponding flags. They cannot establish terrain work, real depth
bounds or the timing of any intermediate collision on 27/29.

For a separate candidate, require a bound on the *entire accepted prefix*
before either deferral. Keep initial overlap, changing velocity and the
already-supported fallback in scope. Retain immediate contact for fast
entry and strict slow limits. Check deep starts, shorter competing
horizons, positive progress and the separate projected witnesses before
considering any deployment.

## Reproduction

The portable check needs Python 3 only and reads compressed CSVs in
`results`. The seven tests include deliberately corrupted records.

```sh
r=benchmarks/encounters/support-span
python3 -B "$r/check.py"
python3 -B "$r/test_check.py"
```

For fresh Rust records use a clean linked Mac checkout with the source
commits above, matching content and no existing `dist/20-support-span`.
The build archives the original source and embedded test inputs. It uses
the shared target under the project lock and pins the test executable
before releasing it. The capture used byte-identical benchmark inputs
through a local link. The reproduction script archives them explicitly
to avoid reading later mission tapes.

```sh
bash "$r/build.sh"
bash "$r/run.sh"
python3 -B "$r/check.py" --raw dist/20-support-span
```

Six existing turning, sliding and reversal controls and both diagnostic
tests passed in each process setting. All five CSVs matched byte for
byte with `ASTRAL_PHYSICS_THREADS=1` and `4`. These fixtures have fewer
than ten active fragments, below pool activation. The four common files
also match the first observer without powered curve sampling. The
retained final executable SHA-256 is
`5d0d3724f0bccfbdd4f25e4fcb5002f44924acbbfef14871a4f9bd7a576dab8c`.
No performance inference or release change.

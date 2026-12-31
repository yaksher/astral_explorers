# A four-point solve leaves a closing arc on flush T-22 caps

**20-cap-patch · Rejected offline.** On `f34db77e`, an immediate impulse
reduces the first overlap. With the spin axis halfway between the sampled
directions, the rim still closes at **0.127238 m/s** after that impulse.
The next accepted pose exceeds the 120 µm limit by more than 600 µm at
5.843 ms. Even an aligned turn fails over one control tick. The experiment
stopped here. The game, orbital propagation and recording models are unchanged.

## Matched comparison

The fresh formation from `20-uniform-cap` (`4b9b816b`) has two full 2,250 kg
`KSP7 0 Ba` tanks at 180 km over Earth, SAS off. Put their centres
1.7000000476837158 m apart along X with matching velocities. Turn either
tank at ±1 rad/s about Z or about (Y + Z)/√2. The live solver retains
canonical body IDs. The harness also checks the static cast, centre and
four speeds with both argument orders.

[The private overlay](observe.py) runs on the first local pair in
`Workspace::propagate`, in `Phase::Free` at the initial epoch, before a
speculative advance. [The selector](probe.rs) requires one isolated pair
of intact, rigid, unpowered T-22 cylinders in free flight with no prior
load, support, compression, reservation, ground contact or warp. It
charges a static cast, requires a zero-time hit and a coaxial
`cap_disk` within 50 nm including rim tilt, and rejects a known positive
gap. The centre must open at ≥ −0.025 m/s. At least one of the four
existing `encounter::patch` rows, evaluated at its own arms and normal
using `View::surface`, must open at < −0.025 m/s. All four rows enter the
unchanged `resolve(world, 0., false)` once. Then `Phase::Supported`
takes the ordinary cast over the remaining positive time.

Stock followed `uniform+slow+parallel+slide` on every first target cast.
The centre speed was zero and the real rim speed was −0.625 m/s.
The minimum speed at 97% radius was −0.606250 m/s aligned and
−0.428683 m/s diagonal. After the trial solve, the slowest of those
four points was within 2 × 10⁻¹² m/s of zero. The continuous minimum
on the original disk is the centre opening minus the radius times the
magnitude of the relative transverse spin. This gives **−0.008989 m/s**
aligned and **−0.127238 m/s** diagonal.

### Accepted depths in micrometres

Each direct request starts fresh. Brackets enclose the maximum depth
during accepted motion, before any position correction. Values round
outwards. The lower endpoint uses an actual material point at the
accepted pose. The upper endpoint covers the whole intervening arc.

| Request | Stock, either axis | Trial, aligned | Trial, diagonal | Trial published, aligned / diagonal |
|---|---:|---:|---:|---:|
| 100 µs | 62.495–62.526 | 0.897–0.928 | 12.721–12.752 | 0.898 / 12.722 |
| 250 µs | 156.223–156.248 | 2.240–2.265 | 31.798–31.823 | 2.241 / 31.798 |
| 5.843 ms | 3,637.344–3,637.375 | 49.026–49.056 | 737.279–737.309 | 49.026 / ≈50 |
| 1/60 s | 10,298.131–10,298.163 | 121.328–121.359 | 2,070.334–2,070.366 | ≈50 / ≈50 |

The 56 selected requests include both spin signs, owners, splits and pilot
ticks. **28 exceed 120 µm** before correction. At publication, 20 exceed
50 µm by up to 9.32 × 10⁻¹³ m in the exported coordinates. These tiny
overruns are sensitive to rounding. The checker compares the unrounded
values to the original limit. The pre-correction failures stand independently.

### Which impulse did the work?

All selected cases have one zero-time push epoch and one collision start.
The aligned patch loads one row for 326.984577 N·s along X and 194.026615 J
of loss. The supported uniform sweep adds no impulse. The diagonal patch
loads two rows in the same solve, together 312.570914 N·s along X and
158.993707 J. Ordinary propagation then takes the curved path. A newly
closing row at 5.843 ms receives another 65.658014 N·s along X and loses
16.464558 J. Its opening of −0.125125 m/s is below the 0.25 m/s impact
reporting threshold in magnitude. The single collision record contains
only the initial impulse and loss. There is no duplicate at the same epoch.

Splitting at 250 µs adds a real intermediate load on the diagonal.
At 5.843 ms the committed maximum falls to 85.077 µm and at one tick
to 164.544 µm. The final centre separation **vector** differs from the
direct result by 0.371 mm and 1.080 mm respectively. At one tick the
summed X impulse changes from 376.728672 to 377.739559 N·s. The aligned
case repeats the direct impulse and keeps relative position within
10⁻¹¹ m. Switching the rotating member or sign changes the trial's
committed maxima by less than 6 × 10⁻¹⁴ m. `Run::tick` and the direct
1/60 s request give identical exported records for the same initial state.

Across all 256 solves, the observer collects 760 rows **before**
`transmit` and samples both bodies immediately on either side of delivery.
The maximum net momentum residual is 7.11 × 10⁻¹⁴ N·s. Each body's change
matches the signed row sum within 1.07 × 10⁻⁹ N·s. Angular momentum about
the pair centre agrees within 2.58 × 10⁻¹² kg·m²/s, and relative kinetic
energy lost matches the row losses within 4.81 × 10⁻¹⁰ J. The subsequent
translation-only [position correction](../../../src/intercraft.rs)
changes the moment arm at fixed velocity. This changes angular momentum by
up to **0.342312 kg·m²/s** on the trial and **0.940696 kg·m²/s** on stock.
The checker keeps this separate from the impulse residual.

### Controls

All 88 control pairs preserved serialized flight state after subtracting
the one charged cast. There were no new retries, shortened requests or
extra positive trials. Each selected first request still took one
positive trial, with two shape casts and three candidate batches.

- Stationary, axial spin, +1 m/s opening and a 25 nm opening gap gave
  no push. The last case had a static hit within query tolerance. The
  positive disk gap vetoed the patch before row sampling.
- A 100 µm gap with transverse spin remained clear at 100 µs. At 250 µs
  stock and trial both first pushed at the endpoint and published
  56.223 µm, above the pose limit.
- The −0.05 m/s incoming centre retained its ordinary zero-time solve
  and 353.952378 N·s X impulse. Its full-tick correction still lands
  within 2 × 10⁻¹⁵ m above the strict pose limit.
- At ±0.02 rad/s the closing rim stays below the speed threshold.
  Both arms publish 73.032 µm after 5.843 ms and commit 208.286 µm
  over a tick. Preserving slow behaviour leaves that failure open.

## Independent depth check

[check.py](check.py) uses only the exported transforms and rigid
motion. Let `u` and `v` be unit cylinder axes both pointing from A to B,
`d` the centre displacement, `H = 0.8500000238418579 m` and `R = 0.625 m`.
A's furthest point against B's near face has plane excess

```text
H (1 + u·v) + R |u × v| − d·v
```

The associated rim point is `H u + R ((u × v) × u) / |u × v|`.
Use the centre on a parallel cap. A ball around the point, limited by
the other cylinder's near face, far face and radial margin, proves a
lower bound on the translation needed to clear. A separating plane
supplies the upper bound. Repeat in reverse. These bounds agree within
10⁻¹¹ m at the recorded poses.

Between accepted poses the free symmetric axes precess about angular
momentum. Infer the rate from the initial transverse spin and the angle
to momentum, then check the predicted end axes and unchanged momenta.
Use the chord of the actual relative centre positions. The Earth gravity
gradient `2µ/r³` over less than 2 m at this altitude bounds the relative
acceleration below 10⁻⁵ m/s². Add its chord allowance `10⁻⁵ dt²/8`
and 10 nm for numerical error. These are bounds for this orbit and
rigid fixture only.

On intervals of width `h ≤ 100 µs`, both angular rates are at most
1.1 rad/s and the centre chord speed is below 2 m/s. Both the dot and
cross products of the axes have second derivative bounded by `2.2²`.
Bound the cross vector before taking its norm, so parallelism is safe.
The combined chord error is at most `16 h²/8` metres, since
`(H + R) 2.2² + 2·2·1.1 + 2·1.1² < 16`. Use the smaller of the two
directed upper bounds over the interval.

## Reproduce

From the repository root, check the four archived streams and
[summary](results/summary.csv) with Python 3. The summary gives the
nonnegative rate on body 0. The streams include both signs and owners.
Join the first eight fields and sort by `seq` within each arm. The
`commit_m` and `published_m` columns are maxima across all calls in the
case. `first_push_s = -1` means no applied impulse. `event_J` is the last
collision record and `row_J` includes every physical row.

```sh
r=benchmarks/encounters/cap-patch
python3 -B "$r/test_check.py"
python3 -B "$r/check.py"
```

For a fresh capture on the project Mac, start with matching content and
no existing `dist/20-cap-patch`. The [build](build.sh) archives the pinned
source and test inputs and pins the one private library-test executable
under the shared Cargo lock. [run.sh](run.sh) runs six existing related
tests and the diagnostic with one and four requested physics workers.
The fixture is too small to exercise parallel debris work.

```sh
bash "$r/build.sh"
bash "$r/run.sh"
python3 -B "$r/check.py" --raw dist/20-cap-patch
```

Both exports matched byte for byte. Each case compares uninterrupted
motion, a pause and resume, and a paused session restored from a KSS
snapshot. Split cases restore at 250 µs. Others restore at the start.
The first stock harness compared different command histories and stopped
before the trial. Suspending sends neutral steering and translation.
The final comparison matches those commands for serialized end state
and also requires all three contact traces to agree. The selector and
physics are identical across these checks.

The original Mac evidence is in `wt-f47985d1-a15/dist/20-cap-patch/`
(69 MiB). It includes both raw exports, the tests and compiler logs,
the source manifest and overlay diff, and the verified observer with
SHA-256 `c1be98111fb35a39e92a55d80dba4f55f48db51981eb58802b248e9d246faff4`.
The earlier failed harness has only its source, hash and logs. Its
executable and the disposable build source copy were removed.

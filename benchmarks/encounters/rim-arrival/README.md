# First contact after 100 µm of clearance

**20-rim-arrival · Offline decision.** For the isolated rotating tank
and a stationary receiving face, all 16 eligible histories delivered
one impulse at **160.017413472 µs**. A 100 µs clear step, snapshot,
restore and 150 µs step changed that time by less than 6 × 10⁻¹⁸ s.
No selected history had a second load, a retry or a projection.
All eight reverse offsets rejected the proposed face. The normal stock
path still has failures on those controls. No runtime, tolerance,
recording or orbital change was made.

The selector uses one extra precise seed, seven scalar evaluations
and one accepted prefix. A direct hit costs **four total cast charges
against one on stock** when the ordinary post-impact work is included.
This does not meet a limit of one additional cast *in total*. See
[work accounting](#work-accounting) before drawing a performance conclusion.

## Independent geometry before the build

[geometry.py](geometry.py) first checks all eight archived stock gap
observations from [20-rim-extreme](../rim-extreme/README.md), including
both owners and signs. These are the same full T-22 tanks in formation,
SAS off, with a 100 µm initial gap and one transverse turn of ±1 rad/s.
Let `H = 0.8500000238418579 m`, `R = 0.625 m`, and let `t` in seconds
also be the magnitude of the angle in radians. The signed gap to the
stationary plane is

```text
g(t) = 0.0001 + 2 H sin²(t/2) − R sin(t)
−g′(t) = R cos(t) − H sin(t)
```

The closing speed stays above 0.624 m/s through 250 µs. The initial
gap is real even though the wide cast can return a zero-time centre.
At 100 µs there is still 37.504250 µm of clearance. The first ideal
plane crossing is **160.017412472501 µs**. The furthest rim lies
136.022806 µm inside the opposing disk. Moving the receiver 250 µm
toward that point raises the margin to 386.022806 µm. Moving it away
puts the point 113.977194 µm **outside**. No inference of finite
contact follows from that last plane crossing.

## How the private experiment works

[The observer](observe.py) instruments a private archive of
`f34db77ec63fcea617abd1d968f1c1e148b600e1`. [The selector](arrival.rs)
uses the actual single centred cylindrical solids, dimensions, orientation,
motion and contact history. Neither a tank ID nor equality of the starting
axes authorizes contact. It requires a free, intact, unpowered, isolated
pair above the atmosphere, with no supports, prior impacts, pending
loads, handoff, projection, floor contact, warp, active compression
or moving fittings. Both the start and speculative end must qualify.
The experiment covers a short uniform sweep with one transverse turn and
a nonturning receiver. At the split the moving axis is already tilted.

With mover axis `u` and receiver normal `n` both oriented toward the
receiver, centre displacement `d`, and respective half-lengths `h, f`,
the signed excess is `h u·n + f + R |u×n| − d·n`. A negative value
certifies separation. The search needs a negative start and positive end.
It bounds the derivative on the entire chord. Write `k = u×n` and let
`W` be the sum of spin magnitudes. Since `|k″| ≤ W²`, every derivative
changes by at most `W² dt`. Project the starting derivative onto
`k(0)`, using its own length if the axes start parallel. Subtract
`3 W² dt` for a lower bound on the growth of `|k|`. To see this,
write `k(t)` as the sum of its initial value and the integrated
derivatives. Each derivative direction in that sum has projection of
`k′(t)` at least `|k′(0)| − 2 W² dt`. The initial direction loses at most
`W² dt`. Subtract bounds for the turning centre, relative drift and
receiver rotation as well. The resulting lower bound exceeds 0.624 m/s.

One `UniformSweep::cast(dt, TOL)` supplies a time estimate. At this
seed the eligible cases are still **1.976 nm** apart directly and
**1.053 nm** apart after the cut. Two Newton evaluations predict the
crossing. The signed evaluations 1 ps on either side must straddle zero.
The independent physical check includes initial coordinate rounding and
a relative tidal acceleration allowance of 10⁻⁵ m/s². Both ends still
have the required sign. The rim direction is `(u×n)×u / |u×n|`.
Require a positive radial margin even after bounding its motion across
the bracket. The bracket changes no contact tolerance.

Advance the upper endpoint with ordinary `forward` on a disposable
copy. Re-read both features and slots, rebuild the rim and face using
the actual transforms, and check both arms, normal, closing velocity,
nonnegative depth and positive finite margin **before** accepting that
prefix. Any failed revalidation stops the experiment. Only that actual
constraint enters the ordinary solve. The upper endpoint was less
than 1 ps after the ideal zero, with 0.625 pm of measured depth.
The requested lateral offsets round to 249.999575 µm in the world frame.

## Through one tick

The two worker exports agree byte for byte. Each has 84 histories,
including 24 split histories also checked with matched pause commands
and a real KSS restore at 100 µs. All 56 selected arcs passed the
[finite-rim and chord checks](../rim-extreme/README.md#matched-results)
in both directions. Neither proof uses a solver-reported depth as its
geometry oracle. Values below enclose maxima before correction in µm.

| Offset | Stock direct | Stock split | Selected, finite upper | Selected, either plane upper |
|---|---:|---:|---:|---:|
| Centred | 175.240–175.271 | 119.845–119.877 | 0.030136 | 32.027 |
| Toward | 175.215–175.246 | 119.820–119.851 | 0.030136 | 33.962 |

Every selected publication had zero finite upper depth. Even the
looser of the two planes stayed below 33.932 µm there. Direct stock
first pushes at 250 µs and publishes 56.223436 µm. Split stock first
pushes at 160.015727 µs while a plane separates by 1.053 nm. Its tick
publication exceeds 50 µm by 0.98–1.22 pm, a strict miss sensitive
to arithmetic. Across both offsets stock fails the interval test in
8 of 16 histories and the strict publication test in 16 of 16.

| Offset | Analytic normal (N·s) | Actual normal / friction magnitude (N·s) | Actual loss (J) |
|---|---:|---:|---:|
| Centred | 326.422769526 | 326.422769727 / 146.890246377 | 196.793309457 |
| Toward | 326.471305102 | 326.471305221 / 146.912087350 | 196.811408581 |

The ideal prediction neglects tidal drift and coordinate rounding.
Using the actual arms, inertias and relative velocity brings the
normal impulse within 7.65 × 10⁻¹⁰ N·s. Include the 0.45 friction
component in the effective normal response because the arms differ.
The tangential impulse opposes slip before and after contact.
The solved normal speed lies between −2.05 × 10⁻¹³ and +1.37 × 10⁻¹² m/s.
Each impact reports exactly one start and the full row loss.
Work at mean material velocity agrees within 2.70 × 10⁻¹⁰ J, and
relative kinetic loss within 2.54 × 10⁻¹⁰ J. Net momentum residual
is zero. Per-body transfer agrees within 2.05 × 10⁻¹⁰ N·s and pair
angular momentum within 1.14 × 10⁻¹³ kg·m²/s. The split changes the
normal impulse by at most 1.14 × 10⁻¹³ N·s and final separation by
at most 2.85 × 10⁻¹⁴ m.

### Work accounting

The two calls below both end at 250 µs. The split has already spent
one ordinary clear trial and cast. The final continuation to 1/60 s
costs one trial and one cast in all selected cases.

| Hit span | Stock trials / casts | Trial trials / casts |
|---|---:|---:|
| 250 µs direct | 1 / 1 | 2 / 4 |
| Restored 150 µs | 2 / 3 | 2 / 4 |

The four charges cover initial candidate accounting, the explicit
precise seed, the existing `JustHit` static check, and the positive
remainder. The first candidate charge is retained even though the
successful branch bypasses stock `first_contact`. The ordinary static
check is itself a zero-duration precise query. Thus the one new
positive-duration seed is only part of the extra work on the direct
path. The seven scalar evaluations are the start, end, seed log, two
Newton evaluations and both bracket ends. The actual forward recheck
is separate. No retries, coupled steps or limited calls occurred.
There is no timing or release result.

### Preserved controls

All 26 control pairs match the stock poses, rows, casts, events and work
apart from one explicitly charged seed on each of the eight reverse cases.

- Reverse offset vetoed the face with a measured radial miss of
  113.976769 µm. Direct stock still publishes 56.160–56.215 µm at
  250 µs. A material point 250 µm inward from the rim proves the lower
  bound even though the extremal rim is outside the other disk. The
  pre-correction tick peak is 175.557–175.588 µm. Split stock first
  pushes with 7.895 nm of plane clearance, loads again at 250 µs and
  reaches 120.613–120.644 µm. Both fail 120 µm. No second hypothesis
  was tried.
- Axial, stationary and +1 m/s opening cases remain clear. Flush and
  already incoming cases retain the stock path. The former reaches
  275.240 µm before correction, the latter retains a roughly 10⁻¹⁵ m
  strict publication miss. The earlier zero-gap experiment is inactive.

## Reproduce

Check the archived streams with Python 3.10 or later. The
[summary](results/summary.csv) shows owner zero and nonnegative rates.
Its cast and trial columns describe the hit span. The raw CSVs use the
first eight columns as the history key and `seq` as the cross-stream
order. The proof's seed and bracket times are relative to `start`.

```sh
b=benchmarks/encounters/rim-arrival
python3 -B "$b/geometry.py"
python3 -B "$b/test_check.py"
python3 -B "$b/check.py"
```

On a clear project Mac with matching content and no existing task
folder, [prepare.sh](prepare.sh) checks the geometry first and reuses
the pinned trace helpers. The private test build uses the shared target,
nonblocking lock, 3.4 GiB free-space gate and disabled incremental cache.
Preserve existing pins and coordinate the build slot before a fresh run.

```sh
bash "$b/prepare.sh"
d=dist/20-rim-arrival
bash "$d/build.sh"
bash "$d/run.sh"
python3 -B "$b/check.py" --raw "$d"
```

The original Mac evidence under `wt-f47985d1-a15/dist/20-rim-arrival`
(69 MiB) includes both raw worker exports, six adjacent tests and the
private trial at each worker count, source manifest, overlay, logs and
observer SHA-256 `f76a602e7f3c32f02eae332f097c24ceb72d0e6dbe565d09b902e60f0b2fc248`.

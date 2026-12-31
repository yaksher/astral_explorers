# A clear tick before the first rim contact

**Stock handled the tilted approach. Stop before running a candidate.**
The 12 centred and ±250 µm cases each delivered one impulse and one loss.
Every publication was clear and the finite-depth bound stayed below
0.031 µm. Literal timing and mirror checks still fail at small scales.
The earlier 10.198 mm overlap on a pair placed cold did not recur here.

**20-rim-coast · Offline study.** This extends [20-rim-tick](../rim-tick/README.md)
at `60f61e1161de818a31152292e19b080f9fd9298f` using the same archived
`f34db77e` game. The prior trial placed two parallel tanks 100 µm
apart just before the encounter. Here the tanks start **10.395850 mm**
apart after the same formation warm-up. The harness places them once,
sets the spin on either owner to ±1 rad/s, and leaves their existing
contact workspace in place. Three ordinary 1× ticks run from 1/60 to
4/60 s. There is no reseating, imposed substep or workspace reset.

## Geometry independent of the solver

Use the moving tank as donor and rotate the axes so the receiving
tank is ahead along X and the donor turns in the positive sense. Let
`x,y` be the relative centre position, `h = 0.8500000238418579 m`,
`r = 0.625 m` and `t` the time elapsed from placement, also the
angle in radians. Until the first impulse the two signed gaps are

```text
donor rim to receiving face     x − 2h + 2h sin²(t/2) − r sin(t)
receiver rim to moving face     (x−h) cos(t) − h + (y−r) sin(t)
```

Positive on **either** plane certifies separation, even for a rim/rim
candidate. Both functions decrease through the first two ticks. With
the largest Y offset and t ≤ 1/30 s, each has closing speed above
0.59 m/s, allowing even 10⁻⁵ m/s² of differential acceleration. At the
later zero a true hit also requires that the projected rim lands inside
the opposing disk. [audit.py](audit.py) independently propagates the
centres with the [prior Cartesian RK4 reference](../rim-tick/mirror.py)
at 42 decimal digits, using the starting relative position and velocity.
It brackets each zero separately and verifies the remaining radial
margin. These reference evaluations never feed the game.

Ignoring relative acceleration gives a 97.718406 µm gap after the
first tick and the donor plane zero 160.016162 µs into the next one.
The donor rim then lies 14.390484 mm inward. This makes the old
250 µm reverse case a materially different test. At the
[earlier placement](../rim-tick/README.md#vetoes-and-competition)
it missed the receiving disk by 113.977 µm.

For a clear counterexample, increase the outward displacement to
14.6405 mm. At the first plane zero the moving rim should miss its
receiver by 250.016 µm and the other plane should still separate by
4.207 µm. The opposite zero about 6.73 µs later can supply a different
witness, the stationary rim on the moving face. These are geometry
predictions for the same placement. No additional solver route is used.

## Observations

After the clear tick the rotating cap is tilted 1/60 rad and the gap is
97.718069 µm. The first stock sweep returned clear with no prefix,
precise cast, correction, event or impulse. All 16 rotating two-tank
arrivals had the whole next tick available and used an ordinary
uniform hit, one forward prefix, one solved row and clear continuations.
These are the offsets of the receiver from the centred case. Times are
measured from the clear publication. Positive offset moves toward the
advancing rim.

| Offset | Margin at donor plane zero | Independent first contact | Stock first push | X impulse | Loss |
|---|---:|---:|---:|---:|---:|
| Centred | +14.390484 mm | 160.015599 µs | 160.013711 µs | 326.22483 N·s | 195.43179 J |
| +0.250 mm | +14.640483 mm | 160.015599 µs | 160.013711 µs | 326.27280 N·s | 195.44936 J |
| −0.250 mm | +14.140484 mm | 160.015599 µs | 160.013711 µs | 326.17684 N·s | 195.41420 J |
| −14.6405 mm | −0.250016 mm | 166.749051 µs | 166.746675–166.746725 µs | 327.26573 N·s | 198.05259–198.05260 J |

The regular cases hit the stationary face. The large outward offset
rejects that geometric hypothesis. The other plane was still 4.206744 µm
clear at the rejected zero. Stock used the tilted normal and the
stationary rim. The independent crossing places this rim 244.257 µm
inside the moving face, ruling out an earlier rim/rim impact.

**All 16 stock pushes were strictly early.** Measured clearance before
the impulse was 1.1533 nm for the first three rows and at most 1.469 nm
for the outer control. The delays relative to the independent zero were
−1.889 ns and as early as −2.376 ns respectively. These are within the
existing 50 nm cast tolerance. The solver reports zero depth. Its arms
lie about half the gap beyond each end plane. The physical zero test
therefore fails. The depth screen and earlier-event rule stop this
experiment here. A later proposal would overwrite a stock event.
No private candidate ran, and no threshold was changed.

### Continuous and published bounds

The reducer uses [the two directed arc enclosures](../rim-tick/README.md#bounds-and-strict-checks)
with each accepted spin, inertia and relative centre chord. It takes
the smaller plane bound **on each arc**, then the maximum over arcs.
[summary.csv](results/summary.csv) retains both independent plane maxima
per history. At the clear publication of the centred case one plane
already has 139.831 µm of excess. The other still separates the tanks.
A single infinite-plane criterion would misclassify this case.

| Geometry | Arcs per history | Larger directed upper | Finite upper | Largest published upper |
|---|---:|---:|---:|---:|
| Centred and ±250 µm | 6 | 849.277 µm | 0.030268 µm | 0 |
| Outer control | 6 | 115.327 µm | 0.228216 µm | 0 |
| Third body, front pair | 8 | 274.560 µm | 2.097 µm | 1.628 µm |
| Third body, aft pair | 8 | 3.246 µm | 3.240 µm | 3.210 µm |

The 16 two-tank impacts have no repeated dissipation, retries, clipping
or pose correction. Tangential impulse was 0.45 times the normal
impulse and opposed sliding before and after. Absolute post-solve normal
speed stayed below 3.75 × 10⁻¹² m/s. Net momentum, per-body transfer,
angular momentum, kinetic loss and work against mean material velocity
agreed within 8.53 × 10⁻¹⁴ N·s, 9.88 × 10⁻¹⁰ N·s, 1.46 × 10⁻¹¹ kg·m²/s,
8.09 × 10⁻¹⁰ J and 7.07 × 10⁻¹⁰ J respectively.

### Mirrors and gravity

All eight spin-sign comparisons fail the previous 10⁻¹¹ m/s reflection
screen, **already in the impulse**. For the centred case both signs
measured a relative Y displacement of −9.313225746 × 10⁻¹⁰ m before
the solve, one world-Y ulp. The reflected X impulses differ by
3.56 × 10⁻⁷ N·s. Their relative Y velocity jumps sum to 1.4233 × 10⁻¹⁰ m/s.
The signs share the same orbit. Coasting the recorded initial states
and inserting the two measured impulses predicts the observed Y
reflection residuals within 3.03 × 10⁻¹⁶ m/s at all three post-impact
checks. In the centred case the residual was 1.49675 × 10⁻¹⁰ m/s just
after impact and 1.78610 × 10⁻¹⁰ m/s at the final publication.

For the 12 regular cases the measured inverse normal response is
`2/m + Σ y(y − 0.45 sign x)/Izz` using the actual row arms. This
reconstructs X impulse within 10⁻⁹ N·s. In a sensitivity calculation
only, shift the receiving arm to remove that common one-ulp offset
while holding the measured closing speed fixed. The sign difference
shrinks from 3.56–3.58 × 10⁻⁷ to below 1.5 × 10⁻¹⁰ N·s. This quantifies
the sensitivity of the lever. It does not establish the source of
every rounding error. No arm or gravitational input was changed in a run.

### Competition and work

The aft tank started 1/60 m + 50 µm behind the pilot at 1 m/s closing.
The full second sweep first considered 0–1 at +160.013711 µs, then
found 0–2 earlier at +49.999660 µs. The ordered starts were 0–2,
0–1 and 0–2. The latter two share +110.486567 µs. Repeated support
work on the three tanks remains in the raw records. Seven loaded solves
per history gave 12 positive row losses, three starts and maximum
kinetic residual 7.36 × 10⁻¹⁰ J. No other pair could approach between
the two outer tanks. Their centres stayed more than 3 m apart.

| Stock route | Histories | Trials | Charged casts | Support / precise uniform calls | Short forwards |
|---|---:|---:|---:|---:|---:|
| Centred, toward, reverse | 12 | 6 | 7 | 6 / 5 | 1 |
| Outward | 4 | 6 | 7 | 6 / 4 | 1 |
| Third | 2 | 8 | 24 | 4 / 2 | 2 |
| +1 m/s opening | 4 | 3 | 3 | 0 / 3 | 0 |
| Axial spin | 4 | 3 | 3 | 3 / 0 | 0 |
| Stationary | 2 | 0 | 0 | 0 / 0 | 0 |

Totals are per three-tick history. `casts` counts the game's charges,
including static queries. The two new uniform counters count calls to
`pair.cast` within `first_contact`. A charged sweep can make both calls.
Curved and static work is separate. For each regular encounter,
ordinary cast charges were 1, 5 and 1, trials were 1, 4 and 1, and
uniform precise calls were 0, 4 and 1. Stock already pays for the
positive remainder. All candidate proof streams are empty. There is
no new work estimate or timing result. No inactive route was evaluated.

## Reproduce

From the checkout root with Python 3.10 or later, assertions enabled.

```sh
b=benchmarks/encounters/rim-coast
python3 -B "$b/test_audit.py"
python3 -B "$b/audit.py"
```

All seven raw streams and all 28 genuine clear-publication KSS saves
matched byte for byte at requested worker settings 1 and 4. A separate
paired run paused and resumed only at 2/60 s, once with and once without
restoring the snapshot. Their serialized runs and ordered event arrays
matched at each publication. Both traces matched the uninterrupted run.
This includes the two third-body controls. The inherited baseline
self-comparison flags in the parity stream do not prove candidate parity.
There is no candidate comparison. [clear.kss.gz](results/clear.kss.gz)
contains the original synthetic saves, each prefixed by its four-byte
little-endian length in [manifest](results/saves.sha256) order.

For a new stock screen on the project Mac, use `60f61e11` with this
directory added and a fresh `dist/20-rim-coast`. Coordinate the shared
target before the build. Run only the stock screen.

```sh
b=benchmarks/encounters/rim-coast
d=dist/20-rim-coast
bash "$b/prepare.sh"
bash "$d/build.sh"
bash "$d/screen.sh"
python3 -B "$b/audit.py" --raw "$d"
```

The first compile stopped on a missing pair of braces in a telemetry
closure. The corrected source also checks the observed cap axis
directly against its rotating body nose to within 10⁻¹², since the
opening control rotates 0.05 rad in three ticks. The single resulting
test executable has SHA-256
`e3df3abaacc40c7a90067a0f2c24d6798df8a69fc80e8b8052d58a8229ede8f1`.
Six existing contact tests passed at both worker settings. No production
or orbital changes, release, clock comparisons or newer-source claims.

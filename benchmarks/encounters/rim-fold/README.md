# How much of the FiveF1 overlap is permanent?

**14-rim-fold · Offline decision.** Keep the existing geometry. The
recorded joint set cannot account for the full overlap. Even if all
positive permanent travel at each rim point represented shortening
against the S-IC face, **131.32 mm at 250 m/s and 131.17 mm at 500 m/s**
would still be unexplained at release. The physical collision shapes
remain embedded by 568.58 and 524.32 mm. The optimistic calculation
falls short of the 100 mm target. It does not certify the 300 mm ceiling
for the actual shapes.

The first missing quantity is **how much material shortened on each
part at each loaded point**. A permanent change in the angle of two
intact members can produce the same socket reading. The opposite side
of this very shoulder opens. No assignment of the reading to missing
tank wall, missing engine material or a buckled fitting follows from it.
The study stops at that distinction.

## Follow the contact side through the first tick

These are [the original FiveF1 and S-IC records](../attachment-depth/README.md)
from `3c51eba0`, corrected dry `525f8ccf`, model 457. The first crossing
row at each speed uses the upper end of the previously established
one-microsecond bracket, reconstructed inside the committed quadratic
step. It only has the rest state that existed at the start of the step.
The next two rows separate committed motion from the material update at
the same pose. All numbers below are in mm. Columns are angular maxima
and can occur at slightly different angles.

| Speed | Sequence and stage | Rigid depth | Permanent closing | Elastic travel | Unexplained depth |
|---|---|---:|---:|---:|---:|
| 250 | 12 first commit | 115.444 | 0 | 115.845 | 115.444 |
| 250 | 12 after material | 115.444 | 42.938 | 72.907 | 72.506 |
| 250 | 23 crossing at 0.022978590 s | 300.131 | 127.675 | 175.158 | 172.456 |
| 250 | 23 commit | 324.610 | 127.675 | 200.086 | 196.935 |
| 250 | 23 after material | 324.610 | 251.811 | 75.950 | 72.799 |
| 250 | 91 last intact | 511.455 | 435.865 | 83.024 | 75.589 |
| 250 | 103 failure before update | 568.578 | 435.865 | 141.629 | 132.713 |
| 250 | 103 after update, before cut | 568.578 | 437.257 | 140.237 | 131.321 |
| 500 | 12 first commit | 229.073 | 0 | 230.702 | 229.073 |
| 500 | 12 after material | 229.073 | 157.570 | 73.133 | 71.503 |
| 500 | 20 crossing at 0.019826666 s | 300.266 | 157.570 | 145.520 | 142.696 |
| 500 | 20 commit | 338.193 | 157.570 | 184.222 | 180.623 |
| 500 | 20 after material | 338.193 | 268.072 | 73.720 | 70.121 |
| 500 | 54 last intact | 460.408 | 392.777 | 74.390 | 67.630 |
| 500 | 61 failure before update | 524.316 | 392.777 | 140.353 | 131.539 |
| 500 | 61 after update, before cut | 524.316 | 393.142 | 139.989 | 131.174 |

[Fixed spokes](results/labels.csv) retain four cardinal directions
and one opposing pair through all 17 intervals. The direction 20X+Z,
normalized, was chosen near the loaded side in the original member
axes and held fixed for both runs. The maximum depth after the first
commit stays within 2.78° to 2.90° from +X. At release the fixed spoke
projects 171.3 and 203.9 mm inside the tank's radial boundary. Opposite
it the permanent readings are −169.85 and −179.75 mm, with projected
openings of 207.69 and 247.44 mm. That edge is also outboard. A positive
plane height outside the tank disk gets no intrusion claim and a blank
residual in the table.

## Full circumference check

Take the initial material radius vector ρ = R(X cos θ + Z sin θ),
R = 5.029200077 m. The two socket arms in the original frame are
−18.232116699 Y and +2.799079895 Y metres. For each member, shift
its recorded centre translation by its rotation vector crossed with
(arm + ρ). Subtract tank from engine and take +Y as closing. The result
must reproduce the socket law below at 4,096 angles. For either the
total relative twist or the permanent twist (translation u, rotation w),

    f(θ) = u_y + R (w_z cos θ − w_x sin θ).

Elastic travel E is total f minus permanent P. The change in P across a step
is the difference between consecutive material states.
For the actual height D, rotate the engine spoke with its recorded
finite part pose and project the upper cap relative to the lower tank
cap onto the **current tank axis**. D includes the initial 4.739 µm
overlap. The socket uses linearized rotations. Consequently E + P is
the socket reading and differs from D by up to several mm.

[The rim calculation](rim.py) allows a pointwise credit of
min(max(D, 0), max(P, 0)). It never closes an opening or credits shear,
elastic strain, future work or an absolute tilt magnitude on both sides.
The residual for positive D is max(0, min(D, D − P)). Check stationary
points of D and D − P and both P = 0 crossings. The maximizing label
must project into the finite tank disk. Independently sample the full
rim, bounding the missed maximum by π/4096 times the larger sinusoidal
amplitude of D or D − P. The final residuals lie in 131.32–131.62 and
131.17–131.48 mm by this grid check.

[All 38 records](results/rim.csv) also compare the rigid pair with two
inscribed 192-sided hulls. Subtracting the largest positive set from
the inner translation depth leaves at least 131.27 and 131.12 mm of
depth budget unaccounted for, even without matching the angles.
This last check compares magnitudes. Only the original solids have a
measured separation depth. No modified shape is implied.

## Material, mass and work

[`Set::rest`](../../../src/frame.rs) sums fitting and wall deflections.
[`Material::advance`](../../../src/structure.rs) can change the fitting
rest immediately under overload, then increment fitting and wall flow.
The combined twist is continuous across earlier owner changes. The
export does not separate those two flows. On the last step the socket
already satisfies the opening law at commit, so the immediate fold is
skipped. Rest still changes in the subsequent history update. Across
that step the maximum permanent closing increases just 1.392 and
0.365 mm. Even a separate fitting/wall trace would lack local collapse
and its owner on either side of the cut.

[The ledger](results/flow.csv) records the onset of joint wear at
sequence 12, rising from zero to 0.001984 and 0.000882. Later in that
same advance the engine damage flag goes from 0 to 100 during ground
response. Both members remain whole. The recorded [shell state](../../../src/crumple.rs)
has zero axial and lateral travel through the first release solve.
Cumulative link dissipation of 82.080 and 86.344 MJ has already been
spent. The final pressure pulses consume 409.131 and 36.215 kJ and
leave zero available. The table keeps pulse decay, new dissipation and
each member's kinetic energy in the vibrating frame separate. Two
members alone cannot close a whole assembly's energy balance.

[Transfer checks](results/cut.csv) retain instances 15 and 16 across
owners 10 → 10/11 at 250 and 9 → 9/10 at 500. The prior fixture
confirms the cut moves the end centres by less than 1 nm. At the next
zero-time solve the tank gains damage 37 and 100 respectively. The
500 case queues rupture while still holding the same propellants.

| Whole member | Mass (kg) | Axial moment (kg m²) | Transverse moment (kg m²) |
|---|---:|---:|---:|
| Fuelled S-IC | 2,039,925.01 | 25,797,762.13 | 238,929,520.45 |
| FiveF1 | 57,696.95 | 729,660.25 | 515,512.41 |

The [baked member model](../../../src/structure.rs) uses the complete
cylinder heights, 36.464241 and 5.598160 m, with moments mR²/2
and m(R²/4 + h²/12). The tank's owner also carries other parts.
The released engine's velocity and spin match the parent motion plus
the recorded member rates to 1 nm/s and 1e−10 rad/s. Including the
concurrent contact gives linear impulse residuals below 1e−6 N s.
Rotating the engine tensor to the shoulder axis gives angular impulse
residuals below 1e−6 N m s against arm × impulse. The 1.545 and
4.933 MN s normal impulses are subsequent loads and cannot fund a
retroactive change to geometry.

A future local model would need a measured shortening and work history
on the loaded side, ownership and thickness for the retained material,
and matching mass moments, surface, socket and cut state. It would need
to preserve openings, keep dissipation single-counted, and pass unloaded,
reversed-bend and transfer controls. The current records provide no
basis for selecting that profile.

## Portable reproduction

From the repository root with Python 3.10+ and assertions enabled, run

```sh
r=benchmarks/encounters/rim-fold
python3 -B "$r/rim.py"
python3 -B "$r/test_rim.py"
```

The script checks the original compressed fixture digest, recomputes
all four CSV files and compares them byte for byte. The source fixture
already passed one- and four-worker parity. This analysis uses no new
build, capture, timing, runtime changes or duplicate raw export.

# When the same impulse changes which joint fails

`14-failure-reference` compares two ways to drive a small frame after an eccentric strike.
The [inputs](results/shots.csv) deliberately include cases near the jam and fracture
thresholds. They are synthetic counterexamples, selected after an exploratory sweep.
Their frequency says nothing about ordinary flights.

**The duration changed both jam and fracture.** The pressure bridge
reproduced all 12 reference sequences. The production pulse matched its
own exponential reference in all 12, but matched resolved contact in
only three. The same discrepancy survived step refinement. These results
do not qualify a replacement solver or change the game.

| Impulse (N·s) and struck slot | Short pad, reference | Long pad, reference | Production pulse at 960 Hz, both pads |
|---|---|---|---|
| 0.2 on 0 | Elastic | Elastic | Elastic |
| 0.85 on 0 | Jam 32.66 | Yield only | Yield only |
| 1.125 on 0 | Jam 21.97, break 22.74 | Jam 31.18 | Yield only |
| 1.7 on 0 | Break 10.91 | Break 19.74 | Jam 35.42, break 41.67 |
| 1.7 on 2 | Jam 15.84, break 38.38 | Jam 24.51, break 47.27 | Jam 35.42 |
| 1.7 on 2 with payload | Jam 15.84, break 38.06 | Jam 24.52, break 46.81 | Jam 35.42 |

Times are milliseconds from first touch. Every jam or fracture listed
was preceded by yield on fitting 2. The [event samples](results/events.csv)
include the signed reaction on all four edges, material state and energy.
The [summary](results/summary.csv) gives first crossings, peak and retained
set, bulk displacement, spin, impulse and endpoint energy partitions.
The [peaks](results/peaks.csv) cover each edge through that arm's own stop.

### Where the results first diverge

At 1.125 N·s the short and long contacts release at 1.375 and 18.010 ms.
The pulse moves the bulk immediately, then drives vibration independently
of that duration. By [the first 1/960 s](results/first.csv), with all
fittings still elastic, the short and long contacts have transferred
0.97103 and 0.00941 N·s. Both pulse cases have already transferred
1.125 N·s in bulk but requested only 0.04591 N·s of internal excitation.
The corresponding x reactions on fitting 2 are −0.6651 N and −0.00522 N
for the two reference contacts, and −0.0380 N on both production pulses.
The bridge reproduces the two distinct responses. The work cap never
binds on these positive-budget pulses. The first disagreement therefore
comes from the prescribed load history, before plasticity or any topology
change. Shortening the material timestep does not restore that history.

The short strike reaches 4.225 mm of set when the separate seam breaks.
The long strike peaks at 6.212 mm of set, with 19.650 mm peak seam travel.
The ordinary pulse peaks at 2.867 mm and 13.195 mm respectively. Its peak
reaction on fitting 2 is 10.54 N, compared with 18.16 and 17.39 N.
All three finish with approximately 0.28125 m/s horizontal bulk velocity,
0.12656 rad/s spin and −0.225 N·m·s angular impulse about the common origin.
Those final bulk values alone cannot validate the local response.

## What is being compared

1. **Contact.** A 0.25 kg slider, initially just touching, pushes in +x. A
   compression-only spring connects it to one point on a cube. A separate
   [explicit integrator](reference.py) advances the slider and every free cube together.
2. **Bridge.** Feed those same initial conditions, point and spring to the game's
   [mobility and pressure solver](../../../src/bridge.rs). Apply its mean force to
   [the structural response](../../../src/transient.rs) on the same interval.
   Recompute relative motion, pressure and local deformation every step. This
   exercises the solver in a test harness. The [flight entry checks](../../../src/compression.rs)
   require four matching witnesses on eligible caps, alignment, speed and other
   conditions. A single eccentric contact here cannot enter that path in play.
3. **Pulse.** Give the target and slider their full opposite bulk impulses at
   first touch. Pass the same local impulse and moment to the production
   `Impact` and `Structure::respond_row` path with its 25 ms exponential decay
   and work cap. Advance the force and moment tails by `pulse_fraction` as in
   [ground transmission](../../../src/ground.rs). The test supplies the bulk
   transfer and credits all remaining kinetic loss to this one frame. A live
   collision computes its own impulse and can spend or split that allowance
   elsewhere. Neither the contact finder nor the rigid restitution calculation
   is under test.
4. **Exponential control.** In the independent ODE, accelerate the bulk at
   first touch and force every internal coordinate with the equivalent local
   exponential load and distributed inertial relief. Integrate work separately.
   Reject any case requiring clipping. This isolates the effect of prescribing
   the load history from step-size and material-integration errors.
5. **Spent control.** Assign the same kinetic loss entirely to a separate sink
   before the production pulse. The bulk still moves. No new vibration, set,
   overload, jam or fracture may be bought from this exhausted budget.

## Geometry and laws

Four 1 m cubes start at rest in a plane. Slots 0, 1, 2, 3 are at (0,0), (1,0),
(0,1), (1,1) m. Each has 1 kg and own inertia m/6 kg·m² about each principal
axis. The payload case adds 2 kg of the same distribution to slot 3 via its
fuel input. The contact arm is (−0.5, +0.2) m on slot 0, or (−0.5, −0.2) m
on slot 2. The changed location reverses the bulk spin on the equal-mass frame.
At 1.7 N·s the spin moves from +0.19125 to −0.19125 rad/s. Adding the
payload then reduces its magnitude to 0.06182 rad/s and changes the
translation speed from 0.425 to 0.28333 m/s. The arrows show the two
alternative load sites.

```text
        2 --- #3 --- 3
   →    |            |
       #2           #4
   →    |            |
        0 --- #1 --- 1
```

Each edge joins coincident midpoint sockets with 1,000 N/m translation
and 100 N·m/rad rotation springs. Viscous coefficients are 0.0015 s times
stiffness. Reverse [3,2,1,4] to [4,1,2,3] to change the spanning tree and
which edge closes the loop. Preserve each edge's physical ID and direction.
Forces and moments act on the lower-numbered slot at the socket. The two
passive upper and right edges stay elastic.

- Fitting 2 can jam. Its yield ratio squared is
  `(Fy/10)² + 3(Fx/10)² + 4(Mz/5)²`. Above unity the permanent displacement
  vector grows at `(1 − 1/ratio) × elastic displacement / 0.045 s`, and
  overload grows at `(ratio − 1)² / 0.35 s`. Flow work is elastic wrench
  dotted into permanent motion. Jam latches on 4 mm of permanent travel.
- Seam 1 breaks at 20 mm of **total** socket travel. Both travel measures
  use the Euclidean norm of translation and rotation scaled by a 0.5 m lever.
  The overload channel on fitting 2 stays below one. Stop at the first
  fracture sample before deleting any link, or at 125 ms. Strain in a failed
  seam is still present at that boundary. This test makes no claim about a
  later cut, redistribution, debris or replay.

The independent calculation uses the full planar equations of all four
members. Each retains x, y and rotation about z including free translation
and spin. Reflection symmetry makes the other three coordinates identically
zero. The Rust observer uses all six axes and checks out-of-plane reactions.
Both use small displacements about fixed centres and arms. There is no
gravity, prestrain, wall collapse, shell flow, self-contact or gyroscopic
coupling. These are artificial test parameters, with no equipment changes.

## Matching the loads and accounting for energy

The two pad stiffnesses are 1,000,000 and 6,000 N/m. The ODE calibrates
incoming speed separately at 2.5 µs until the first released impulse differs
from the requested value by less than 10⁻¹¹ N·s. Freeze each speed for all
arms and refinements. This matches the transferred impulse, point, angular
impulse and geometry. The incoming speeds and total energies differ across
the two pad stiffnesses. All contacts release before any fracture and remain
open. The exponential and spent arms receive the calibrated target impulse
directly. The release time has no counterpart on those arms.

Let J be impulse so far, y the fixed contact ordinate, c the common x and y
coordinates of the mass centre, M the frame mass, I its inertia about the mass
centre and b = 1/M + (c−y)²/I. Then

```text
frame velocity = J/M                 spin = (c−y)J/I
frame P_x = J                        frame L_z about (0,0) = −yJ
bulk kinetic = b J²/2                slider kinetic = (v_in − 4J)²/8
pulse credit = J v_in − (4+b)J²/2   contact storage = k max(0,−gap)²/2
```

Integrating J gives bulk translation and angle by the same factors. The ODE
sums member momenta and kinetic energies directly. The Rust harness rebuilds
bulk motion from the exchanged impulse and checks the actual remaining internal
linear and angular momenta. The latter are residuals after the game's projection.
This is a linearized fixed-origin ledger, independent of the orbital integrator.

At every sample sum slider, bulk, vibration, contact, recoverable strain,
plastic work, viscous loss, unspent credit and assigned loss. Compare to
initial slider kinetic energy. Work delivered by a pulse is a transfer into
those accounts and is counted only once. The independent pulse tracks
`d(exp(t/T) × remaining)/dt = −exp(t/T) × max(0, work rate)`, with
T = 25 ms. Returned work never replenishes the budget. Loss is the remainder
after subtracting signed work and unspent credit. In the contact arms local
energy comes directly from the resolved spring interaction.

## Controls and numerical bounds

Ten existing tests passed on game source `e786fb05`. The [P1 checks](../../../research/reports/P1.md)
use the 2 m cantilever, the 1 kg and 3 kg free-fall pair, the 12 N local
reaction under 16 N, changing fill and spin, interior loading and the
1 N·s oscillator at 10 ms and one full period. The separate displacement
control takes a 1,000 N/m spring to 16 mm, with 10 N yield, 6 mm permanent
set, a latched 4 mm jam and 0.11 J input. Reloading reaches 20 mm. This
full plastic return under prescribed loading is distinct from finite-rate
flow on the moving frame. The [P5](../../../research/reports/P5.md) topology
and [T04](../../../design/validation.md#t04--shared-loaded-cut-fixture)
twenty-cube ladder remain separate controls. T04 sphere peak and impulse
were 745.943 N and 2.908997 N·s against 746.060 N and 2.908943 N·s,
including the loaded cut. An elastic ladder alone cannot test a latch.

The independent ODE uses explicit midpoint integration at 10, 5 and
2.5 µs with continuously evolving set and overload. The game uses implicit
midpoint response, samples trial stress at the accepted endpoint and then
advances material history at that pose. Event times are first positive
sample times, with no interpolation. Reference yield means the first
nonzero integrated overload. Jam is a latch even if the travel later
decreases. Compare the last two reference grids and retain the coarser
comparison, including the 7.18 µm change in peak travel at 10 → 5 µs.
The stopping sample can overshoot a threshold by one step. The following
are observed maxima across these cases, without a guarantee between samples
or on other assemblies.

| Pair | Largest change in event time¹ | Peak travel | Peak set | Largest signed force component error² |
|---|---:|---:|---:|---:|
| Both references, 5 → 2.5 µs | 5.0 µs | 3.59 µm | 0.96 µm | 0.000167 N |
| Bridge 38,400 Hz vs contact | 29.80 µs | 33.12 µm | 14.40 µm | 0.00721 N |
| Bridge 96,000 Hz vs contact | 7.50 µs | 10.76 µm | 5.09 µm | 0.00289 N |
| Pulse 960 Hz vs exponential | 835 µs | 67.25 µm | 267.74 µm | 0.13627 N |
| Pulse 15,360 Hz vs exponential | 53.75 µs | 2.91 µm | 14.06 µm | 0.00845 N |

¹ Yield, jam and rupture. The 96 kHz bridge's release differed by up
to 8.34 µs. Its peak pressure force and impulse were within 0.012% and
0.000038% of the independent contact solve. The 5 → 2.5 µs contact
reference changed peak force by ≤0.000075% and impulse by ≤0.000503%.
The finely sampled bridge rates are diagnostic choices. The 960 Hz
pulse runs a single ordinary material interval per call.

² Absolute difference of corresponding signed x and y reactions at
common 3.125 ms epochs through the earlier stop. The 10 µs reference
shares every second such epoch. Peak comparisons use all accepted
endpoints on each arm. The [error table](results/errors.csv) includes
moments, damage, force magnitudes, event identity and the last common
epoch. Empty event differences mean one or both arms lack that event.
All arms preserved event identities on their own refinements. The
regression ceilings in the reducer were chosen after these runs.

The maximum residuals through every stop were 1.51 × 10⁻¹⁴ N·s,
1.14 × 10⁻¹⁴ N·m·s and 0.00256% of incident energy across all grids.
In the game-side arms the energy residual stayed below 7.17 × 10⁻¹¹
as a fraction. [Reversing the tree](results/order.csv) changed no event
sample, with largest absolute difference 7.64 × 10⁻¹⁴ N on seam 1.
All twelve spent controls gave zero internal motion and work.

## Reproduce

From a linked checkout on the project Mac, choose a new run name. The
[runner](run.py) exports the game source from Git at `e786fb05` under
`dist/14-failure-reference`. It checks the checkout's content, native and
example inputs against that source, links the data, attaches the
[test module](observer.rs) to the private ladder test and isolates the
test home and scratch. It locks the shared build directory for the rebuild
and pin, verifies the lib test's origin and removes the source copy.
The reference and reducer require Python 3.10+ with assertions enabled
and use only the standard library.

```sh
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
d=benchmarks/encounters/failure-reference
run=repeat
python3 -B "$d/test_reference.py"
python3 -B "$d/run.py" build "$run"
python3 -B "$d/reduce.py" reference "$run"
python3 -B "$d/run.py" exercise "$run"
python3 -B "$d/reduce.py" report "$run"
diff -ru "$d/results" "dist/14-failure-reference/$run/results"
```

`reference` generates and freezes the twelve initial conditions before
reading any game samples. `exercise` runs the ten controls and 120 private
traces from the pinned test executable. `report` checks all paired samples
before publishing the ordinary order. The six Python tests include negative
checks for reversed reaction signs, dropped samples, overspent energy and
a vanishing work allowance.

All CSVs use SI units. In the event rows `j` is bulk impulse, `integral`
is its time integral, `fNx/fNy/mN` are socket reactions, `travel` is
seam 1 travel and `set` is fitting 2 permanent travel. `ratio` is the
current elastic ratio in the ODE and the pre-flow trial ratio in Rust.
`load` is an instantaneous reference or interval-mean Rust value. For
contact it is the normal force. For pulse and spent it is the requested
internal envelope before any energy cap. Comparing those two kinds of
load directly would be misleading, so the mixed rows leave that error
blank. The ledger columns from `vibration` through `remaining` are joules.
The order file contains absolute differences over each entire pair.

The measured run is retained in `wt-dee7eef1-bd7/dist/14-failure-reference/observed`
(129,061,012 bytes). The private test executable has SHA-256
`083f6179f59907b0724aae37ce9400d6c5819a5d16271104b385d4dfee2ce6a8`.
Its second run reproduced all 120 streams and seven reports byte for byte.
`SHA256SUMS` covers the pin, logs, inputs, reference observations, reports
and `traces.zip`. To reduce that archive again, copy `reference.jsonl` and
`shots.csv` into a fresh run directory, extract the ZIP there, check those
streams against `rechecked.txt` and run the report command with that name.

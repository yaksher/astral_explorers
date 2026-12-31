# Axial spin and permanent set

`14-spin-entry` · Offline test of game source `e786fb056daa8ca78d78e76975ad0bc963f1855e`.
The [earlier four-member loop](../failure-reference/README.md) exposed a
difference in a synthetic fixture. Here two live vehicles meet nose to nose.

**The 0.02 rad/s entry limit changes permanent deformation.** At 0.0199 rad/s
both runs enter compression. At 0.0201 rad/s the game applies an immediate
four-point impulse and excites both frames with a 25 ms exponential pulse.
Allowing just this pair past the entry spin check produces a sustained load,
more rebound and more permanent set. Neither route jams an actuator or cuts
a connection in this test. The game and its guards are unchanged.

## What the two ships experienced

The columns with two values give the 500-part pilot first and the 50-part
target second. Each row starts from the **same first touch at 0.0201 rad/s**
as its paired alternative. The last column measures the largest retained
socket displacement on each ship after another 125 ms.

| Approach (m/s) | Response | Bulk impulse per ship (N·s) | Opening (m/s) | Peak section load / yield | Set at release (µm) | Set after 125 ms (µm) |
|---:|---|---:|---:|---:|---:|---:|
| 0.5 | Ordinary strike | 6,218.0 | ≈0 | 0.801 / 0.788 | 0 / 0 | 0 / 0 |
| 0.5 | Compression | 11,194.9 | 0.400 | 0.648 / 0.648 | 0 / 0 | 0 / 0 |
| 1.0 | Ordinary strike | 12,434.8 | ≈0 | 1.579 / 1.555 | 0 / 0 | 27.50 / 27.46 |
| 1.0 | Compression | 22,232.5 | 0.788 | 1.291 / 1.289 | 42.69 / 41.20 | 42.69 / 41.20 |
| 1.8 | Ordinary strike | 22,382.2 | ≈0 | 2.808 / 2.765 | 0 / 0 | 123.48 / 124.96 |
| 1.8 | Compression | 39,551.1 | 1.381 | 2.277 / 2.272 | 279.64 / 279.43 | 279.64 / 279.43 |

The 0.5 m/s control stayed elastic on the 120 Hz screen. The other rows use
the 245,760 Hz refinement. See [all command grids and both spins](results/pairs.csv).
At 120 Hz, the ordinary low-spin approach gave 44.65 / 42.85 µm at 1 m/s
and 284.35 / 284.23 µm at 1.8 m/s. Its paired test gave identical readings.
The ordinary high-spin approach gave 27.94 / 27.58 and 126.76 / 125.67 µm.

Release means the end of the bulk contact load. For the strike this is the
projection instant. Its normal restitution target is zero below the 2 m/s
cushion. The near-zero opening speed provides no guarantee of a gap. The
nominal internal impulse still has exp(−5) of its tail at 125 ms. For
compression, release is the accepted geometric exit at 62.781 and 62.854 ms
on the two finest-grid cases. We stop at release + 125 ms for each route.
There was one collision and one resolve per run. No pressure handoff,
clearance trial, discarded pressure interval or extra strike occurred.

## First divergence and energy

The ordinary projection changed velocity immediately. Four calls per ship
reached `Strike::transmit`. The pressure path began with zero impulse and
kept integrating force through the turn from closing to opening. The
difference in bulk impulse precedes any material change. In the refined
runs the target first took permanent set before the pilot on both paths.

| Speed | First set on strike (ms) | First clip of pulse work (ms) | First set in compression (ms) |
|---:|---:|---:|---:|
| 1.0 | 8.549 / 8.020 | 9.196 / 34.969 | 12.724 / 12.687 |
| 1.8 | 6.531 / 6.014 | 9.196 / 35.140 | 8.374 / 7.878 |

Times are the first accepted observations after contact. The finest
command spacing is 4.07 µs. The 120 Hz screen sometimes groups both
onsets into one observation. The ordering is stable from 15,360 Hz onward.
Clipping begins after first set. It limits internal excitation and leaves
the earlier bulk impulse intact.

| Speed | Strike budget per ship (J) | Signed work on frames (J) | Lost pulse energy (J) | Applied internal impulse (N·s) | Compression work on frames (J) | Pad loss for pair (J) |
|---:|---:|---:|---:|---:|---:|---:|
| 1.0 | 3,108.80 | 1,328.08 / 1,179.48 | 1,780.72 / 1,929.32 | 10,626.0 / 11,890.3 | 637.37 / 531.83 | 1,188.40 |
| 1.8 | 10,072.08 | 4,383.01 / 3,898.41 | 5,689.07 / 6,173.67 | 19,346.3 / 21,447.2 | 2,382.90 / 2,022.12 | 3,886.09 |

Each strike budget equals signed pulse work plus loss plus remaining
credit within 10⁻⁶ J. Credit was exhausted by the endpoint. Frame work is
the change in elastic plus vibration energy, plastic work and accumulated
damping. This agrees with the strike's signed work within 10⁻⁵ J. Pressure
uses the contact forces directly and deposits no pulse credit. Its event
loss includes pad loss, plastic work and damping through release. The
strike's reported loss already includes the budget available to each frame.
Adding that budget a second time would double count.

At release the loss in relative axial kinetic energy, using reduced mass
and measured speeds, agrees with event loss plus stored frame energy within
0.00046 J. This is an axial consistency check in orbit. It omits transverse
motion, spin energy and external gravity work. Each measured impulse vector
matches its signed event vector within 10⁻⁷ N·s. We integrate the moment
about each moving ship center, including the pressure couple. Its norm
stayed below 0.0035 N·m·s and the change in intrinsic angular momentum
agreed within 10⁻⁶ N·m·s. These checks do not certify global orbital energy.

## Equal input at the member

The [history replay](replay.rs) isolates the frame response. It clones the
pre-resolve structure and fuel and holds the measured initial body rate
fixed. Every replay covers 125 ms from contact. The controls supply the
same member impulse vector and moment about its load center as the
ordinary strike, with the same initial joules per ship. They debit positive
work without restoring credit on unloading. For this comparison unspent
credit stays available. Every matched history retained at least 106 J and
none clipped. Equal available work allows different work absorbed by
the frame.

| Speed | Measured pressure shape scaled to strike impulse (µm) | Normalized 25 ms exponential (µm) | Exponential also matched in time centroid (µm) |
|---:|---:|---:|---:|
| 1.0 | 0 / 0 | 31.75 / 28.15 | 18.54 / 15.60 |
| 1.8 | 44.18 / 42.66 | 135.28 / 126.78 | 103.26 / 96.45 |

**The ranking reverses once total impulse is equal.** The pressure shape
at 1 m/s reaches only 0.727 / 0.725 of yield. Even after matching the time
centroid the exponential reaches 1.417 / 1.361. The live pressure path
produces more set because its rebound transfers a much larger impulse.
The history alone at the smaller impulse favors more set from the pulse.
These are input controls on the existing material law, without feeding
their loads back into the vehicle trajectories.

The [replay table](results/history.csv) includes six histories per side on
15,360 and 30,720 Hz grids. The example values above use 30,720 Hz.

- `accepted` replays each measured pressure load and local torque directly.
  It recovers peak section ratios within 10⁻⁸ and retained travel within
  10⁻¹⁰ m of the corresponding vehicle run. Pulse credit fields are blank.
- `native` applies the original exponential tail with credit expiry.
  It reproduces peak ratio, set and applied internal impulse within 0.1%.
  The fixed rate and regular material grid omit the live sweep boundaries.
- `free` carries unspent credit without expiry at the original amplitude.
  At 1.8 m/s this raises pilot set from 123.39 to 133.41 µm and leaves
  target set at 124.99 µm. The same budget still caps available work.
- `shape` uses the measured normal impulse in each accepted interval
  divided by its total. After release the weight is zero.
- `exp` uses successive exponential drops normalized over the same window.
  `centroid` multiplies these weights by exp(βt) and renormalizes, solving
  for β by bisection so the weighted midpoint time agrees with `shape`
  within 10⁻¹² s. It moves from 24.152 ms to 28.150 or 28.001 ms.

The last three distribute both member vectors using those scalar weights.
Their measured differences from the target vectors were below 1.2 × 10⁻¹⁰
N·s and 1.7 × 10⁻¹⁸ N·m·s. The two replay grids agreed within 0.018% in
peak section ratio and 0.031% in nonzero set for these three. Peak input
force moved by up to 1.32%. The columns `offered_j` and `applied_j` are
impulse magnitudes, `offered_m` and `applied_m` are member moment integrals,
and `delta_j` and `delta_m` are vector error norms against the strike.
Time is in seconds, set in meters, force in newtons and energies in joules.

## Entry, controls and refinement

[The private observer](observer.rs) uses
`fleet_fixture::closing_pair([500, 50], speed)`, with no bystanders,
SAS or RCS. Initial angular momenta are Iω in world axes for the same
positive X roll. A single long 10× request in the pilot run returned before
a hit. The reported runs use 1× requests at 120 Hz to stop exactly on the
event. Every intervening request reached its target without a limit.
Both actual rates projected onto the normal matched the requested rates
within 10⁻¹² rad/s. Each roll angle matched rate times elapsed time within
10⁻⁹ rad. Actual closing speeds were 0.500062, 1.000031 and 1.800017 m/s.

The [four witnesses](results/witnesses.csv) were distinct, shared one
feature pair, and averaged within 0.22 µm of both axes. Both ships loaded
slot 0. The local test saves the pre-resolve world, clearance index,
constraints, elapsed step and sustained flag. It rebuilds the ordinary
resolve and checks the event, poses, motion and pending work against live
flight. The paired resolve uses identical prepared witnesses. Only its
first `Workspace::start_compression` may skip the spin rejection. The
threshold itself, `can_sweep_rebound`, face, slip, tilt, step, clearance
and neighbour guards are unchanged. The two spin values advance their
own poses. Causal comparisons use clones at one spin, never a substituted
pose from the other approach.

The observer counts accepted pressure steps after the state swap. Pulse
weights and clipping counts travel with the trial stress and are added
only on accepted samples. In [pairs.csv](results/pairs.csv), `ordinary`
and `skip` name the requested test arms. The `route` field reports what
ran. `pressure_N` is the peak interval-mean normal force. Its zero on
a strike indicates no pressure solve. The instantaneous projection has
no finite peak. `load_ratio` is the frame's maximum section utilization.
`J_Ns` and `M_Nms` refer to the bulk impulse and moment about that ship.
The internal columns integrate the applied member load and torque after
work limiting. `nominal_tail_Ns` is the unscaled requested remainder.
The revision check includes a redundant cut even if no piece detached.

We applied the [T04 refinement checks](../../../design/validation.md#t04--shared-loaded-cut-fixture)
to the two high-spin cases with irreversible differences. These are
self-convergence checks on game vehicles. The synthetic T04 ladder has
a different load law and its own independent reference.

| Maximum relative difference | 120 vs 245,760 Hz | 122,880 vs 245,760 Hz |
|---|---:|---:|
| Peak pressure force | 0.969% | 0.0073% |
| Bulk impulse | 0.054% | 0.000041% |
| Peak section ratio | 1.073% | 0.0041% |
| Applied internal impulse | 0.971% | 0.0058% |
| Permanent set | 4.588% | 0.037% |
| Plastic work | 4.618% | 0.043% |
| Damage fraction | 6.260% | 0.050% |

[Unrounded comparisons](results/relative-errors.csv) use the finest
grid as denominator. The two finest steps are 8.138 and 4.069 µs.
The 2% criterion for peak loads and impulse passes, as does the 0.1%
refinement check. Applying 2% to all irreversible quantities would fail.
This screen cannot establish a general safe spin cutoff, off-axis behavior,
or which contact law best represents physical materials.

## Reproduce

Use a clean Mac worktree with the archived source commit available and
unchanged `content`, `native` and `examples` inputs. Choose an unused run
name. [The runner](run.py) installs the observer in a disposable source
copy, checks every replacement site and forces a fresh crate build under
the shared lock. It checks the manifest, test binary and source paths,
then pins the test executable before releasing the lock. Commands use
private home, XDG and temporary directories. No desktop or timing run
is required.

```sh
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
d=benchmarks/encounters/spin-entry
run=repeat
m="dist/14-spin-entry/$run"
python3 -B "$d/run.py" build "$run"
python3 -B "$d/run.py" exercise "$run"
python3 -B "$d/test_check.py" "$m"
python3 -B "$d/check.py" "$m"
diff -ru "$d/results" "$m/results"
```

The three original tests for pressure through rebound, a second strike
and contact work all passed. Seven [negative checks](test_check.py)
reject changed witnesses, late jams, extra handoffs, unaccounted work,
unequal budgets, moments and time centroids. The 120 and 30,720 Hz repeats
matched all 336 and 136 parsed records respectively. All 240 shared
records from the earlier 120 Hz observer matched after adding the
material counters. A 7,680 Hz replay pilot failed the interval check.
Its 130.2 µs command contained a 104.2 µs pressure step. The two matched
grids above check every actual step against its requested interval and
abort on any such mismatch.

Raw logs, failed pilot diagnostics, original pin receipts, the measured
executable, reruns and tables remain under
`wt-dee7eef1-bd7/dist/14-spin-entry/` (72,493,341 bytes). From that
directory run `shasum -a 256 -c SHA256SUMS` to verify 40 files. The
measured executable at `measure/tests` has SHA-256
`12a6ae041267549d6a7a9c2a65cc89df84eff9ee21538ddda3cf546e6138002a`.
The manifest has SHA-256
`40cbbf6a897b2f3857c5170739b2b24907665a9884703c2cb5d2e76dbd1f32f8`.
Only the final executable was retained. The earlier pilot executables were
removed once idle.

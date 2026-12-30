# Hard-impact work on branching frames

`21-pulse-reference` checks the 25 ms elastic work estimate and the budget
that actually reaches the contact pulse, tank and rotating hull. These are
untimed headless tests. The game uses none of the reference calculations.

## Reproduce

Set `BASELINE` to a checkout of `517a4c4c` or `3ac146a2` and `TRIAL` to
`benchmarks/encounters/pulse-tree/` from `14-pulse-tree`. The tested patch has
SHA-256 `29b3ee63dff8b743750ca167df7576b6528be4ff217451faca8a3d195ded66ba`.
Run these commands on the project Mac from the checkout containing this directory.

```sh
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
python3 -B benchmarks/encounters/pulse-reference/run.py baseline "$BASELINE"
python3 -B benchmarks/encounters/pulse-reference/run.py candidate "$BASELINE" \
    --patch "$TRIAL/candidate.patch"
```

[The runner](run.py) copies the selected Rust sources into a temporary
directory under this checkout’s `dist/21-pulse-reference/`. It adds a test
module to each of two existing test files and passes the new recovery
flag on the candidate. It links the source checkout’s assets, isolates
the test home, takes the shared Cargo lock, touches the private library
root and runs the tests before releasing the lock. It removes the private
copy on exit. The patch applies only inside that copy. For a candidate
checkout with the patch already applied, pass that checkout in place of
`"$BASELINE"` and omit `--patch`. Keep the source and assets unchanged
during the run.

## Independent calculation

[The dense reference](dense.rs) uses the game’s baked member masses,
inertias, centres, joint sockets and six-axis compliance laws. It keeps
one unknown impulse per socket axis and six extra unknowns for free rigid
motion. For member rates v, socket impulses q and rigid twist u, it solves

```text
 M v + Bᵀ q + M R u = J
 B v − C q / β      = 0
 Rᵀ M v             = 0
 β = 0.025 × (0.025 + 0.0015) s²
```

B maps member rates to relative socket motion. C is socket compliance.
R maps a twist about the origin to each member. J is the original applied
impulse and couple on each member. The last row enforces zero internal
linear and angular momentum. For an exponential pulse J exp(−t/T)/T
on a resting linear frame, total internal work is the dot product of
J/T with the Laplace transform of internal velocity at 1/T. There the
transformed load is J/2, and the transformed velocity is Tv/2 for the
solution above.

Pivoted Gaussian elimination uses the full
mixed matrix without the runtime stiffness inversion, mass projection,
tree factorization or iterative solver. Check every equation and compare
½ Jᵀv to ½ (vᵀMv + qᵀCq/β). This work estimates a split. Its magnitude
need not equal the mechanical loss of the actual collision.

The one-member and uniform translation checks give zero. Two free 2 kg
masses with a 200 kN/m spring and 16 N s on one give 64/(2 + 400000β) J.
For a larger test, keep the 19 tree links of the [T04 ladder](../../../src/ladder.rs).
Add 0.75 × (slot modulo 5) kg to each cube. Strike slots 19 and 6 with
(60, −35, 19) and (−7, 20, 1) N s plus (3, 8, −4) and (−2, −3, 5) N m s.
The work is 359.69034224 J. Reverse both loads, double them and exchange
the order of the sibling branches. Work must be unchanged by sign and
order and quadruple under doubling. A redundant rung, an active wall
or a nonfinite input must leave these failed estimates unresolved.

Prior free vibration adds a signed contribution to the work done by the
new pulse. The same Laplace transform with initial member rates v₀ and
socket strain e₀ gives vᵀMv₀ − (T/β) qᵀe₀. Strain is the relative socket
displacement after removing the oriented plastic set. In the two-mass
example, initial rates of +0.5 and −0.5 m/s along the load and 1 mm
extension add 1.5 times the resting work. Reversing both makes the total
negative. This diagnostic omits older pending forces, external loads,
changes of contact and further yielding.

## Contact checks

[The contact tests](contact.rs) infer member wrenches from changes in
bulk linear and angular momentum, including the arm from the mass centre
to the hit member. Both sides use dry tanks. All approaches close at
50 m/s with 0.5 m transverse offset. Tests compare momentum about a
common origin and the change in translation and spin energy against the
collision record.

### Opposed lower ends

Place a single contact halfway between the two end axes. Only the first
stack carries two GR1 units. This isolates the actual impulse, delivery
and folding code at zero elapsed time. Repeat with body order reversed.
Measure both the first visible axial stroke and work paid for present and
future travel. The sum of both sides’ fold payments and remaining pulses
must equal the recorded loss plus the spin energy change caused by the
altered inertia. The wear score is a damage rating and contributes no
additional joules.

| Tanks on branched / other side | Other gauge | Gross loss (J) | Other side’s paid fold (J) | Other side’s pending work (J) | First stroke there (mm) |
|---|---:|---:|---:|---:|---:|
| 2 / 1 | 100% | 197,938.57 | 0 | 0 | 0 |
| 12 / 1 | 100% | 270,783.51 | 130,764.33 | 4,627.42 | 21.56 |
| 12 / 2 | 100% | 525,687.21 | 260,151.07 | 2,692.53 | 21.56 |
| 12 / 2 | 200% | 793,444.98 | 391,989.65 | 4,732.84 | 21.56 |
| 12 / 3 | 50% | 536,508.19 | 266,810.59 | 1,443.50 | 21.56 |

A successful estimate against a singleton already gives the singleton
zero work on the baseline. An isolated tank has no internal elastic mode
but can still crush. The first row records that existing limitation. In
the other four cases the iterative solve on the long branch fails. The
guard kept the equal split there. For the 200% gauge example,
an unrestricted elastic ratio would allocate 444.079 / (7789.560 + 444.079)
of the loss to the stiff side. Its entire budget would be 42,794.22 J,
less than one ninth of the work that went into its fold on the baseline.
The calculation bounds the available budget. It makes no prediction
about the final stroke.

### Opposed upper caps

Start both stacks with two GR1 units attached to their first tank. Use
the normal sweep with 4 cm of clearance. The pilot and a released assembly
meet after 0.8 ms. Advance a separate no-contact copy to the event time
to subtract free motion before reconstructing the two wrenches. Reversing
the setup can change the selected witnesses. Check each against its own
dense answer. Separately hold a two-point patch fixed, exchange body IDs
and reverse the two rows. The two pushes are 10 and 20 kN s, respectively
0.125 m left and 0.5 m right of the first axis. The combined centre of
pressure lies 7/24 m right of that axis and 5/24 m left of the other.

| Tanks on first / second side | First dense (J) | Second dense (J) | Loss (J) | Baseline first share | Trial first share |
|---|---:|---:|---:|---:|---:|
| 12 / 3 | 8,881.07 | 1,086.20 | 748,047.76 | 50% | 89.1023% |
| 3 / 12 | 1,073.93 | 9,040.78 | 748,335.59 | 50% | 10.6176% |
| 16 / 8 | 50,675.65 | 23,573.55 | 1,663,189.69 | 50% | 68.2508% |
| 8 / 16 | 23,483.66 | 50,830.95 | 1,663,244.46 | 50% | 31.6003% |

At the fixed points the independent works are 8,350.90 and 1,224.85 J.
The trial gave the first ID 87.208868% or 12.791132% after exchanging
the bodies. Reversing the two rows left those fractions unchanged.

For each sweep the two remaining pulse budgets must sum to the mechanical
loss within 10 µJ. On a clone of the first frame, apply that pulse for
one 1/960 s material interval with external loads and spin removed.
Check the loss of the reserve against the reported pulse work and loss.
The work must cover strain, vibration, damping and irreversible deformation.
For 12 / 3, both builds transferred 1,902.93 J with 1.241 mm of flex.
For 16 / 8, both transferred 8,712.94 J with 2.792 mm of flex. Neither
interval had plastic work. The trial changed the reserve after the first
interval from 356,934.49 to 637,501.24 J and from 789,299.65 to
1,080,456.71 J respectively. The later breakup remains a separate question.

### Recorded Saturn V contacts

Use the six original pre-balance snapshots produced by the
`14-pulse-tree` capture script. Set `OBS` to its `observed` directory.
Run this from Bash or zsh after the shared target setup above.

```sh
python3 -B benchmarks/encounters/pulse-reference/run.py candidate "$BASELINE" \
    --patch "$TRIAL/candidate.patch" \
    --pair "$OBS"/trial-parked-500-181/side-{0,1}.bin \
    --pair "$OBS"/trial-parked-250-181/side-{0,1}.bin \
    --pair "$OBS"/trial-fly-120-1200/side-{0,1}.bin
```

Each pair represents the first changed patch in one trace. Each file
holds the original structure, row index, fuel masses and member wrenches.
Compute the dense answer before making either call to the game. Check that
at least one original estimate failed, that any successful estimate is
unchanged and that both trial results agree with the independent solve.
The runner prints input and test binary hashes. Without `--pair` it omits
the snapshot test.

| Trace | Time (s) | Members | Dense resting works (J) | Dense first share |
|---|---:|---:|---:|---:|
| Parked 500 | 0.018687239 | 21 / 21 | 399,904,944,759.30 / 400,231,227,958.35 | 0.499796107706 |
| Parked 250 | 0.020681675 | 21 / 21 | 100,972,885,927.21 / 101,054,857,764.58 | 0.499797127276 |
| Fly 120 | 10.544958610 | 2 / 15 | 28.47 / 335.72 | 0.078168428084 |

All three shares agree with the trial within 2 × 10⁻¹⁵. On both parked
pairs each original solve failed at the fairings. The new ratios moved
28.76 and 7.18 MJ of the initial allowance from the first body to the
second. This is before the fairings shed. Both had zero pending work and
inactive vibration flags. The first body still had elastic preload.
Allowing its initial strain to relax without sustained loads adds
−78.17 and −8.11 MJ to its respective linear work. The second body's
corresponding terms are zero. These are sensitivity checks only.

In flight the two-member solve already succeeded and the 15-member solve
failed. Both frames were moving internally. Including free motion alone
changes the signed works to −1,212.51 and +1,351.57 J. The existing
31.32 and 171.27 MJ pulse reserves have no recorded wrench histories in
these snapshots. Their contributions cannot be inferred from the reserves.
The active row also already reported a 3.388 m penetration witness on
the baseline and trial before the split. This is one contact witness in a
breakup. No continuous hull-overlap bound follows from it.

The reference verifies the resting estimate only. It gives no basis to
deploy the trial for already loaded frames or to infer improved fracture
from a closer elastic ratio.

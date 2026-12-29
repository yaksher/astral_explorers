# Independent checks of the Metal collision and collapse pilot

Task `23-metal-checks` uses local SI fixtures and Python double-precision references. The checked solver runs on an Apple M3 Max. All captures use the trace path with device readback. The control programs use the standard library and import no engine implementation. These are correctness observations. [Input cases](controls.py) · [Tolerances](protocol.md) · [Analytic solutions](reference.py)

## Revised GPU version

**66 of 66 discrete controls passed on Metal.** V2 reports gravity integration work and damper losses separately. At rest the support work and gravity error are equal, so both corrected residuals are zero. The recorded support work cannot be treated as heat or material damage. Over the full set, the largest discrepancy in the independently reconstructed energy ledger was 0.981 parts per million of the declared scale. Every published depth matched an independent all-pairs and plane check to 10 µm. [V2 program IDs](v2/inputs.sha256) · [Full results](v2/summary.csv) · [Raw traces](v2/traces.tar.gz)

| Three-body symmetric collision | 16 subdivisions | 32 subdivisions | 64 subdivisions |
|---|---:|---:|---:|
| V1 final overlap, µm | 327.41 | 324.25 | 121.95 |
| V2 final overlap, µm | 2.50 | 2.44 | 0.89 |

The revised solver uses 24 iterations by default. Both order checks still matched exactly. For the crush pair at 64 subdivisions, the GPU reported 33.55404 J of viscous loss and 22.22969 J of numerical loss. Independent scalar predictions were 33.55403 and 22.22972 J. Permanent shortening remained 9.6743 mm at 64 subdivisions, **29.60% below the continuous target**. The control result establishes agreement with the chosen discretization. A converged physical damage response remains an open requirement. [Material derivation and comparison](#discrete-agreement-and-material-error)

### Saturn geometric coverage

An independent straight-line check of every stationary target sphere predicts the full-rank coarse vehicle's closest clearance as +394.67936 mm at bead 91. The same radius-0.25 m, 500 m/s probe on the finer vehicle should hit bead 168 at 12.290551123 ms. The engine owner's four-tick device captures gave uninterrupted travel on the coarse model and first contact at 12.290550395 ms on the fine model, 0.728 ns early. The probe travels between sampled beads on the coarse surface. This is a geometric coverage gap even with exact sphere detection. These two controls test first-hit geometry separately from the 66 small controls. [Inputs from 5f614cce and raw v2 captures](v2/probes.tar.gz) · [Independent check](probes.py)

## First GPU version

**64 of 66 controls passed.** Both resting checks failed the energy criterion. All 66 processes returned their complete tick sets with a Metal device identifier. Initial sandbox launches reported no Metal device and exited before simulation. The measurements here use the same binary with device access. [Device and program IDs](v1/inputs.sha256) · [Results, including failures](v1/summary.csv) · [All four CSVs and run logs per case](v1/traces.tar.gz)

The stationary bead at y = 0.25 m had no velocity or change of potential energy over 1 s. Its 960 and 3,840 upward support impulses together canceled exactly the downward gravitational momentum to the accuracy of the trace. The solver charged 0.052083344 and 0.013020839 J of contact loss at 16 and 64 substeps. Each gravity kick injects ½m(gh)² into a stationary bead immediately before support cancels it. The physical motion gains no energy. The v1 energy account exceeds its 2.5 J starting value by 2.08% and 0.52%, breaching the 0.1% gate. The `gain_j` column measures excess **accounted** energy, including all booked sinks. The solver's negative residual equals the excess. Residuals for the gravity-driven return were +0.00683, −0.00173 and +0.00172 J.

- The opposed 10 km/s spheres touched at 0.950000 ms. The offset pair touched at 0.960000 ms. Across isolated straight shots, the largest timing error converted to relative travel was 0.00271 mm. The shallow case's final position differed by up to 0.2601 mm. Tangency, the 1 mm miss, initially separating motion and the two trajectories crossing at different times produced no contact. The moving floor shot contacted at 9.75 ms and kept its tangential velocity.
- The triangular panel has 0.25 m radius beads 0.4 m from its centre and only distance bonds between them. A projectile of radius 0.04 m crossed its interior with 0.11 m radial clearance at 5 ms. The translated shot hit a represented bead at 4.42 ms. The first result exposes open space between beads. An accurate sphere sweep cannot make that surface watertight.
- Both offset and simultaneous node permutations preserved every exported position and velocity component after the labels were restored. The three-body impact accumulated 100 N·s per outer bead to within 0.000004 N·s. The first coupled response retained 0.77073 m/s of closing speed. Later corrections left 0.327, 0.324 and 0.122 mm final penetration. A nearly correct final impulse alone conceals this drift.
- Across all controls the largest linear and angular momentum residuals were 7.63 and 2.63 parts per million of their [declared scales](protocol.md), with external support and gravity included. The largest normalized discrepancy between the independent energy ledger and the published residual was 1.50 × 10⁻⁸ or less.

## Discrete agreement and material error

| Observable | 16 substeps | 32 substeps | 64 substeps | Continuous axial reference |
|---|---:|---:|---:|---:|
| Permanent shortening, mm | 2.1613 | 6.5861 | 9.6743 | 13.7413 |
| Plastic work, J | 5.5555 | 17.5113 | 25.2154 | 34.3534 |
| Tensile failure time, ms | 2.08333 | 1.04167 | 1.04167 | 0.85955 |
| Tensile release, J | 1,495.59 | 751.13 | 824.97 | 625 |
| Brittle compression release, J | 1,678.51 | 2,086.46 | 634.06 | 625 |
| Former neighbours collide, ms | 4.76725 | 4.51116 | 3.93614 | 3.86195 |

For the damped compressive pair the initial relative speed is 18 m/s, reduced mass 0.5 kg, stiffness 125,000 N/m, damping ratio 0.1, and yield displacement 0.02 m. The continuous damped sine reaches yield at 1.26570 ms. During plastic flow the resisting force is 2,500 N plus viscous damping. Integrating the resulting first-order speed equation to zero gives a permanent set of 13.74135 mm. The remaining elastic rebound never reaches a second yield. The synthetic suite cross-checks the limit with 1 and 0.5 µs steps. [Continuous calculation](material.py)

The discrete reference eliminates centre-of-mass motion, solves the scalar backward Euler endpoint, and integrates the force released at fixed length on shortening. The actual 81 J run at 64 subdivisions spent 25.2154 J on plasticity. The reference accounts for another 33.5540 J of viscous work and 22.2297 J of numerical damping. The GPU reproduced the discrete shortening within 0.1 µm at every tested subdivision, while the finest run still undershot continuous set by 29.60%. The elastic control kept its 1 m rest length. The undamped oscillator lost 0.1613 / 0.1014 / 0.0573 J out of 0.25 J in 0.1 s, consistent with the discrete normal mode.

For fracture the continuous reference solves the undamped sine for first threshold displacement, then propagates the released particles freely. Discrete fracture at the first over-threshold endpoint overshoots the 625 J energy, sometimes by more after halving the step. In the brittle control the previously linked particles became eligible for contact after rupture and collided exactly once. The discrete first-contact times agreed to within 0.002 µs. The discrepancy against the continuous times reflects the earlier bond evolution and release. These results leave material convergence open.

## Replay

From this directory, Python 3.11 or newer can reproduce the audit entirely from the archived raw files.

```sh
python3 -B -m unittest -v
python3 -B material.py
mkdir -p ../../../../target/verify-v1
tar -xzf v1/traces.tar.gz -C ../../../../target/verify-v1
python3 -B run.py ../../../../target/verify-v1
cmp v1/summary.csv ../../../../target/verify-v1/summary.csv
python3 -B compare.py ../../../../target/verify-v1
```

The v1 audit deliberately exits 1 after collecting the two energy failures. The exact CSV comparison and permutation checks run separately. The synthetic tests exercise corrupt clocks, motion, labels, missing and duplicate impacts, hidden work, invalid bond transitions, and device mismatch. They never contribute GPU observations. To regenerate the small inputs run `python3 -B controls.py`. For a fresh untimed capture with an engine build, run `python3 -B run.py NEW_DIR --solver /path/to/solver` with the matching `advance.h` beside the executable. Pass `--backend cpu` only for an explicitly labelled CPU control. Retain the device captures separately.

For v2, use a new extraction directory and the following checks.

```sh
dest=../../../../target/verify-v2
mkdir -p "$dest"
tar -xzf v2/traces.tar.gz -C "$dest"
tar -xzf v2/probes.tar.gz -C "$dest"
python3 -B run.py "$dest"
cmp v2/summary.csv "$dest/summary.csv"
python3 -B compare.py "$dest"
python3 -B probes.py "$dest/saturn-coarse-probe.scene" "$dest/saturn-coarse-probe"
python3 -B probes.py "$dest/saturn-fine-probe.scene" "$dest/saturn-fine-probe"
```

# Air load checks

Run from the project root with the default Kestrel.

```sh
cargo test --locked --lib t07_ -- --nocapture
cargo run --release --locked --example wind_tunnel > target/wind.csv
cargo run --release --locked -- --mission
```

## Short fins

A mirrored pair has 1.6 m of exposed span and 1.6 m² of planform after omitting the body gap. This defines an aspect ratio of 1.6 **for this comparison**. Each panel has a 1.2 m root chord, 0.8 m tip chord and 0.4 m leading-edge sweep. A strip gets the air velocity at its own pressure center, including spin and hinge throw.

[NACA RM L52G18](https://ntrs.nasa.gov/api/citations/19930087204/downloads/19930087204.pdf#page=4), printed pp. 3–4 and Fig. 2, reports rectangular NACA 0012 wings at low speed. At a chord Reynolds number of 3 million the smooth wings of aspect ratios 1 and 2 gave lift slopes of 0.029 and 0.044 per degree at zero incidence, at Mach 0.11 and 0.08 respectively. The report includes support interference. The game has tapered panels next to a body, and does not simulate transition or Reynolds effects. This is an approximate scale for attached lift. It provides no validation for the rocket, drag, stall or transonic flight.

The interpolation target for the pair is 0.038 per degree. Project normal and profile forces onto the lift axis and difference at ±0.05°. At both reference Mach values the model gives 0.03806 per degree, down from 0.04950. The normalized angle is the sine of incidence divided by its value at stall. A polynomial in its square lowers the response near trim and preserves the value and zero derivative at the peak. As a separate visual check against the curves in Fig. 2, the model gives lift coefficients of 0.157 at 4° and 0.336 at 8°, within the approximate range spanned by the two wings. The model drops after its authored peak even in regimes where a short wing may continue gaining lift.

## Whole craft

Freeze the launch configuration and the remaining upper stage at full propellant and 10 km above Vale. Use still air, 288 K initial skin, no spin and no thrust. Sweep −20° through +20° every 2°, first clean, then full negative and positive pitch throw where available, then with gear down and fins neutral. Each row of the 756-sample CSV records the flow, wrench about the mass center, pitch derivative, stall bits and absorbed power. Reynolds number is per metre, using the game viscosity. All rows are marked as extrapolations.

| Mach | Re per metre × 10⁻⁶ | Axial drag (N) | Pitch derivative at 0° (N·m/rad) | Peak fin normal coefficient | Peak incidence |
|---:|---:|---:|---:|---:|---:|
| 0.3 | 1.167 | 1,300 | −11,571 | 0.628 | 16° |
| 0.8 | 3.112 | 10,295 | −84,563 | 0.596 | 14° |
| 1.0 | 3.890 | 19,416 | −139,341 | 0.539 | 12° |
| 1.2 | 4.668 | 27,975 | −194,437 | 0.522 | 12° |
| 2.0 | 7.780 | 65,851 | −458,174 | 0.511 | 14° |
| 5.0 | 19.450 | 375,466 | −1,974,751 | 0.377 | 16° |

The drag and derivative columns use the whole launch vehicle with neutral fins, roll zero and folded gear. The last two columns come from the separate `t07_mirrored_fins` sweep in a fin plane at density 1.225 kg/m³ and sound speed 340 m/s. Normal force uses only the fin set and the area of the loaded opposing pair. Its sampled peak can lie between the 2° samples. The complete wet stack restores through 8° in that plane and overturns at 20°. An isolated fin peak does not predict loss of whole-vehicle stability.

`t07_frozen_wind_sweep` adds 45° and 90° roll. Normalizing SI components by dynamic pressure, maximum mirror and per-site reconstruction residuals were below 6 × 10⁻¹⁵. At Mach 0.8 and zero incidence, drag fell to 4,983 N after staging and rose to 12,772 N on the upper stage with gear down. `t07_flexed_stack` compares every site including off-axis couples and absorbed power against a new geometry bake and a direct wake query after moving the fin mount, a booster and the nose.

## Temperature histories

Use `cargo test --locked --lib t07_entry_history -- --nocapture` for the coupled flight. The single Aster pod starts 65 km above Vale with zero throttle. Velocity components are relative to rotating air. The run ends after 150 s. Peak power and absorbed energy refer to the pod. Each step checks positive input against 40% of local drag work.

| Horizontal / downward speed (m/s) | Update rate | Peak (K) | Peak input (MW) | Absorbed (MJ) |
|---|---:|---:|---:|---:|
| 2,200 / 450 | 60 Hz | 787.556 | 10.294 | 305.375 |
| 2,200 / 450 | 120 Hz | 787.542 | 10.293 | 305.361 |
| 2,200 / 450 | 240 Hz | 787.535 | 10.293 | 305.357 |
| 2,900 / 800 | 60 Hz | 1,154.047 | 23.392 | 552.334 |
| 3,600 / 1,250 | 60 Hz | 1,555.795 | 53.568 | 837.619 |

For the slowest entry, the largest difference across six samples at 25 s intervals fell from 0.0620 K to 0.0310 K on successive halvings of the time step. The 60 Hz and 240 Hz peaks differ by 0.021 K. The input model uses the local airspeed, a radius and density factor and a recovery temperature above ambient of 0.000445 times speed squared in SI. A surface hotter than recovery stops absorbing drag heat. The cap and the speed dependence are game parameters.

### Independent radiation check

Run `cargo test --locked --lib t07_radiation -- --nocapture` for the [P4b](../../research/reports/P4.md) virtual pulses and a hot coast. One 1 m² store has a capacity of 10,000 J/K, emissivity 0.8, radiating into a 288 K background with zero convection. From 300 K the shallow schedule delivers 25 kW for 10 s, rests 30 s, and repeats the 10 s pulse. The steep case supplies 100 kW for 5 s. Each deposits 500 kJ. The coast starts at 2,000 K and receives no input for 120 s. The fixture raises the failure limit so damage cannot partition the time steps.

At each fixed input P, the reference folds the power into the equilibrium temperature A using A⁴ = 288⁴ + P/(εσ). It integrates 1/(T⁴ − A⁴) analytically, then inverts the result by bisection. The energy residual compares the change in simulated stored energy to supplied power integrated over time minus the reference net radiation. The largest temperature error is measured at every step end including all source transitions.

| Schedule | Reference endpoint (K) | Net radiation (J) | Max error at 2 s (K) | Energy residual at 2 s (J) |
|---|---:|---:|---:|---:|
| Shallow | 349.031596 | 9,684.04 | 0.0000010 | 0.010 |
| Steep | 349.900124 | 998.76 | 0.0000030 | 0.030 |
| Coast | 830.277514 | 11,697,224.86 | 0.040964 | 58.499 |

The coast formerly deviated by 20.27 K. Its measured maxima with the new slope and local subdivision were 0.0410, 0.0171, 0.00204 and 0.00025 K at steps of 2, 1, 0.5 and 0.25 s. The cold pulses and hot coast all stayed below 0.001% of external energy exchanged. `cargo test --locked --lib equal_stores_conserve` checks exponential temperature-difference decay on a 238.5 W/K attachment and removal of that link. `cargo test --locked --lib shadow_boundary` checks the 16 J shade schedule and the first crossing on a temperature plateau.

## Limits

The body uses projected face and side loads. The axial seams, partial shoulder centroids and short lateral wakes approximate shielding. There is no arbitrary closed fairing, recirculation, wing interaction solver or compressible flow field. The pressure rise near Mach 1 and the Mach dependence of fin lift and stall are gameplay curves. Values above Mach 5 hold the final coefficients. The comparison establishes symmetry, force locations and the sign of the low-angle response for this configuration. Other centers of mass, fin layouts and control limits need their own checks.

Each part has a single temperature. Radiation uses a fixed equilibrium and the baked exposed area, with no mutual view factors, eclipse model, ablation, phase change or internal gradients. Conduction follows surviving links. Moving wakes alter the drag heat source. Small deformations leave the radiating area unchanged. Flight holds incident power and fuel mass fixed during each accepted thermal interval. Damage integrates a linear temperature history within that interval. These checks measure numerical convergence and internal energy balance. Absolute temperatures, stall and survival against real entry data remain unvalidated.

## Survey wing panels

Open the Survey plane in the bay's wind tunnel, or run:

```sh
cargo test --locked --no-default-features --lib t07_survey -- --nocapture
cargo run --release --locked --no-default-features --example wind_tunnel -- examples/survey-plane.craft > survey.csv
```

The horizontal wing pair is in the **90° roll** incidence plane; the 0° plane primarily loads the dorsal tail. The CSV includes both. The mounts' small body drag is retained; the new panel load is additional. Dynamic pressure uses the local chord-normal airspeed. Two span stations see the velocity at their own quarter-chord pressure points, including body spin. Without spin both stations have the same velocity, so one evaluation at the area-weighted pressure centre gives the same force and couple. Moving surfaces mix the commanded assembly torque against the real moment arm of each panel. A failed thermal servo returns to neutral; the passive surface still produces loads.

For the Survey wing pair, the nominal exposed span is 10 m and planform 20 m² (aspect ratio 5). The low-speed trim model uses lifting-line slope `2π/(1+2/(e·AR))`, with authored `e=0.8`. It predicts 0.0731 lift coefficient per degree. The independent [NASA Glenn induced-drag relationship](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/induced-drag-coefficient/) gives `CDi=CL²/(4π)` for this pair; the regression measures the force in the flow axes, subtracts the unchanged mount load, then checks this relationship. The [lift equation](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/lift-equation/) sets the force scale. These are analytic references, not matched wind-tunnel data. Separation beyond about 16° at low Mach, the transonic pressure curve, the reverse-flow behavior and the control throw are **game choices**, not measured performance. This model has no hysteresis, mutual wing wakes or geometry-dependent aeroelastic stall.

### Configurable wing planforms

Run `cargo test --locked --lib t07_equal_area_planforms`. At 80 m/s, 6° incidence and 1 kg/m³ density, compare two 6 m panels of area 12 m² each. With zero sweep the 2 m constant chord carries the resultant 3 m outboard. The 4 m root tapering to a point carries it 2 m outboard. The rectangle produces over 4% more lift and the triangle over 2% more drag in this game model. Forward and aft sweep move the load in opposite directions.

For root chord `r`, tip chord `t` and panel span `b`, area is `S = b(r+t)/2`. The pressure line joins the local quarter chords. Its centre under uniform flow is at `b(r+2t)/(3(r+t))` from the root. For rotation, two Gauss stations weight the local velocities by their local chords. Both pressure points rotate with the visible control surface about the root quarter-chord bearing.

The [panel polar](../../src/panels.rs) assumes a mirror pair with `AR = 2b²/S` limited to 0.5–30. With `k = (r−t)/(r+t)` and `c = cos(mid-chord sweep)`, the game uses span efficiency `e = 0.8(1−0.35(k−0.2)²)c` and section slope `a = 2πc`. The finite-wing slope is `a/(1+a/(πe AR))` and induced drag coefficient is `CL²/(πe AR)`. These choices preserve the unswept Survey calibration. They approximate taper and sweep with one symmetric airfoil and omit interaction between panels.

### Matched CPU cost

Compare the part-catalogue-only parent (`a5da35c`: the **same craft**, but panel fittings have only their ordinary mount drag) with the full panel solver (`1ccca74`). Copy `examples/panel_perf.rs` unchanged into that parent. In each checkout build with `cargo build --release --locked --no-default-features --example panel_perf`; from the newer checkout run:

```sh
python3 benchmarks/air/compare_panels.py /path/to/before/panel_perf /path/to/after/panel_perf
```

Equivalent 1,024-sample cycles cover four Mach numbers, three incidence planes, three control commands and angles spanning stall. Each process runs 22 × 16 cycles, including one warm batch; 360,448 evaluations per process. Four paired runs per craft alternate order on one CPU (Linux x86-64, virtualized AMD EPYC 9V74, Rust 1.95.0, release ThinLTO). Process CPU times include startup, baking and all samples. The [raw pairs](panel-cpu.csv) also include wall-clock batch medians and a per-batch force/moment sum. The shared host's wall times varied markedly with scheduling.

| Fixed craft | Before, µs/evaluation | After, µs/evaluation |
|---|---:|---:|
| Stock Kestrel, no panels | 1.323 | 1.277 |
| Stock Survey, five panels | 0.828 | 1.089 |
| 64-part synthetic rig, 56 panels | 2.404 | 6.086 |

Medians of the four process CPU results. Survey's added wing and control forces cost about **0.26 µs** per frozen sample. The extreme panel-heavy case costs **3.68 µs** more. Kestrel's sums agree; variation is too high to claim a speedup or rule out a small slowdown. The workload includes per-member forces, cold-skin heat, mass properties and wind-tunnel bookkeeping. It excludes rendering, spinning airframes, crash dynamics and frame scheduling. These numbers are not frame times or a proof of a p99 bound.

### Uniform-flow fast path against the same panel physics

The previous baseline had **no panel physics**. To isolate the optimization without changing the model, apply [always-two.patch](always-two.patch) in a disposable checkout of `eb65034`, build both examples, then compare that reference against the unmodified version with `compare_panels.py BEFORE AFTER 8`. The patch simply evaluates both Gaussian stations even at zero spin.

For all 756 Survey rows in the wind-tunnel export, stall flags matched. From the printed decimals, force and moment components differed by at most 1.01×10⁻⁸ N or N·m; absorbed heat differed by at most 3.0×10⁻⁸ W. At the part level the independent regression spins the assembly about the panel span through its pressure center; the two sites still have identical velocities, but enter the two-station solver. This checks net and per-member wrenches, heat and stall for four Mach numbers, ten incidences and three commands with rounding tolerance. Only zero-spin uniform flow uses the midpoint path; arbitrary spin still evaluates both sites.

[Eight interleaved equal-physics pairs](panel-uniform-cpu.csv), same workload and hardware: Survey went from 1.425 to 1.135 µs/evaluation, with a median paired CPU reduction of 20.8% (range 10.8–27.8%). The 56-panel rig went from 9.686 to 6.173 µs/evaluation, 36.1% less CPU (range 33.9–39.6%). All eight pairs favored the midpoint on each panel-bearing craft. The no-panel control varied in both directions. These are wind-tunnel CPU results, not live-spin or frame-rate improvements.

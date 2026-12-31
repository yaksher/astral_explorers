# Air load checks

Run from the project root with the default Kestrel.

```sh
cargo test --locked --lib t07_ -- --nocapture
cargo run --release --locked --example wind_tunnel > target/wind.csv
cargo run --release --locked -- --mission
```

## Powered supersonic flight

The [Spear Mach 2](../../examples/sonic-jet.craft) uses a 5 m needle nose, a 1.9 m inline cockpit and three liquid-fuel barrels. The wing station carries 26% fuel and uses a 175% frame. The tail narrows to a 1.25 m engine. Swept thin sections carry ailerons on the main wings and all-moving surfaces at the tail. Three Swift wheels retract into the hull. The aircraft has no reaction wheels or engine gimbal.

```sh
cargo test --frozen --lib spear_
cargo test --frozen --lib --bin astral-explorers -- swift_gear runway_seats wheel_travel_follows hover_distinguish --nocapture
cargo test --frozen --lib stability_recovers_a_bank
cargo run --frozen --release --no-default-features --example supersonic -- target/spear.kmr
cargo run --frozen --release --no-default-features --example supersonic -- --cruise target/cruise.kmr
cargo run --frozen --release --no-default-features --example supersonic -- --high-cruise target/high.kmr
cargo test --frozen --no-default-features --example supersonic -- --include-ignored --nocapture
cargo run --frozen -- --capture target/spear.png recording target/spear.kmr --tick 5400 --aero
cargo run --frozen -- --capture target/wheels.png hangar --craft examples/sonic-jet.craft --legs 1.2
```

[The flight](../../examples/supersonic.rs) starts on the runway. It engages Stability, opens the throttle, pitches up at 95 m/s and releases the stick at 11°. Above 30 m it retracts the gear. On the cold engine at `281eab45`, horizontal speed reached 95 m/s at tick 250 and pitch reached 11° at 313. The [fixed gear test](../../tracker/31.md#spear-rotation-after-turbine-startup) holds two ticks longer and retracts at 399. For the pilot exercise use the speed, pitch and 30 m clearance cues. The [old fixed inputs](../encounters/air-release/README.md#fixed-and-speed-triggered-spear-departures) gave insufficient clearance.

On the speed and pitch cues the plane crossed Mach 1 at 15.83 s and Mach 2 at 85.98 s. After five seconds above Mach 2 it was climbing through 7,468 m above sea level with 55.3% fuel. Peaks were 4.72 g, 117.7 kPa dynamic pressure, 353.2 K in the hottest cell of the nose and 69.6% of structural yield. The replay reproduced the suspended snapshot byte for byte.

With `--cruise` the pilot switches to [fine steering](../../tracker/32.md#fine-steering-and-supersonic-cruise) and holds W until TILT reaches 89.5°. With `--high-cruise` the pilot continues the climb until 150 s and releases fine W at 88.5°. Both runs keep Stability and full throttle. Allow ten seconds for level-off and settling, then measure one minute without further inputs.

| Run | Altitude above sea level | Mach | Peak dynamic pressure | Launch fuel used in the minute | Fuel left at end |
|---|---:|---:|---:|---:|---:|
| `--cruise` | 7,663–7,785 m | 2.149–2.155 | 121.2 kPa | 28.2% | 22.2% |
| `--high-cruise` | 14,961–15,056 m | 2.167–2.210 | 41.6 kPa | 9.9% | 24.6% |

The higher run starts its level-off with 36.2% fuel, down from 55.3% in the lower run. The thinner air reduces both available thrust and drag. With eight thermal cells per part, peak nose temperature reached 376.6 K in the longer climb and 353.2 K in the shorter one. Capture the two flights using `cargo run --frozen -- --capture target/cruise.png recording target/cruise.kmr --tick 8400 --aero` and `cargo run --frozen -- --capture target/high.png recording target/high.kmr --tick 11700 --aero`.

The longer test repeats the climb at 75, 85, 95 and 105 m/s with release angles of 10°, 11° and 12°. All twelve runs sustained Mach 2 for five seconds without strain, impact, heat or structural damage. Peak yield usage ranged from 54.8% to 80.2%. In a separate bank recovery test, the unpowered aircraft at 5 km and 160 or 560 m/s corrects a 0.12 rad disturbance to within 0.01 rad in three seconds. Stability uses the current wing control authority to estimate available braking torque and scale the hinges.

The [bank test](../../tracker/42.md#roll-control-across-mach-1) branches from the same climb for left and right inputs before, during and after the sonic transition. It measures bank three seconds after releasing the stick and checks the ailerons, roll rate and structure on each branch.

The wheel test branches at stick release. Both copies start with neutral input and the gear down. At 90 s the two runs reached Mach 2.066 with the wheels up and 1.417 with them down. Each wheel exposes 70% of the projected tread area plus 90% of the fork area, scaled by the eased stroke and the local Mach drag multiplier. With all three wheels down, drag area increased by 0.495 m² at Mach 0.3, 0.673 m² at Mach 1.05 and 0.564 m² at Mach 2. The wheel and fork collision shapes follow the mesh. The game assumes internal bay clearance and uses a fixed mass distribution and load reference for each mount. It omits wheel wakes and bay door airflow.

The [Spear](../../src/craft/catalog/intake.rs) is a fictional reheated turbojet rated at 160 kN. Its thrust and fuel flow follow separate piecewise linear Mach curves ending at Mach 2.8. For inlet flow, add 64% of forward dynamic pressure to ambient pressure and cap at one atmosphere. A single Comet intake halves the available flow. The engine takes time to spin up. The model omits inlet shock dynamics, compressor surge and variable nozzle geometry. Range and landing performance remain open.

### Slowing down through Mach 1

After the steady minute, press **X** to cut power. Leave Stability on and press **Z** at Mach 0.75. The two [recordings](../../examples/supersonic.rs) end as the jet returns to Mach 2. Each time below starts at the indicated throttle change. With less air at 15 km, coasting and accelerating both take about three times as long.

```sh
cargo run --frozen --release --no-default-features --example supersonic -- --cruise --cycle target/low-cycle.kmr
cargo run --frozen --release --no-default-features --example supersonic -- --high-cruise --cycle target/high-cycle.kmr
```

| Starting cruise | Throttle | Time to Mach 1 | Time to target | Peak drag area | Mach at peak | Fuel left |
|---|---|---:|---:|---:|---:|---:|
| 7.7 km | Cut | 20.02 s | 35.68 s | 1.4323 m² | 1.414 | 22.2% |
| 7.7 km | Full | 7.32 s | 35.15 s | 1.4314 m² | 1.414 | 10.2% |
| 15 km | Cut | 58.38 s | 103.78 s | 1.4886 m² | 1.411 | 24.6% |
| 15 km | Full | 18.10 s | 107.18 s | 1.4768 m² | 1.413 | 11.8% |

The test measures D/q once per tick with the [flight instruments](../../src/atmosphere.rs). This isolates the drag change from the speed and density terms in dynamic pressure. The peak is specific to this aircraft and its moving controls. The Mach sweep in Wind holds incidence fixed. [Regression limits and replay checks](../../tracker/42.md#power-off-and-reacceleration).

## Flight loads

The [paired release measurements](flight-cost.md) cover trajectory forces, full loads and heating, wind-tunnel sweeps, airfoil searches and an entire Mach 2 flight with replay. They include the input revisions, raw timings and commands to repeat the comparison.

The `--flight` benchmark separates force-only trajectory work from a live sample with torque, member loads, stall flags and heat resolved across eight cells per part. It uses a fixed thermal state and thread CPU time. Each mode sweeps 256 combinations of speed, incidence and controls, with and without rotation. A process reports the median of seven batches of eight sweeps. `--same-physics` checks each accumulated force or force-plus-torque sum. Use the tests under `t07_` to check individual loads and temperatures.

For a [comparison of the wing loop](../../tracker/42.md#flight-load-timing), copy [the timing test](../../src/air_performance.rs) into a checkout of `4a99c40c` and build each revision with `cargo test --release --frozen --no-default-features --lib --no-run`. Run the two emitted binaries from the same directory with stock content and equal-length executable paths. Each pair uses the same padding, with process order alternating at each launch size.

```sh
python3 -B benchmarks/air/compare_kernel.py BEFORE AFTER 8 --flight --vary-layout --same-physics > target/flight-loads.csv
```

### Compare flight observations at every tick

The [observation writer](../../examples/aero_trace.rs) records the live values separately from the input recording and saved caches. Copy it to the reference revision too. In each checkout, run the following with its own stock catalogue. Choose distinct output names for the two builds and use `cmp` on the resulting binary streams. Repeat with `--cruise` and with each altitude without `--cycle`.

```sh
cargo build --frozen --release --no-default-features --example supersonic --example aero_trace
target/release/examples/supersonic --high-cruise --cycle target/high-cycle.kmr
target/release/examples/aero_trace target/high-cycle.kmr > target/high-cycle.bin
```

The stream includes position, velocity, orientation, angular velocity, air data, drag, mass, fuel, acceleration, frame utilization, gear state, individual propellants and heat cells. When airborne it also includes each measured center, lift, drag and couple in slot order. Compare on the same platform. The format is a test fixture and includes signed zeros. The flight example separately checks the final snapshot against replay within each build. [Results](../../tracker/42.md#flight-observations).

## Cost of Mach-dependent loads

The [wake search](../../src/exposure.rs) stores the smallest possible transverse-to-axial speed ratio for each direction of travel. Let a potential blocker have signed axial displacement z and transverse distance r from a receiver. Write w for the sum of radii, h for the sum of half lengths, and q for upstream depth. Lateral overlap requires q² ≥ max(0, r² − w²). The wake ends at q = 3w. At positive slope s = |crossflow| / |axial speed|, axial overlap also requires q < s(h + z) going forward or q < s(h − z) going backward. Combining the bounds gives a lower limit on s² without a square root in the flight loop.

The bake reduces r and increases h by the maximum center and orientation errors. Up to 64 parts, two words per receiver list possible blockers at s ≤ 0.40 for the two directions. A moved blocker can rejoin the search even if it was originally outside both lists. Larger assemblies use the same minimum slopes and full slot sets. The [wake integral](../../src/wake.rs) still uses current positions in slot order.

Run `cargo test --frozen --lib -- t07_wake_masks t07_directional_wakes t07_flexed_stack` to compare with testing every other column. These checks exercise the slope cutoff, motion limits, slot 63, and blockers across three words.

A held hinge uses its stored angle directly. Run `cargo test --frozen --lib t07_aircraft_tunnel -- --nocapture` to check the held poses. Across 800 samples from Mach 0.05 to 5, the largest difference between the flight and tunnel forces or moments was under 4 × 10⁻⁹ N or N m. The comparison includes individual loads and their sums about the mass center.

To reproduce the [cold-skin timings](mach-kernel.csv), copy `src/air_performance.rs` and its module declaration in `src/airframe.rs` from `4a99c40c` into the starting revision `13ede4f8`. In each checkout use `cargo test --release --frozen --no-default-features --lib --no-run`. Pass the printed executable paths to [compare_kernel.py](compare_kernel.py). Each binary uses its own checkout's catalogue with stock overrides unset.

```sh
python3 -B benchmarks/air/compare_kernel.py BEFORE AFTER 12 > target/kernel.csv
python3 -B benchmarks/air/compare_kernel.py SAME_LAWS AFTER 24 --same-physics > target/control.csv
```

Median wall times on macOS in ns per evaluation include heat and per-part loads. The samples alternate execution order and omit assembly, the rest of the flight tick and rendering.

| Craft | Original, steady | New, steady | Original, rotating | New, rotating |
|---|---:|---:|---:|---:|
| Kestrel | 1,018 | 800 | 1,277 | 1,202 |
| Dove Jet Roll | 708 | 615 | 860 | 842 |
| Cambered jet | 655 | 558 | 855 | 850 |
| 64 parts | 4,925 | 3,054 | 6,869 | 5,903 |

The section, body and gear models changed after `13ede4f8`. For a [control with the same physics](mach-unchanged.csv), use `9fc90a56` for SAME_LAWS. All eight accumulated force and torque sums matched in every pair. Median paired wall time fell by 1.9–4.4% across the three smaller craft. The longer 64-part measurements varied widely while the machine was shared. Use the CPU comparisons below to assess sweep cost.

For [complete sweeps](mach-panels.csv), build `cargo build --release --frozen --no-default-features --example panel_perf` at all three revisions. Use that executable in place of the lib test in each checkout. Both binaries read the same input craft. These local CPU measurements include process startup.

```sh
python3 -B benchmarks/air/compare_panels.py BEFORE AFTER 16 --vary-layout --before-parts ../base/content/parts.toml > target/sweep.csv
python3 -B benchmarks/air/compare_panels.py SAME_LAWS AFTER 16 --vary-layout --same-physics > target/sweep-control.csv
```

Use equal-length paths for the executables and stock catalogues. On this arm64 Mac, changing the program name by one byte shifted the same 64-part workload by about 12%. The [runner](compare_panels.py) varies the launch environment in 16-byte steps across four sizes and tests each size in both orders. Each saving below is the median of 100 × (1 − after / before) across pairs. The [same-physics control](mach-panels-unchanged.csv) also checks the accumulated lift, drag and pitch sums.

| Aircraft | CPU saving since `13ede4f8` | CPU saving since `9fc90a56` |
|---|---:|---:|
| Kestrel | 26.2% | 2.1% |
| Survey | 19.5% | 2.8% |
| 64 parts | 28.7% | 2.0% |

## Custom wing sections

The [section bake](../../src/panels/section.rs) integrates the same [shape](../../src/craft/airfoil.rs) the mesh uses. At 48 cosine-spaced intervals it weights the camber-line slope by 1 − cos θ, where x/c = (1 − cos θ)/2. This estimates the zero-lift angle from [thin-airfoil theory](https://ocw.mit.edu/courses/16-100-aerodynamics-fall-2005/ff4a132896f0cf896b9f82929a55a40a_16100lectre16_cg.pdf). The mean square surface slope sets a wave drag penalty. Local slopes are limited to unit magnitude for that integral. Profile drag and the stall threshold are gameplay estimates based on those slopes and nose thickness.

For flow normal to the leading edge below Mach 0.8, the attached two-dimensional lift slope is 2π/√(1 − M²). Above Mach 1.2 the [linearized supersonic model](https://farside.ph.utexas.edu/teaching/336L/Fluidhtml/node212.html) uses 4/√(M² − 1) and zero camber lift. The solver limits both denominators through the transition, blends the finite-wing slopes smoothly and charges for lift-dependent wave drag. The existing sweep, induced drag, vortex lift, broadside and pressure limits still apply. Stock sections retain their calibrated subsonic response and use the same supersonic slope limit.

Run `cargo test --locked --lib airfoil -- --nocapture` for the linear limits, stall, inversion, mirror symmetry, transonic transitions and pressure bounds. For a rectangular pair of 6 m panels with 2 m chords at zero incidence, the cambered preset gives CL 0.194 at Mach 0.3 and zero at Mach 2. At Mach 2 the thin section gives CD 0.018 and the round symmetric section 0.080. These are model outputs. No measured Reynolds, transonic, shock, separation or high-Mach validation is implied. The pressure line [moves with normal Mach](#sweep-across-the-sound-barrier). The solver omits mutual downwash.

### Camber and trim

The signed pitch coefficient Cm is positive nose up about that pressure line. In the subsonic limit integrate the mean-line slope against half the difference between the second and first cosine harmonics. This is the [quarter-chord moment](https://web.mit.edu/16.unified/www/SPRING/fluids/Spring2005/Mud/f03_mud.pdf) π(A₂ − A₁)/4. The same 48 intervals supply both lift and moment. The section grid and exact secant weights are shared by all drafts.

For supersonic flow, integrating the [linearized pressure difference](https://web.stanford.edu/~cantwell/AA200_Course_Material/AA200_Course_Notes/AA200_Ch_13_Comp_thin_airfoils_Cantwell.pdf#page=11) about mid-chord gives Cm = −4 times the signed area between the mean line and chord, divided by √(Mn² − 1), in unit chord coordinates. This can leave a pitching moment at zero net lift. Apply the same Mach blend and lower bound on the square root as for the lift slope.

Game approximations include multiplying by the squared leading-edge sweep cosine, limiting |Cm| to 0.25, scaling by squared forward-flow cosine and fading out with separation. Each strip contributes dynamic pressure times area times local chord times Cm. For steady uniform flow, use the mean aerodynamic chord. In rapid rotation a couple doing positive work can consume at most half the local drag power. The remaining power feeds the heat calculation.

Run `cargo test --frozen --lib airfoil -- --nocapture`. On the rectangular cambered panel at zero incidence, the game produced Cm −0.061074 at Mach 0.3 and −0.037998 at Mach 2. A separate 8,192-step surface integral gave −0.061067 and −0.038026. The same checks cover inversion, symmetric sections, tapered mirror pairs, and energy and moment balance at angular speeds up to 200 rad/s. These compare the numerical methods on the same shape. They do not validate against measured aircraft data.

### Mach range search

The [optimizer](../../src/editor/airfoil/optimize.rs) keeps the wing planform and evaluates mean L/D at one positive angle. It starts with the player's section and tries 30 combinations of nose, thickness and camber. Three coordinate passes move the ten handles up and down by 0.9%, 0.3% and 0.1% chord. The [editor rules](../../README.md#optimize-a-mach-range) constrain thickness and attached lift. Candidate surfaces rise in magnitude to a single crest at quarter or half chord and then taper. A score tie keeps the earlier design. The original draft stays editable if no candidate improves it.

For **Panel L/D** each trial needs one polar bake. For **Aircraft L/D** a [worker](../../src/editor/airfoil/optimize/aircraft.rs) checks placement, applies the section to every linked panel and rebuilds the assembly, including the combined area distribution. It discards trials with nonpositive lift, nonpositive drag or any stalled panel in the target interval. The selected shape must improve on the installed aircraft in the full tunnel. The editor polls for one result, including its complete comparison curve. Dropping the job cancels outstanding work and discards its reply. [Aircraft search checks and timings](../../tracker/42.md#aircraft-ld-search).

#### Fixed-direction pressure

The [ranking sweep](../../src/air_sweep.rs) uses a stationary, newly assembled craft with neutral controls, stowed wheels and a fixed incidence plane. Changing speed scales both the axial velocity and crossflow by the same factor. The projected wake footprints, their opacity and the exposed shoulder areas then stay fixed. With dynamic pressure `q`, body wave multiplier `W`, unit velocity direction `d` and member axes `aᵢ`, the body force reduces to

```text
F = q W [B + (W − 1) R]
B = body force at unit speed, density 2 and W = 1
R = −Σᵢ riseᵢ aᵢ (aᵢ · d) |aᵢ · d|
```

Each trial recomputes B and R once. Short bands and nearly tangential wakes use direct samples because cancellation can flip a blocker's upstream test. Wings and fins retain their own Mach laws. The worker reuses a wing curve only while its area, orientation and polar agree. Regrouping pressure products can change rounding, so the full tunnel scores the installed craft and confirms the winner at every target speed before the editor accepts it. Flight and wind charts use the ordinary load solver. [Accuracy checks](../../tracker/42.md#fixed-direction-pressure).

The [tunnel](../../src/editor/wind/comparison.rs) samples both assemblies at identical settings, starting at Mach 0.05 and extending at least Mach 1 beyond the upper limit. The target includes its endpoints. The sums below and above it use the remaining samples on each side. Each reported change is the mean of the new L/D minus the previous L/D at those speeds. The tunnel holds angle fixed. It does not trim the vehicle for equal lift. The three load changes at the selected speed subtract the original lift, drag and pitch moment from their current values. Up to 120 triples of reference values occupy 2,880 bytes while comparing a design. They reuse the same wind samples as the L/D graph. Mach scrubbing reuses the sweep, other flow or stage changes refresh it, and hiding the graph defers that work. [Checks and timings](../../tracker/42.md#mach-range-optimization).

## Supersonic fuselages

[Whitcomb’s transonic area rule](https://ntrs.nasa.gov/citations/20050019402) motivates checking the combined longitudinal area of the wings and body. The [game model](../../src/body_wave.rs) divides the nominal assembly into 64 equal intervals, including wing overhangs. It integrates the section volume in each interval using 16 to 128 strips per wing, based on projected sweep and taper. For a drawn section, build one cumulative thickness table with 64 chordwise samples. For a stock section, integrate the parabolic thickness envelope directly. The volume of each strip scales with the mean squared chord. In the gradient estimate only, extend the hull's end areas across overhangs to avoid charging for open end faces twice. A three-point weighted average suppresses sensitivity to station placement.

The excess drag area at Mach 1.05 is `0.055 Σ(ΔA)² / (Δx D)`, limited to 35% of the largest body area. Here `D` is the diameter of a circle with that area. End jumps are excluded. Each LF or smooth shell receives a share proportional to width times length. At the local Mach number, scale that share by `W(W−1)/(1.36 × 0.36)` using the existing bounded [wave multiplier](../../src/airframe.rs). The extra force acts against axial velocity and participates in moment, structural reaction and heat calculations.

For the Needle nose, Swift cockpit and Spar sections, multiply wetted area by 0.0026 for skin loss. On each inclined band, use annular area times `0.012 + 0.808 sin² θ` on the compression side or `0.006 + 0.4 sin² θ / (0.12 + sin² θ)` on the receding side. The wall angle θ is measured from the axis. Tapered LF tanks use the same pressure law. Face shielding and shoulder moments apply separately to the actual socket disc. Large steps and exposed ends still cost drag. Damage updates the local slope and skin area. The longitudinal distribution stays fixed between assembly changes, so elastic bending and control motion cannot cause a new geometry sweep each substep.

Run `cargo test --frozen --lib body_wave -- --nocapture --test-threads=1`. Drag area is drag force divided by dynamic pressure. The comparison keeps the wing and end diameters fixed and changes only the waist and its two transitions. Areas are in m².

| Case | Mach 0.3 | Mach 1.05 | Mach 2 |
|---|---:|---:|---:|
| Blunt Spar | 2.3715 | 3.2252 | 2.7035 |
| Spar with 1 m cone | 1.1544 | 1.8477 | 1.4066 |
| Spar with 5 m cone | 0.1985 | 0.3286 | 0.2454 |
| Straight wing, 1.9 m barrel | 0.8251 | 4.2443 | 2.1533 |
| Same wing, 1.45 m waist | 0.9322 | 4.2314 | 2.2237 |

The area contribution fell from 0.3208 to 0.1623 m², but the extra taper consumed much of that gain. Sweeping the original wing 42° gave 0.0970 m² for this contribution alone. These are approximate game coefficients. The axial estimate omits oblique Mach cuts, shock reflections, viscous separation history and wing-root cutouts. The sum assumes small angles between airframe sections and the assembly axis.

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

Use `cargo test --locked --lib t07_entry_history -- --nocapture` for the coupled flight. The single Aster pod starts 65 km above Vale with zero throttle. Velocity components are relative to rotating air. The run ends after 150 s. Peak temperature is the hottest of the eight regions. Peak power and absorbed energy refer to the whole pod. Each step checks positive input against 40% of local drag work.

| Horizontal / downward speed (m/s) | Update rate | Peak (K) | Peak input (MW) | Absorbed (MJ) |
|---|---:|---:|---:|---:|
| 2,200 / 450 | 60 Hz | 952.413 | 8.296 | 239.072 |
| 2,200 / 450 | 120 Hz | 952.386 | 8.295 | 239.057 |
| 2,200 / 450 | 240 Hz | 952.372 | 8.295 | 239.053 |
| 2,900 / 800 | 60 Hz | 1,441.030 | 18.732 | 417.549 |
| 3,600 / 1,250 | 60 Hz | 2,038.529 | 38.886 | 647.355 |

For the slowest entry, the largest difference across six samples at 25 s intervals fell from 0.0822 K to 0.0411 K on successive halvings of the time step. The 60 Hz and 240 Hz peaks differ by 0.042 K. The input model uses the local airspeed, a radius and density factor and a recovery temperature above ambient of 0.000445 times speed squared in SI. A surface hotter than recovery stops absorbing drag heat. The cap and the speed dependence are game parameters.

### Independent radiation check

Run `cargo test --locked --lib t07_radiation -- --nocapture` for the [P4b](../../research/reports/P4.md) virtual pulses and a hot coast. One 1 m² store has a capacity of 10,000 J/K, emissivity 0.8, radiating into a 288 K background with zero convection. From 300 K the shallow schedule delivers 25 kW for 10 s, rests 30 s, and repeats the 10 s pulse. The steep case supplies 100 kW for 5 s. Each deposits 500 kJ. The coast starts at 2,000 K and receives no input for 120 s. The fixture raises the failure limit so damage cannot partition the time steps.

At each fixed input P, the reference folds the power into the equilibrium temperature A using A⁴ = 288⁴ + P/(εσ). It integrates 1/(T⁴ − A⁴) analytically, then inverts the result by bisection. The energy residual compares the change in simulated stored energy to supplied power integrated over time minus the reference net radiation. The largest temperature error is measured at every step end including all source transitions.

| Schedule | Reference endpoint (K) | Net radiation (J) | Max error at 2 s (K) | Energy residual at 2 s (J) |
|---|---:|---:|---:|---:|
| Shallow | 349.031596 | 9,684.04 | 0.0000010 | 0.010 |
| Steep | 349.900124 | 998.76 | 0.0000030 | 0.030 |
| Coast | 830.277514 | 11,697,224.86 | 0.040964 | 58.499 |

The coast formerly deviated by 20.27 K. Its measured maxima with the new slope and local subdivision were 0.0410, 0.0171, 0.00204 and 0.00025 K at steps of 2, 1, 0.5 and 0.25 s. The cold pulses and hot coast all stayed below 0.001% of external energy exchanged. `cargo test --locked --lib equal_stores_conserve` checks exponential decay across a tank and separator, including the four facing cell pairs, and removal of that link. `cargo test --locked --lib t07_material_diffusion` deposits energy in one corner of an insulated tank and compares all eight temperatures with the separable solution from 0.01 to 10,000 seconds. `cargo test --locked --lib shadow_boundary` checks the 16 J shade schedule and the first crossing on a temperature plateau.

## Limits

The body uses projected face and side loads. The axial seams, partial shoulder centroids and short lateral wakes approximate shielding. The [payload fairing](../../tracker/13.md#deployable-payload-fairings) masks its enclosed parts and contributes one exterior pressure site. The solver omits recirculation, wing interactions and a resolved compressible flow field. The pressure rise near Mach 1 and the Mach dependence of fin lift and stall are gameplay curves. Values above Mach 5 hold the final coefficients. The comparison establishes symmetry, force locations and the sign of the low-angle response for this configuration. Other centers of mass, fin layouts and control limits need their own checks.

The [eight regions](../../design/simulation.md#7-air-ground-water-and-heat) approximate the part envelope with equal heat capacities. They cannot resolve individual wall layers or small hot spots. Radiation uses a fixed equilibrium and the baked exposed area, with no mutual view factors, eclipse model or phase change. Only natural meteors ablate. Conduction follows surviving links. Moving wakes alter the drag heat source. Small deformations leave the radiating area unchanged. Flight holds incident power and fuel mass fixed during each accepted thermal interval. Damage uses a linear interpolation of the peak temperature within that interval. These checks measure numerical convergence and internal energy balance. Absolute temperatures, stall and survival against real entry data remain unvalidated.

## Survey wing panels

Open the Survey plane in the bay's wind tunnel, or run:

```sh
cargo test --locked --no-default-features --lib t07_survey -- --nocapture
cargo run --release --locked --no-default-features --example wind_tunnel -- examples/survey-plane.craft > survey.csv
```

The horizontal wing pair is in the **90° roll** incidence plane; the 0° plane primarily loads the dorsal tail. The CSV includes both. The mounts' small body drag is retained; the new panel load is additional. Dynamic pressure uses the local chord-normal airspeed. Two span stations see the velocity at their own quarter-chord pressure points, including body spin. Without spin or aileron deflection both stations have the same velocity and incidence, so one evaluation at the area-weighted pressure centre gives the same force and couple. Moving surfaces mix the commanded assembly torque against the real moment arm of each panel. A failed thermal servo returns to neutral; the passive surface still produces loads.

For the Survey wing pair, the nominal exposed span is 10 m and planform 20 m² (aspect ratio 5). The low-speed trim model uses lifting-line slope `2π/(1+2/(e·AR))`, with authored `e=0.8`. It predicts 0.0731 lift coefficient per degree. The independent [NASA Glenn induced-drag relationship](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/induced-drag-coefficient/) gives `CDi=CL²/(4π)` for this pair; the regression measures the force in the flow axes, subtracts the unchanged mount load, then checks this relationship. The [lift equation](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/lift-equation/) sets the force scale. These are analytic references, not matched wind-tunnel data. Separation beyond about 16° at low Mach, the transonic pressure curve, the reverse-flow behavior and the control throw are **game choices**, not measured performance. This model has no hysteresis, mutual wing wakes or geometry-dependent aeroelastic stall.

### Configurable wing planforms

Run `cargo test --locked --lib t07_equal_area_planforms`. At 80 m/s, 6° incidence and 1 kg/m³ density, compare two 6 m panels of area 12 m² each. With zero sweep the 2 m constant chord carries the resultant 3 m outboard. The 4 m root tapering to a point carries it 2 m outboard. The rectangle produces over 4% more lift and the triangle over 2% more drag in this game model. Forward and aft sweep move the load in opposite directions.

For root chord `r`, tip chord `t` and panel span `b`, area is `S = b(r+t)/2`. At low speed the pressure line joins the local quarter chords. Its centre under uniform flow is at `b(r+2t)/(3(r+t))` from the root. For rotation, two Gauss stations weight the local velocities by their local chords. On all-moving panels both pressure points rotate with the visible control surface about the root quarter-chord bearing.

The [panel polar](../../src/panels.rs) assumes a mirror pair with `AR = 2b²/S` limited to 0.5–30. With `k = (r−t)/(r+t)` and `c = cos(mid-chord sweep)`, the game uses span efficiency `e = 0.8(1−0.35(k−0.2)²)c` and section slope `a = 2πc`. The finite-wing slope is `a/(1+a/(πe AR))` and induced drag coefficient is `CL²/(πe AR)`. These choices preserve the unswept Survey calibration. Stock panels use a symmetric section. [Drawn sections](#custom-wing-sections) use their own zero-lift angle, profile loss and pitching moment. Both omit interaction between panels.

### Sweep across the sound barrier

The shared [panel model](../../src/panels.rs) uses the actual leading edge. For mid-chord sweep `Λ`, the tip of the leading edge sits `b tan Λ + (r−t)/2` aft of the root leading edge. The direction, effective thickness ratio and vortex strength are computed when the panel is built.

- **Compressibility.** At each pressure station, project the flow perpendicular to the leading edge. With leading-edge angle `L` and Mach components `u` along the chord, `v` outboard and `w` normal to the panel, `Mn² = (u cos L + v sin L)² + w²`. The slope correction uses `Mn`. Sideslip, flex, deflection and spin all affect this projection. [Jones's swept-wing analysis](https://ntrs.nasa.gov/citations/19760011995) motivates using normal velocity.
- **Pressure location.** Use the incoming velocity at the quarter-chord centroid for one estimate of normal Mach per panel. Smoothstep from 0.8 to 1.2 moves each pressure station from 25% to 50% of its own chord. [Linear supersonic section theory](https://digital.library.unt.edu/ark:/67531/metadc55309/m1/2/) motivates the mid-chord limit. The transition is a game approximation, including for cambered or separated flow. Re-evaluate local velocity at the resulting arm so drag removes the same amount of mechanical power used for heating. Keep hinges and the input mixer fixed to the actual bearings. Estimate control authority with the moved pressure arm.
- **Lift and induced drag.** Stock panels retain their calibrated subsonic slope and profile loss. Over the same normal Mach interval, blend to the [supersonic section model](#custom-wing-sections) shared with drawn profiles. Add its lift-dependent wave drag in attached flow. Run `cargo test --frozen --lib t07_mach -- --nocapture`. The 2 m rectangular section’s measured load moves from 0.5 m behind the leading edge to 0.75 m at Mach 1 and 1 m at Mach 1.2. Its lift slope falls from 4.2902 per radian at Mach 1.2 to 1.9989 at Mach 2 and 0.7740 at Mach 5.
- **Stock wave drag.** The edge meets the Mach cone at `Mn = 1`. Smoothstep over 0.65–1.05 gives a bounded shock strength. Multiply it by `1 / (1 + max(0, M−1.05)²)` for supersonic decay, where `M` uses the local chord-normal flow. The result lowers stall onset and adds drag scaled by `(2 τ cos L cos α)²`. Here `τ` is panel thickness divided by mean chord, capped at 0.15. A swept panel can still develop wave drag as speed increases.
- **Vortex lift.** Aft sweep above 30° and taper increase the vortex strength smoothly. Full strength takes a leading-edge sine of 0.9 and taper parameter `k` of at least 2/3. A [Polhamus-style normal force](https://ntrs.nasa.gov/api/citations/20100024997/downloads/20100024997.pdf#page=5) proportional to `sin² α` adds lift and drag. The maximum multiplier is 2.8. Vortices delay stall by up to 0.19 in sine space, weaken as shock strength rises and fade into separated flow. Reverse flow gets no vortex increment.

The stock curves approximate a thin symmetric section. The speed thresholds, drag scale, stall delay and breakdown blend are tuning choices. They omit airfoil-specific shock position, unsteady vortex breakdown, interference and trim from thrust.

#### Trimmed Survey comparison

Run `cargo run --release --locked --no-default-features --example wing_comparison` for the [reference CSV](wing-comparison.csv). Append `-- 0.85 26400` to choose a Mach number and lift in newtons. The stock airframe, wing mounts and controls are unchanged between shapes. Each main panel spans 5 m, covers 7 m² and weighs 44.8 kg. The rectangular chord is 1.4 m. All triangles go from 2.8 m to a point. Their 0°, 23° and 45° mid-chord sweeps give leading edges of about 16°, 35° and 52°.

At 10 km over Vale, roll the incidence plane 90°, retract the gear and keep full fuel. Solve for the first rising lift crossing in ±20° and adjust pitch control to zero the whole craft's aerodynamic pitch moment. The targets are 8 kN at Mach 0.3 and 26.4 kN at higher speeds. This is a frozen force comparison. Thrust and weight need not balance. A blank marks a case with no attached trim found within those limits. Use `wind_tunnel` for the wider fixed-angle sweep including stall, heat, Mach 5 and Reynolds number per metre.

Whole-aircraft drag in newtons, rounded to the nearest newton.

| Mach | Rectangle | Triangle | Triangle 23° | Triangle 45° |
|---:|---:|---:|---:|---:|
| 0.30 | 1,929 | 1,955 | 1,979 | 2,148 |
| 0.80 | 20,847 | 19,226 | 17,012 | 17,217 |
| 1.05 | 66,955 | 62,471 | 51,737 | 44,894 |
| 1.20 | 85,558 | 80,551 | 72,605 | 58,600 |
| 2.00 | 155,458 | 149,721 | 140,046 | 129,409 |

At Mach 0.8 the 23° triangle saves 18.4% relative to the rectangle. At Mach 2 the 45° triangle saves 16.8%. Changing speed also changes dynamic pressure, so compare shapes within each row. These runs use the current Survey fuel fractions, wing incidence and transonic hull model.

For a separate high-angle check, `cargo test --locked --lib t07_delta_vortices -- --nocapture` compares one 6 m panel with a 4 m root, pointed tip and 60° mid-chord sweep at Mach 0.3 and 24°. Its lift coefficient is 1.043 with the vortex term and delayed stall, compared to 0.425 with both disabled.

#### Panel performance through Mach 5

Build `cargo build --release --locked --no-default-features --example panel_perf` here and on `596513b` with the same [benchmark](../../examples/panel_perf.rs) copied in. Run `python3 benchmarks/air/compare_panels.py BEFORE AFTER 6` with the two executable paths. The [six interleaved runs per build](wing-speed-cpu.csv) cycle eight Mach numbers from 0.18 through 5. Median process CPU per frozen sample rose from 1.295 to 1.345 µs on Kestrel, 0.706 to 0.739 µs on Survey and 3.509 to 3.814 µs on the 56-panel stress case. Other builds and replay jobs shared the machine, so CPU time is the more stable measure here. Each sample includes all part forces and heat readings. These timings cover the shared aerodynamic solve, excluding the trim search and rendering.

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

### Trailing-edge ailerons

The [Dove Jet Roll](../../examples/aileron-jet.craft) pairs wing ailerons with all-moving tail panels. The aileron covers 50–93% of the exposed span and the last 25% of the local chord. The [mesh](../../src/airfoil_mesh.rs) follows the swept hinge through both endpoints and rotates just the trailing piece. The [solver](../../src/panels.rs) moves both pressure stations with the wing’s normal Mach. Deflecting an aileron leaves the pressure line in place. Only the outer Gauss station changes effective incidence. Multiply the signed hinge rotation by 0.60, the cosine of hinge sweep and the ratio of the covered wing area to the outer station’s area. These factors are baked once. The 0.60 effectiveness is a gameplay estimate. Hinge loads, gap losses and separate flap inertia are omitted.

With zero spin and neutral ailerons, each wing still needs only one polar evaluation. A deflected wing uses the same two stations as a spinning wing. Run `cargo test --frozen --lib aileron` for mirrored roll, pitch isolation, sweep, saved angles and reversal. Run `cargo run --release --frozen --no-default-features --example panel_perf -- examples/aileron-jet.craft --roll` to cycle roll commands during the Mach sweep. Compare with `examples/ducted-jet.craft` and omit `--roll` on both to check the neutral path.

### Uniform-flow fast path against the same panel physics

The previous baseline had **no panel physics**. To isolate the optimization without changing the model, apply [always-two.patch](always-two.patch) in a disposable checkout of `eb65034`, build both examples, then compare that reference against the unmodified version with `compare_panels.py BEFORE AFTER 8`. The patch simply evaluates both Gaussian stations even at zero spin.

For all 756 Survey rows in the wind-tunnel export, stall flags matched. From the printed decimals, force and moment components differed by at most 1.01×10⁻⁸ N or N·m; absorbed heat differed by at most 3.0×10⁻⁸ W. At the part level the independent regression spins the assembly about the loaded line so the two pressure stations have identical velocities. The test solves for the approach speed at the quarter chord and accounts for the corresponding small shift in the pressure line under rotation. This checks net and per-member wrenches, heat and stall for four Mach numbers, ten incidences and three commands with rounding tolerance. Only zero-spin uniform flow uses the midpoint path; arbitrary spin still evaluates both sites.

[Eight interleaved equal-physics pairs](panel-uniform-cpu.csv), same workload and hardware: Survey went from 1.425 to 1.135 µs/evaluation, with a median paired CPU reduction of 20.8% (range 10.8–27.8%). The 56-panel rig went from 9.686 to 6.173 µs/evaluation, 36.1% less CPU (range 33.9–39.6%). All eight pairs favored the midpoint on each panel-bearing craft. The no-panel control varied in both directions. These are wind-tunnel CPU results, not live-spin or frame-rate improvements.

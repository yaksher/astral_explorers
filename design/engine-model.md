# Custom liquid engine estimates

The [engine designer](../README.md#design-a-liquid-rocket-engine) resolves the mount and sliders into metres, pascals and the number of identical bells. The [same model](../src/craft/engine.rs) evaluates the reference cases below. Stock parts keep their catalogue ratings.

## Dry mass

Estimate the mass of a complete engine with feed hardware and accessories. For each bell, use the throat area times chamber pressure as a proxy for the load on the chamber and pumps. Integrate the lateral area of the spun quadratic contour, 2π ∫ r ds, with four-point Gauss–Legendre quadrature. The slant increment ds includes both the axial and radial changes. A straight cone gives the exact frustum area.

| Per-bell allowance | Estimate in kg |
|---|---|
| Fittings | 8 |
| Chamber and feed | 1.7 × pressure in kPa × throat area in m² × feed factor |
| Bell and cooling jacket | lateral area in m² × (6 + 10 × exit radius in m) |

The feed factors are 1 for kerosene, 1.15 for methane and 1.4 for hydrogen. These are game coefficients. The F-1 and J-2 set the scale, and methane falls between the two. Multiply the sum by the bell count. The result excludes the rest of the stage, support skirts, propellant, and residual liquids. There is no material selection, separate engine cycle, component stress calculation or shared pump discount. The craft keeps the mount's existing mass distribution shape. The approximation is least certain at extreme slider positions and at very small sizes.

## Expansion and separation

For normalized axial station t, the fraction of the change in radius is u = t + c t (1 − t), where c runs from 0 to 0.9. The throat chokes the flow. The supersonic area relation gives exit Mach number and pressure. The model multiplies momentum thrust by an estimated velocity efficiency of 0.965 and the conical divergence factor (1 + cos θ) / 2. Pressure thrust uses the actual effective exit area without that correction.

With attached flow, θ is the wall angle at the lip. When the local pressure falls to 40% of ambient, approximate the jet as leaving the wall at that station. Recompute both the area and slope there. This gives a short, steep bell a greater divergence loss and removes any benefit from turning the wall downstream of separation. This local angle is a proxy for the distribution of exhaust velocity directions. The [separation rule](https://ocw.mit.edu/courses/16-512-rocket-propulsion-fall-2005/166e569adbdb734b0f03cbabcce50447_lecture_3.pdf#page=8) is approximate. The pressure curve still fades thrust to zero near chamber pressure and omits shock structure and lateral loads.

Flight samples the baked curve. See NASA Glenn on [rocket thrust](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/rocket-thrust-equation/) and [specific impulse](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/specific-impulse/).

## Published operating points

Run `RUSTC_WRAPPER= cargo test --locked --lib craft::engine::reference -- --nocapture --test-threads=1`. The [tests](../src/craft/engine/reference.rs) use the same dimensional inputs as the editor after converting from slider positions. The model receives no reference thrust, specific impulse or mass. The columns give **model / published** values for one engine.

| Engine | Dry mass (kg) | Vacuum thrust (kN) | Vacuum specific impulse (s) | O/F by mass |
|---|---:|---:|---:|---:|
| F-1 | 8341 / 8444 | 7588 / 7754 | 305.7 / 304.1 | 2.27 |
| J-2 | 1577 / 1584 | 1051 / 1023 | 420.0 / 425 | 5.50 |
| RL10A-4-2 | 185.4 / 167.8 | 100.4 / 99.2 | 440.2 / 451 | 5.50 |

The two Saturn engines are calibration cases. The RL10A-4-2 checks the same calculation on a smaller upper-stage engine. Its mass estimate is 10.5% high. At sea level the F-1 produces 6531 kN and 263.1 s in the model against 6770 kN and 265.4 s. The regression limits are 15% for mass, 8% for thrust and 5% for specific impulse. These are gameplay tolerances, with no claim of accuracy outside the checks.

- The [Rocketdyne F-1 table, figure 3](https://ntrs.nasa.gov/api/citations/20000044647/downloads/20000044647.pdf#page=66) gives the F-1 column with accessories, a 143.5 in exit, 16:1 area expansion and 982 psia chamber pressure.
- For J-2, use [nominal performance, table 3-31](https://ntrs.nasa.gov/api/citations/19720006211/downloads/19720006211.pdf#page=162) at 780 psia and [the 14.7 in throat at 27.5:1 expansion](https://ntrs.nasa.gov/api/citations/19730011573/downloads/19730011573.pdf#page=33). The [Rocketdyne historical summary](https://ntrs.nasa.gov/api/citations/20100027318/downloads/20100027318.pdf#page=14) supplies the 3492 lb mass with accessories. It lists a lower nozzle stagnation pressure of 717 psia. The test uses the nominal chamber figure throughout.
- The [Rocketdyne RL10A-4-2 specification](https://rocketdyne.com/datasheets/rl10-propulsion.pdf#page=1) supplies the 46 in nozzle diameter, mass and vacuum performance. The [National Academies review, table D-4](https://www.nationalacademies.org/read/11780/chapter/13) supplies 610 psia and 84:1 expansion. The comparison uses the manufacturer's 370 lb weight rather than the review's 386 lb.
- Bell lengths of 4.00, 2.40 and 1.68 m and 75% contour are approximations. An overall engine length includes upstream hardware. The exit and throat radii are related by the square root of the area expansion.

For methane, [DLR's LUMEN demonstrator, sections 2 and 3.1](https://elib.dlr.de/142128/1/Paper.pdf) specifies a 60 bar chamber, 80 mm chamber bore, 2.3 contraction ratio and 3.4 O/F. The bore divided by the square root of contraction gives the throat diameter. Modeled chamber flow is 1.580 kg/s fuel and 5.373 kg/s oxygen against design values of 1.749 and 5.946 kg/s, about 9.6% low. The flow test allows 12% error. The mixture ratios are inputs, so agreement on the split alone cannot validate the predicted flow. This demonstrator provides no flight dry-mass check.

## Installed geometry

The editor uses integer percentages of usable mount dimensions. Each mount reserves a fixed bearing-to-throat distance based on its initial bell length. Changing the length shifts the exit, shroud and lower stack together. The available crush travel scales with the span below the bearing. The chamber radius is 1.8 times throat radius. Neither the chamber nor the throat changes with bell length or exit diameter.

Initial proportions are estimates. The bench approximates the Apollo pressure-fed engines with its lowest pressure and an oxygen-fed mixture. Stock ratings and mixtures still apply until the design is installed.

The F-1 cluster limits exit diameter to keep adjacent bells clear at neutral. Comparing the actual editor defaults per bell with the same references includes the effects of that clearance and slider rounding.

| Mount | Mass error | Vacuum thrust error | Specific impulse error |
|---|---:|---:|---:|
| Single F-1 | −1.8% | −2.4% | +0.1% |
| Five F-1s | −2.7% | −2.7% | −0.7% |
| Five J-2s | −2.5% | +1.4% | −1.0% |
| S-IVB J-2 | −1.8% | +1.5% | −0.9% |
| Bare J-2 | −6.0% | −3.2% | −0.7% |

## Cluster steering clearance

The [designer](../src/editor/engine/section.rs) checks the full cone allowed by the draft gimbal limit. Enclose each nominal chamber and bell in a cylinder of radius `r` equal to the larger of the chamber and exit radii. Its length `L` runs from the steering bearing to the exit. Use the [installed nozzle spacing](../src/craft/catalog/nozzles.rs) and the same [shared steering direction](../src/gimbal.rs) as flight.

- For two bells that turn together, the axes stay parallel. With bearing spacing `d` and maximum tilt `a`, their minimum perpendicular separation is `d cos(a)`. The gap has lower bound `d cos(a) − 2r`.
- For an outer bell turning toward a fixed centre at distance `d`, the greatest inward reach is `L sin(t) + r cos(t)`, where `t = min(a, atan2(L, r))`. Subtract that reach and the fixed radius from `d`.

Display the smaller bound. If negative, offer the greatest whole percentage of the mount's angle that keeps both bounds nonnegative. The result is conservative for these cylinders. A warning need not mean the actual curved surfaces touch. The check excludes feed lines, trim, adjacent parts, crush and flex. It imposes no contact force or automatic steering change.

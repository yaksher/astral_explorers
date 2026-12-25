# Custom liquid engine estimates

The [engine designer](../README.md#design-a-liquid-rocket-engine) resolves the mount and sliders into metres, pascals and the number of identical bells. The [same model](../src/craft/engine.rs) evaluates the reference cases below. Stock parts keep their catalogue ratings.

## Dry mass

Estimate the mass of a complete engine with feed hardware and accessories. For each bell, use the throat area times chamber pressure as a proxy for the load on the chamber and pumps. Approximate the curved wall with two conical frusta meeting halfway down the quadratic contour. Add their lateral surface areas, including the actual slant lengths.

| Per-bell allowance | Estimate in kg |
|---|---|
| Fittings | 8 |
| Chamber and feed | 1.7 × pressure in kPa × throat area in m² × feed factor |
| Bell and cooling jacket | lateral area in m² × (6 + 10 × exit radius in m) |

The feed factors are 1 for kerosene, 1.15 for methane and 1.4 for hydrogen. These are game coefficients. The F-1 and J-2 set the scale, and methane falls between the two. Multiply the sum by the bell count. The result excludes the rest of the stage, support skirts, propellant, and residual liquids. There is no material selection, separate engine cycle, component stress calculation or shared pump discount. The craft keeps the mount's existing mass distribution shape. The approximation is least certain at extreme slider positions and at very small sizes.

Thrust and specific impulse use the existing choked flow and expansion calculation with an estimated divergence loss and flow separation. Flight samples the baked curve. See NASA Glenn on [rocket thrust](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/rocket-thrust-equation/) and [specific impulse](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/specific-impulse/).

## Published operating points

Run `RUSTC_WRAPPER= cargo test --locked --lib craft::engine::reference -- --nocapture --test-threads=1`. The [tests](../src/craft/engine/reference.rs) use the same dimensional inputs as the editor after converting from slider positions. The model receives no reference thrust, specific impulse or mass. The columns give **model / published** values for one engine.

| Engine | Dry mass (kg) | Vacuum thrust (kN) | Vacuum specific impulse (s) | O/F by mass |
|---|---:|---:|---:|---:|
| F-1 | 8318 / 8444 | 7566 / 7754 | 304.8 / 304.1 | 2.27 |
| J-2 | 1572 / 1584 | 1048 / 1023 | 418.9 / 425 | 5.50 |
| RL10A-4-2 | 183.6 / 167.8 | 100.2 / 99.2 | 439.1 / 451 | 5.50 |

The two Saturn engines are calibration cases. The RL10A-4-2 checks the same calculation on a smaller upper-stage engine. Its mass estimate is 9.4% high. At sea level the F-1 produces 6509 kN and 262.2 s in the model against 6770 kN and 265.4 s. The regression limits are 15% for mass, 8% for thrust and 5% for specific impulse. These are gameplay tolerances, with no claim of accuracy outside the checks.

- The [Rocketdyne F-1 table, figure 3](https://ntrs.nasa.gov/api/citations/20000044647/downloads/20000044647.pdf#page=66) gives the F-1 column with accessories, a 143.5 in exit, 16:1 area expansion and 982 psia chamber pressure.
- For J-2, use [nominal performance, table 3-31](https://ntrs.nasa.gov/api/citations/19720006211/downloads/19720006211.pdf#page=162) at 780 psia and [the 14.7 in throat at 27.5:1 expansion](https://ntrs.nasa.gov/api/citations/19730011573/downloads/19730011573.pdf#page=33). The [Rocketdyne historical summary](https://ntrs.nasa.gov/api/citations/20100027318/downloads/20100027318.pdf#page=14) supplies the 3492 lb mass with accessories. It lists a lower nozzle stagnation pressure of 717 psia. The test uses the nominal chamber figure throughout.
- The [Rocketdyne RL10A-4-2 specification](https://rocketdyne.com/datasheets/rl10-propulsion.pdf#page=1) supplies the 46 in nozzle diameter, mass and vacuum performance. The [National Academies review, table D-4](https://www.nationalacademies.org/read/11780/chapter/13) supplies 610 psia and 84:1 expansion. The comparison uses the manufacturer's 370 lb weight rather than the review's 386 lb.
- Bell lengths of 4.00, 2.40 and 1.68 m and 75% contour are approximations. An overall engine length includes upstream hardware. The exit and throat radii are related by the square root of the area expansion.

For methane, [DLR's LUMEN demonstrator, sections 2 and 3.1](https://elib.dlr.de/142128/1/Paper.pdf) specifies a 60 bar chamber, 80 mm chamber bore, 2.3 contraction ratio and 3.4 O/F. The bore divided by the square root of contraction gives the throat diameter. Modeled chamber flow is 1.580 kg/s fuel and 5.373 kg/s oxygen against design values of 1.749 and 5.946 kg/s, about 9.6% low. The flow test allows 12% error. The mixture ratios are inputs, so agreement on the split alone cannot validate the predicted flow. This demonstrator provides no flight dry-mass check.

## Installed geometry

The editor uses integer percentages of usable mount dimensions. The F-1 cluster limits exit diameter to keep adjacent bells clear. Comparing the actual editor defaults per bell with the same references includes the effects of that clearance and slider rounding.

| Mount | Mass error | Vacuum thrust error | Specific impulse error |
|---|---:|---:|---:|
| Single F-1 | −2.1% | −2.7% | −0.2% |
| Five F-1s | −2.9% | −2.9% | −0.9% |
| Five J-2s | −2.8% | +1.1% | −1.3% |
| S-IVB J-2 | −2.1% | +1.2% | −1.2% |
| Bare J-2 | −6.3% | −3.4% | −1.0% |

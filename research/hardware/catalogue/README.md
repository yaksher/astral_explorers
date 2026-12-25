# Implementation data for the real-hardware catalogue

Start with the **[dimensions, masses and ratings](ratings.md)**. The historical [design list](../../../design/parts.md) has 45 initial choices and three deferred choices. Its 48 numbers map to 77 records here, counting size settings, mechanism variants and the strut tool. Six engine packs replace individual placements. The nine [reserve candidates](reserve.toml) were deferred in that proposal. Their hardware is now in the playable catalogue.

For current behavior and assumptions, see [hardware models](../../../design/hardware.md), the [player hardware guide](../../../design/hardware-guide.md) and the [stock manifest](../../../content/parts.toml). The research records retain their original measurements and estimates. Implementation boundaries and ratings can differ from the survey.

The strongest constraints found while assembling the data are in the [tank and propulsion checks](ratings.md#tank-and-propulsion-checks).

- The eight-part Electron and MarCO example fits the modeled static clearances and lifts **12.5 t at 1.55 times Earth weight**. It uses a 44 kg fairing. The Atlas shell would weigh more than the entire Electron upper-stage propellant load. [Electron guide, p. 23](https://rocketlabcorp.com/assets/Electron-Payload-User-Guide-7.0-v6.pdf#page=23)
- A full Centaur proxy takes **444 s** to drain on two RL10s against a **450 s** single-run limit. At 2.5 m diameter the shorter transfer preset takes about **406 s** on one. One engine on the full-size shell would need another firing.
- The Apollo ascent engine reaches its 460 s life with about **18 kg** of usable propellant remaining at nominal flow. This difference is small relative to the rounding in the source. On descent the 17,510 lb engine throughput limit leaves about **878 kg** of usable liquid. Keep that mass aboard. Apply the first of the time, throughput and supply limits reached. [LM main propulsion, MP-1 to MP-3](https://www.nasa.gov/wp-content/uploads/static/history/alsj/LM09_Main_Propulsion_ppMP1-22.pdf#page=2)
- One Hubble wheel unit can supply only **0.7 N m**. The complement provides redundancy across axes. Replacing high-authority game wheels one for one will greatly change turn times. Use jets for fast maneuvers and momentum unloading. [HR195, table 3.8](https://ntrs.nasa.gov/api/citations/19980027609/downloads/19980027609.pdf#page=91)

## Reading the data

| Data file | Selection | What to look for |
|---|---|---|
| [launch.toml](launch.toml) | 01–10 and six mounts | Paired sea and vacuum ratings, nozzle dimensions, solids and integrated carriers |
| [spacecraft.toml](spacecraft.toml) | 11–17 | Per-jet ratings, minimum impulse, throttle restrictions, service limits |
| [tanks.toml](tanks.toml) | 18–20 | 18 presets with feed, charge and matching propulsion, including 1.25 and 2.5 m |
| [fittings.toml](fittings.toml) | 21–25, 37–38 and strut | Release energies, keep-out diameters, docking conditions, landing work |
| [payloads.toml](payloads.toml) | 26–36 | Contents of each cabin, trim, parachute groups, energy, power and pointing |
| [airframes.toml](airframes.toml) | 39–40, 43–48 | One panel, body section or gear unit per placement |
| [jets.toml](jets.toml) | 41–42 | Certified engine, installed pod, fuel-flow points and cruise assumptions |

Each `[[part]]` has an ID beginning with its design number or reserve name. Read `boundary` before adding masses. Search the file for the ID to see its source URLs, locators, model rationale and exceptions. The original [survey](../INDEX.md) supplies visual references. The live [game manifest](../../../content/parts.toml) records the implemented values.

| Field | Interpretation |
|---|---|
| `p` | Published values or direct unit conversions. Some are maxima, requirements, family data or test conditions. Read the field qualifier and note. |
| `m` | Calculations, estimates and gameplay choices. Combine the two disjoint maps for a complete record. The table marks these inputs **≈**. |
| `dry_kg`, `fuel_kg` | Mass at depletion and usable charge. A trapped allowance already in dry mass stays aboard. Add crew and cargo separately. Reference vehicle and subsystem numbers never add to the total automatically. |
| `height_m`, `width_m`, `depth_m` | Axial length, transverse width and third dimension. Use the reported stowed or deployed state. A keep-out box includes empty space. The larger transverse extent controls circular clearance. |
| `feed`, `of` | Compatible resource family and oxidizer-to-fuel mass ratio. Lowercase `ascent` is the GR-1 monopropellant. The *LM ascent engine* takes Aerozine 50 and nitrogen tetroxide. |
| `[[pack]]` | Replace the named count of engines with this whole dry mass and mount. Inherit feed, per-engine performance and sources. Overrides set allowable starts and number of steerable engines. |
| `burn`, `published_trim` | Separate ordered arrays for estimated solid curves and published Apollo 11 trim. Their axes are defined below. |

Use SI, degrees for fields ending in `_deg`, radians for `_rad`, seconds for specific impulse and explicit electrical units. `_lb_s` preserves the two original APS flow readings. Calculations use 0.45359237 kg/lb, 4.448221615 N/lbf, 0.0254 m/in and `g₀ = 9.80665 m/s²`. Retained digits allow the sums to be reproduced. Treat inferred masses and closure dimensions as provisional. For sensitivity tests vary assumed shell and equipment masses by ±30%, inferred engine dimensions by ±15% and unmeasured specific consumption by ±20%. These ranges are sensitivity tests only.

## Propulsion and storage

**Liquids.** Use `vacuum_n` for thrust, `isp_s` for vacuum Isp and `gimbal_deg` for maximum deflection from neutral. Compute full-power mass flow as `Fvac / (g₀ Ispvac)`. Divide total flow by `1 + of` for the fuel share. For 01–04 interpolate Isp in pressure between vacuum and 101325 Pa and scale thrust by the Isp ratio, as in [Spec](../../../src/craft/catalog/spec.rs). Retain both published endpoint pairs where available. The implied flows differ by less than 1%. For a liftoff readout use the cited sea thrust. Above one atmosphere new pressure data would be needed.

For 05–08 and 11–17 start with vacuum operation only. A first thin-atmosphere approximation subtracts `p Aexit` from commanded vacuum thrust at unchanged flow. Use the exit diameter where known, the modeled skirt for 05 and 07, and 08’s theoretical sea point for its pressure slope. Keep this approximation within a 10% pressure loss. Beyond that, inhibit the burn pending an off-design model. For a jet without exit data use its vacuum rating only in negligible pressure. Never give a vacuum-only engine full sea-level performance through a missing curve.

- `starts` includes ignition. `restarts` counts additional ignitions. `max_run_s` resets per start. `life_s`, `throughput_kg` and `total_impulse_ns` accumulate. Absent service limits are unknown. Disable a throttle below `min_n` or `min_fraction × vacuum_n`. Keep Isp constant unless the record specifies a range. For 16 select the low band or full thrust explicitly.
- For 11 and 12 accumulate requested impulse until it reaches the minimum bit. One pulse costs `bit / (g₀ Isp)` kg and takes `bit / thrust` seconds. For a simple unregulated GR-1 interpolate available thrust between 0.4 and 1.1 N with remaining fill. For 12 sum the force and moment of each firing axis. For 13 and 14 the table groups three and eight chambers respectively.
- **Solids.** The time and thrust pairs run from 0 to 1. The shapes represent a broad plateau or a regressive burn. Normalize the trapezoidal area `B` to give ground impulse `B × peak_n × duration_s` and ground Isp `impulse / (g₀ fuel_kg)`. An assumed 8% vacuum gain is slightly below the first-stage liquid examples. Multiply both peak thrust and Isp by it for vacuum. Feed the normalized trace to `burn_curve`. This consumes the entire charge at the listed time at either pressure. No restart or throttle. The ground-Isp check of 220–280 s screens gross inconsistencies in these two estimates.

**Tank volume.** For a mixture with mass ratio `r`, use `V = mass × (1/ρfuel + r/ρoxidizer) / (1+r)`. For one liquid use `mass / ρ`. The density arrays list fuel first. These constant bulk values in kg/m³ are enough for capacity comparisons. Temperature, pressure, densification, feed losses and boil-off remain separate work.

| Fluids | kg/m³ | Reference |
|---|---:|---|
| RP-1, liquid hydrogen, liquid oxygen | 810, 71, 1142 | [NASA, table 7](https://ntrs.nasa.gov/api/citations/20120003308/downloads/20120003308.pdf#page=16) |
| MMH, nitrogen tetroxide | 878, 1440 | [NASA, table 7](https://ntrs.nasa.gov/api/citations/20120003308/downloads/20120003308.pdf#page=16) |
| Aerozine 50 | 899 | [NASA, 56.1 lb/ft³](https://ntrs.nasa.gov/api/citations/19700004114/downloads/19700004114.pdf#page=22) |
| Hydrazine, ASCENT | 1010, 1470 | [NASA, table 23](https://ntrs.nasa.gov/api/citations/20200013062/downloads/TP-2020-220152.pdf#page=50) |

Retain the tank’s occupied fraction when resizing. Follow [TankShape](../../../src/craft/tank.rs) with `v = V/V₀` and `s = A/A₀` for closed frusta. Multiply charge by `v`, shell mass and impact work by `0.65s + 0.35v`. For resized solids, scale peak thrust by base area and time by charge ratio divided by thrust ratio. Recompute demand against the named engine. Treat small spacecraft packs as fixed layouts. In particular the two ascent tanks flank the cabin and leave the middle empty.

The checks compare nominal usable volume with a gross envelope. The Falcon core’s **93%** is tight. Its load split, engine masses and packaging need particular scrutiny. The Saturn totals combine a historical stage mass breakdown with a different set of engine ratings. Restore the four fins once to recover the S-IC airframe subtotal. Each skirt surrounds the upper engine. Adding every axial envelope end to end counts overlap twice.

## Airframes, recovery and power

**Panels and propulsion.** For a wing, read height as root chord, width as thickness and depth as exposed semispan. Use `mount_depth` for span and `wing_area` for one trapezoid. With incidence and deflection in radians, start with `CL = clamp(slope × (incidence + effectiveness × deflection), ±cl_max)` and `CD = zero_lift_cd + induced_drag_factor × CL²`. Force uses dynamic pressure times area times the coefficient. The game sweep angle follows the mid-chord. These low-speed estimates do not cover shock drag, post-stall moments or hypersonic fin loads. Count a moving panel’s footprint once.

For jets rotate the axial pod dimension to the jet socket’s local Z. Both use liquid fuel only, requiring breathable air. The [ICAO Block C record](https://www.easa.europa.eu/en/downloads/131424/en) supplies the PW1524G fuel flows. The [Honda development sheet](https://www.ras.de/wp-content/uploads/2021/04/anlage_h2_hondajet_triebwerk.pdf#page=2) gives a preliminary cruise bound. A first playable model can use these assumptions.

1. At sea-level static, linearly interpolate idle, approach, climb and takeoff flows at 7%, 30%, 85% and 100% rated thrust. Off is zero. Lag commanded throttle by the listed first-order spool time. Cap at continuous rating after 300 s at takeoff power.
2. For subsonic trials, scale installed static thrust by `(ρ/1.225)^0.8 × (1 − 0.35 Mach)` with the density ratio capped at one. This gives roughly 30% at 0.4 kg/m³ and Mach 0.75. Treat ram drag and density exponents as adjustable estimates. Cut off in vacuum. Match the static fuel points by blending their fuel-per-newton values toward `cruise_tsfc_kg_ns` as Mach rises from 0 to 0.75. Multiply by actual thrust. Preserve a nonzero idle flow while running.
3. For a single-rating approximation use `takeoff_n / (g₀ takeoff_kg_s)` as effective fuel-only Isp. A true Mach and throttle map needs more than the current atmospheric intake scalar. Size runway legs for actual static load, then limit brake force to the smaller of the hardware cap and friction coefficient times instantaneous normal force.

**Cabins and power.** Charge occupied crew mass separately. For MarCO count the 1.5 kg internal cold gas once. An initial fine-pointing proxy is a 0.1 N pair with a 0.20 m couple arm, giving 0.02 N m and consuming 0.0004 kg/s at the estimated 500 m/s exhaust speed. The full deployed shape needs more room than the stowed launch envelope. Use external pointing and power for the Voyager bus and external RCS for crew maneuvering.

The historical proposal used 1 Wh per EC. The playable game uses 1 kJ per EC, so 1 EC/s equals 1 kW and 1 Wh equals 3.6 EC. For the implemented power model, see [electrical hardware](../../../design/hardware.md#electrical-hardware).

The survey used the Sojourner deck’s Mars reference at about 1.52 AU and 1 AU for Hubble and MarCO. Its proposed scaling included the squared reference-to-actual distance ratio, lit fraction and positive solar incidence cosine. MarCO’s separate Mars datum could override the distance approximation. The proposed MMRTG ageing model gave `110 × 0.975^years` W in darkness. A 1440 Wh battery covers 12 hours at a steady 120 W before losses. The surveyed Hubble wheel momentum allows about 377 s at full torque from rest.

**Return and touchdown.** The Apollo trim table in [payloads.toml](payloads.toml) is for heat-shield-first entry at the tabulated attitude. Interpolate lift and drag independently in Mach using the circular base area. Bank rotates lift. At Mach 0.9 the printed lift and drag give a slightly different ratio from the report’s ratio column. Use the two coefficients. The separate `entry_cd` for Mercury is a blunt-body estimate. These are starting values for an entry model. Heating and stability still require testing.

For parachutes, `area_m2` already covers the whole group. [Airframe](../../../src/airframe.rs) uses effective drag area, so pass `chute_area = cd × area_m2`. Mercury gives 203 m² and Apollo 992 m². At sea-level density the ideal steady descent speeds are about 9.3 m/s at 1100 kg and 9.4 m/s at 5511 kg, respectively. These omit hull drag, reefing transients and wind. Preserve the [recovery gates](../../../src/recovery.rs). A packed case, nominal canopy disk and effective drag area are different quantities.

Use `absorption_j` per leg for landing work. Compare with `½ m v²` plus gravitational work over compression, using the actual supported mass. For the lunar leg integrate the two force plateaus in order. Real load sharing depends on slope and contact order. For release fittings, relative speed is `sqrt(2 E / reduced_mass)` with equal and opposite impulses. Require clearance before ignition. Keep the Lightband upper half with the payload. For docking check the specified approach windows before soft capture and the IDSS combined load cases after latching.

## Shared game defaults and open checks

[Spec](../../../src/craft/catalog/spec.rs) needs fields that the sources seldom supply. For an initial test use the nearest [stock profile](../../../content/parts.toml) as a calibration reference. The following defaults are gameplay estimates.

- Center a uniform cylinder or box at its geometric midpoint until a component breakdown is available. For an axial cylinder use `Iaxis = mr²/2` and `Icross = m(3r² + h²)/12`. Put empty and liquid masses at their own centers. Recompute the combined center and inertia after staging. Use installed pack offsets through the parallel-axis rule.
- Use 850 K for tanks, 1450 K for engine exteriors, 1800 K for shielded return capsules and the 1100 K default elsewhere. These approximate stock failure thresholds. Preserve the normal profile drag, compliance and attachment defaults unless a specific model above overrides them.
- For impact work, use `dry_kg × (stock impact / stock dry)` for the closest profile. For example, the Aster capsule gives 562.5 J/kg and the Pico engine 230 J/kg. Keep leg absorption, wheel compression and release energy separate from structural failure work. Scale a reference crush depth with the part’s axial length. Confirm the result in drop and reentry trials.

Outstanding checks include actual socket geometry, loaded centers of mass, collision sweeps with gimbals and deployables, cryogenic storage, feed routing, transient fuel flow, structural and thermal failure and the [five flight comparisons](../../../design/parts.md#try-to-remove-a-part). No component estimate establishes mission performance.

## Reproduce the tables

From the repository root with Python 3.11 or newer, run `python3 research/hardware/catalogue/check.py`. After a TOML edit use `--write` to refresh [ratings.md](ratings.md) and rerun without it. The offline check verifies coverage, source fields, positive mass and dimensions, selected geometry and mass sums, compatible feeds, flows, burn integrals, clearances and table freshness. It does not fetch sources or fly the craft.

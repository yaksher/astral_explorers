# Flight hardware

The [stock manifest](../content/parts.toml) contains game presets. Dimensions are in metres, masses in kilograms, vacuum thrust in newtons and specific impulse in seconds. These models remain provisional. See the [proposed parts catalogue](parts.md) for the selection and the [hardware survey](../research/hardware/INDEX.md) for the underlying references.

## Saturn lunar stack

[Table 2.14 of NASA's launch vehicle study](https://ntrs.nasa.gov/api/citations/19920021714/downloads/19920021714.pdf#page=85) gives the stage weights, propellants, dimensions and engine counts. The [shell records](../research/hardware/catalogue/tanks.toml) subtract the complete installed engine section, including its frame and plumbing. Interstages carry their own mass. The four [S-IC fins](../research/hardware/catalogue/airframes.toml) weigh 231 kg apiece and come off with the first stage. Each has 16° mid-chord sweep. The S-IVB shell includes the 0.9144 m instrument unit. Each cluster takes one throttle and gimbal command. Four outboard engines steer together on each Saturn five-pack. The central engine stays aligned with its mount. The moment calculation uses only the turning engines’ share of the thrust.

| Stage | Diameter | Propellant | Usable load | Installed propulsion | Vacuum rating |
|---|---:|---|---:|---|---:|
| S-IC | 10.06 m | Kerosene and liquid oxygen | 1,974 t | Five F-1s | 38.882 MN, 304.1 s |
| S-II | 10.06 m | Liquid hydrogen and oxygen | 447.3 t | Five J-2s | 5.115 MN, 424.9 s |
| S-IVB | 6.61 m | Liquid hydrogen and oxygen | 107.4 t | One J-2 | 1.023 MN, 424.9 s |
| Descent | 4.27 m | Storable pair | 8.82 t | One TRW LM DPS | 44.037 kN, 305.8 s |

The [stock mounts](../content/parts.toml) use gameplay strength ratings. Each S-IC fin root and its patch of tank wall carry 2.8 times the ordinary fitting load before yielding. Both full-width faces of the S-IC and S-II separation rings carry 1.35 times the ordinary load. Brief steering corrections near peak dynamic pressure leave the stack intact. A sustained tumble can tear off fins or break an interstage. See the [ascent and tumble checks](../tracker/14.md#saturn-v-tumble-at-400-ms).

The [F-1 and J-2 records](../research/hardware/catalogue/launch.toml) supply the installed ratings, with 265.4 s sea-level impulse for the F-1. Off-design pressure knots are estimates. The lander follows the [Apollo descent propulsion description](https://www.nasa.gov/wp-content/uploads/static/history/alsj/LM09_Main_Propulsion_ppMP1-22.pdf). During a burn pressure changes thrust at constant mass flow. Stock liquid pairs use family-specific mixture ratios. [Custom engines](engine-model.md) replace the catalogue mass with the bell and feed hardware estimate. Stock Saturn parts include stage support structure in their masses, so these values can differ even at a similar thrust. Throttle limits, restart counts, residuals and boil-off are simplified. The instrument unit represents attitude control with the game's electric torque model.

The game flies a 12.03 t direct-descent lander with the Eagle command cabin, descent deck, folding gear and full-length LM DPS. Its single axial stack omits a separate ascent vehicle and return trip. The cabin's electric torque control approximates the attitude jets. The release ring includes the engine shroud and uses an estimated 5.2 kJ spring to clear the S-IVB at about 1 m/s. The pilot checks terrain across the deployed footprint before choosing its landing site.

The [Saturn V example](../examples/saturn-v.craft) encloses Eagle and its folded legs in a four-panel fairing with a 6.40 m diameter, 9.75 m barrel and 4.25 m nose. The lower 3.73 m of the barrel curves out from the 4.27 m base. A 1 m cylindrical spacer lifts the lander separator so the folded footpads clear the shoulder. The four panels release with the S-IC. The spacer and base stay on the S-IVB. See the [clearance and staging checks](../tracker/13.md#smooth-fairing-shoulder). The [faceted cabin and octagonal deck](../src/eagle_mesh.rs) use the same circular clearance and contact envelopes as before. The dish, equipment bays and ladder are visual details.

A buried rocket engine between a larger circular support and a matching separation ring gets a cylindrical shroud. The end faces must meet concentrically and match to the nearest centimetre. On release the sleeve leaves with the ring and the exposed bell uses its own diameter. The extra reinforcement on large shells increases axial capacity with the cube of the bore above 2.5 m diameter. Small fittings on large hosts retain the smaller rating.

## Vertical stack separator

The [adjustable ring](../src/craft/separator.rs) is 0.20 m tall. Its single diameter ranges from 0.20 to 15 m. It starts at 1.25 m and fits a flush socket on placement. When inserting between two different sizes, the upper socket takes priority. The slider snaps to either face. Moving a configured ring keeps the chosen size.

The standard 40 kg fitting includes 20 g of charge. The band mass scales with circumference. **Reinforcement** scales 65% of that mass, the ring's stiffness and its wall rating from 50% to 200%. The two fittings gain the selected rating independently where the adjoining socket spans the ring. A narrower socket uses the baseline for that bore. Impact capacity follows band mass.

The adjustable ring's axial compressive yield is five times the ordinary fitting rating at the same bore. At 2.5 m and 100% reinforcement, either matching face yields at 3.75 MN in pure compression and 0.75 MN in pure tension. Reinforcement multiplies both ratings on matching faces.

**Explosive charge** ranges from 0 to 500 g. The game assigns 100 J per gram for axial separation. The gold stripe turns white at zero, when the joint still opens but supplies no impulse. Staging and manual release use the same [ejection solver](../src/ejection.rs). It reserves 0.25% at each fitting for structural response and applies opposing impulses at the same point. Spent material stays with the discarded ring. The charge has no separate blast or timer.

## Nose cones and recovery sockets

**Atlas nose** and **Electron nose** in Aerodynamics close the front of a stack. They use the [fairing survey](../research/hardware/catalogue/fittings.toml) envelopes, including the estimate of 2,100 kg for the Atlas cover. Each remains a single closed part. Payloads stack below its base. For a working enclosure use the separate [deployable Fairing](../README.md#protect-a-payload-with-a-fairing).

**Fairing** has an inline ring, a curved shoulder and a parabolic nose. The shoulder follows a cubic curve that meets both the base and the barrel with zero slope. Its length is 3.5 times the change in radius, with a minimum of 25 cm before capping it at half the barrel length. The 90 kg ring is 2.5 m across for barrels up to 3.75 m. For wider barrels its diameter is two thirds of the barrel diameter, rounded to the nearest centimetre. Shell mass uses 6 kg/m² of skin plus 2 kg of latches per piece. The simulation integrates the surface area, centroid and inertia over the mesh bands. Fit uses the initial oriented part envelopes, including stowed landing pads. A closed shell supplies one pressure and heating site and a tapered outer contact hull. Enclosed parts retain their mass, joints and thermal connections. A staged release selects the open assembly. A manual override updates the remaining assemblies once and removes a spent release-only row. Released panels tumble for 12 seconds using the local gravity and air density at release. They are visual effects and cannot strike another vehicle.

Mercury and Columbia keep a 0.57 m and 1.15 m upper socket respectively for recovery packs. The [capsule dimensions](../research/hardware/catalogue/payloads.toml) set the outer envelope. Each cross-section between the ends is estimated. The fixed nose profiles specify a list of depth and radius pairs, in metres, from the upper end to the base. One set of frusta drives surface mounts, ground rims, vehicle contact, exposed areas and the uniform-density mass and inertia calculation.

## Adjustable tanks and booster cases

Placement fits a diameter only when the adjoining circular face can join
flush. At a free socket, a cylindrical tank matches both diameters to that
face. A manually tapered tank or adjustable adaptor fits only its touching
end and retains the free diameter. **Ctrl**-inserting at an occupied joint
fits each eligible end independently. Height retains its setting.
This fit happens on placement. Later slider edits, including **Shift** free
adjustment, remain independent of neighboring parts.

Drag a size slider in either assembly room to use 0.25 m increments. The diameter at each end also snaps to the touching part's diameter within half a step. Amber ticks mark those fits, including nonstandard sizes. Hold **Shift** during a drag to release both snaps. For finer control, pull the pointer up or down away from the track, then drag sideways and release there. This reaches every quarter-metre step on a tall tank. With Shift held, fine adjustment moves a circular dimension by 1 mm per pointer unit. Use **−/+** for 1 cm adjustments or **Ctrl** with those buttons for 10 cm on tanks, adaptors and motors. Only the edited part and its linked copies change.

A solid case has one diameter slider. It takes the nearest matching size from either end. You can hang it under a stack, fit it over a separator or adaptor with **Ctrl**, or strap it to a side as before. Attaching a part above the case replaces its integral nose with a flat socket. A covered nozzle has a shroud and cannot fire until exposed. Allow a separation row below an upper-stage motor.

Each stock shell supplies the starting dimensions, exterior finish and effective loading. Each placement stores its top diameter, bottom diameter and height in integer micrometres. KSP15 writes these dimensions as decimal metres. This preserves a 1.905 m Mercury socket or a 0.432308 m Lightband ring when the other end changes. Free circular sliders resolve millimetres. Different copies in one symmetry group keep the same settings. External volume is πh(a² + ab + b²)/12 for diameters a and b. Usable mass follows the volume ratio to the preset, so its nominal domes and unused space stay included. As a game approximation, 65% of the dry mass follows closed surface area and 35% follows the load volume. The impact budget uses the dry mass ratio.

The dry stack adaptors use the same three dimensions. Their collars occupy 12 cm at each end, including on a reverse taper. Their mass follows the ratio of closed surface areas to the preset, with no propellant. A structural tear cuts the transition halfway between collars.

The contents selector allocates the full mass budget to liquid fuel, oxidizer
or a mixture. At build time, mixed tanks use the summed full-limited component
mass flows of connected dual-resource main engines. If none are connected,
dual-resource RCS motors set the split. Without either, the tank uses its
surveyed O/F ratio, or the 45% LF and 55% Ox default. The manifest's
`oxidizer_ratio` is kg of Ox per kg of LF. [Custom engines](../README.md#design-a-liquid-rocket-engine)
override the stock ratio with the selected propellant's ratio. The two liquids
drain independently across open feed paths. A solid booster keeps a cylindrical
case and carries a private charge. A wider case increases nominal thrust in
proportion to cross-sectional area. Length increases burn duration through the
additional inventory. These are gameplay scaling rules. The catalogue's
propellant labels describe the reference hardware.

The attachment and collision hulls use the same end radii as the mesh. A tapered tank uses a uniform frustum to approximate distributed dry and wet mass. Centre of mass, inertia and end-face shielding use that shape. A transverse rupture divides at the half-volume plane so both halves keep equal inventories. A half-damaged shell leaks one fitted liquid capacity per minute. Progressive fires consume one fitted capacity in 1.2 seconds. Torn halves each release their own share. Invalid resizes roll back when they would strand a mounted part, weld or strut.

Side welds join cylinders or [two tanks with opposite tapers](../examples/tapered-weld.craft). On parallel tank axes, one wall must gain radius at the same rate the facing wall loses it. Project both edges onto the sloping line of the seam. At least 20 cm must overlap along that line, with a normal gap from −1 mm to 21 mm throughout. Checking both ends covers every intermediate point on straight walls. Without a weld the same two ends can bear compression. A single touching rim, skew tapers and dry adaptors do not qualify.

## Solid motors and small jets

The PSOM-XL uses the [PSLV C25 strap-on](https://www.isro.gov.in/PSLV_C25.html) anchors of 12.2 t, 718 kN and 50 s. The [ESA P120C firing](https://www.esa.int/Enabling_Support/Space_Transportation/P120C_solid_rocket_motor_tested_for_use_on_Vega-C) gives 142 t, 4.65 MN and 135 s. The game treats those peaks as sea-level values and estimates vacuum peak at 1.08 times the quoted thrust. The normalized time and power knots are estimated. Vacuum Isp is peak vacuum thrust times the area under the time trace in seconds, divided by full charge mass and 9.80665 m/s². The resulting full charges average about 85% and 58% of peak and deliver 275.6 and 280.7 seconds vacuum Isp. These figures match the thrust budget of the game profiles.

At ignition the scheduler ties remaining mass to integrated impulse. Each short constant-rate band preserves the area of its linear slice. A cutoff inside a band consumes only the accepted time. The charge keeps burning after separation. Pressure affects thrust through Isp while the mass schedule stays fixed. Short-loading a case shortens the burn.

The [spacecraft survey](../research/hardware/R2/report.md) informs four one-nozzle jets. GR-1 and MR-80B draw liquid fuel alone, including in vacuum. R-4D and the Surveyor vernier use both liquids. Mounted orientation, the reaction or main throttle role, local damage and reachable feed paths determine actual thrust. Low-pressure performance and small-nozzle dimensions include estimates.

## Liquid engines and thrust frames

Use [launch ratings](../research/hardware/catalogue/launch.toml) and [spacecraft ratings](../research/hardware/catalogue/spacecraft.toml) to distinguish individual engines from their complete installed packs. The two nine-engine bases include carrier mass and a central chamber surrounded by eight outboard chambers. Each Saturn five-pack has a centre and four outboard engines. The Centaur twin has two chambers across its diameter. Pressure curves apply to the complete mount. All movable bells on a mount share a steering direction.

Stock nozzle dimensions set the visible exit plane, gimbal bearings, contact rims and exhaust origins. The geometry check rejects overlapping exits or exits outside the skirt at neutral steering. The custom editor keeps the same sockets and bounds the editable radius using the nearest neighbour and the edge of the mount. Real hardware dimensions are rounded where known. Spacing, frame thickness, pipework, some exit diameters, off-design thrust, impact resistance and heating limits are estimates. LMDE is a recessed installation for smaller craft. The demo uses the full-size LM DPS.

Rutherford and Merlin offer a single first-stage engine, nine-engine base and long vacuum version. The vacuum engines use the estimated 0.55 and 3.1 m engine envelopes. **J-2** gives a 2.05105 m individual engine with thrust vector control. **S-IVB J-2** includes the wider thrust frame and stage power generation. The [Rocketdyne record](../research/hardware/catalogue/launch.toml) supplies the J-2’s theoretical sea-level and rated vacuum impulse. Their ratio scales thrust at constant mass flow. RL10 offers single and twin mounts. RS-25, F-1, LM APS and AJ10-137 are independent engines. The shared fuel model allows the same liquids to feed each type, including the options flagged for later comparison in the design shortlist. Stock engines use their surveyed family ratios. Custom engines use the selected fuel’s ratio. The game does not track chemical compatibility.

### Engine models

The [vehicle mesh](../src/vehicle.rs) uses the same [rocket hardware](../src/engine_mesh.rs) in the bay and in flight. The picker and staging icons show the neutral stock model. The frame stays with the stage while the chamber, feed lines and nozzle turn together on each bearing. The J-2 and S-IVB J-2 share an engine and use different mounts. The recessed LMDE sits inside a deeper collar than the full-length LM DPS.

The shapes are interpretations at game scale. The [F-1](https://ntrs.nasa.gov/api/citations/19650013319/downloads/19650013319.pdf#page=10) has a large turbine exhaust duct that feeds a manifold around the ribbed skirt. The [RS-25](https://ntrs.nasa.gov/api/citations/20150016518/downloads/20150016518.pdf#page=5) has a dark, closely banded jacket and external plumbing. Paired electric motor housings distinguish [Rutherford](https://rocketlabcorp.com/assets/Uploads/Its-a-Test-Press-Kit3.pdf#page=3). The Merlin generator exhaust runs down the side on the booster and into the extension on the vacuum model. The [Apollo engines](https://www.nasa.gov/wp-content/uploads/2023/04/sp-4545.pdf#page=87) use compact valve blocks and braced mounts.

Custom engines retain those fittings. Sixteen axial intervals sample the [engine designer’s contour](engine-model.md). Hoops, seams and duct ends follow the resulting surface, including impact folds. Changing the bell length moves the exit by that distance. The chamber stays in place. Stock internal contours and the placement of individual pipes are visual estimates. Performance uses catalogue data or the custom flow calculation.

The [MR-80B](https://ntrs.nasa.gov/api/citations/20110008519/downloads/20110008519.pdf#page=58) and [GR-1](https://ntrs.nasa.gov/api/citations/20160012300/downloads/20160012300.pdf#page=13) have different valve bodies. The [Surveyor vernier](https://commons.wikimedia.org/wiki/File:Surveyor-vernier-engine.jpg) uses an open bracket. The solid motors have separate case markings and nozzle profiles inspired by the [PSLV strap-ons](https://www.isro.gov.in/PSLV_CON.html) and [P120C](https://www.esa.int/ESA_Multimedia/Images/2018/02/Attaching_the_nozzle_to_the_P120C). The [JT8D](https://www.dvidshub.net/image/752257/jt8d-engine), [HF120](https://global.honda/en/technical-review/PDF/026-2/026-2_1e.pdf) and [PW1500G family](https://prd-sc102-cdn.rtx.com/-/media/pw/products/commercial-jet-engines/pratt-and-whitney-gtf/family/files/pw_gtf_pc_pw1500g_2021_web.pdf#page=2) informed the fan faces, nacelle proportions and exhaust ducts.

## Landing gear

Each deployable ring carries four linked legs. The [Surveyor and Eagle records](../research/hardware/catalogue/fittings.toml) supply the reference pad sizes and stance. The game uses four legs even on the light Surveyor assembly. Eagle fits the 4.27 m descent deck and clears the long LM DPS bell.

| Ring | Mount diameter | Distance across opposite pad centres | Pad diameter |
|---|---:|---:|---:|
| Surveyor | 1.25 m | 3.96 m | 0.30 m |
| Eagle | 4.27 m | 8.5126 m | 0.9144 m |

The swing path reaches beyond the deployed stance. Inspect the whole stroke in the assembly room after changing a side stage. Each ring uses a common 2.4 s stroke and torque limit. The hinge location, strut clearance and aerodynamic area are game estimates. The rendered pads are round and the collision solver bounds each pad with a square.

### Transport wheels

These are original game designs. Each assembly has one radial mount. Both
tyres on a twin share that mount and its impact budget. Reach runs from
the mounting face to the outermost tread along the strut.

| Assembly | Mass | Tyres × diameter | Reach | Rolling / braking | Mount strength | Impact budget |
|---|---:|---:|---:|---:|---:|---:|
| Kestrel fixed | 245 kg | 1 × 1.00 m | 1.67 m | 0.024 / 0.50 | 1.6× | 210 kJ |
| Mammoth fixed | 1,360 kg | 2 × 1.44 m | 3.10 m | 0.019 / 0.46 | 4.5× | 740 kJ |
| Condor retractable | 1,120 kg | 2 × 1.20 m | 2.85 m | 0.021 / 0.46 | 3.5× | 545 kJ |
| Trail drive | 145 kg | 1 × 0.92 m | 1.31 m | 0.045 / 0.58 | 1.65× | 146 kJ |
| Quarry drive | 520 kg | 1 × 1.56 m | 2.02 m | 0.045 / 0.58 | 3× | 440 kJ |

Strength scales first yield at the bearing and adjoining local wall patches.
The rest of the vehicle still carries the load through its own joints. A long
leg gives more clearance and increases bending under braking. The impact
budget measures damage from a hard strike. For tested loads on the Earth
runway, see the [roll and brake checks](../tracker/20.md#heavy-wheel-runway-checks).

Each assembly uses one bulk thermal model for its strut, axle and tyres.
Aircraft gear conducts heat at 35 W/(m·K) and the powered hubs at 25 W/(m·K).
The heat limits are 1,150 K for Kestrel, 1,200 K for Mammoth, 1,300 K for
Condor, 950 K for Trail and 1,000 K for Quarry. These are game tuning values.

## Driven rover wheels

The [wheel survey](../research/hardware/catalogue/reserve.toml) sets tire diameters and gives estimates for tread width, hub mass and axle torque. Sojourner uses 0.35 N m and 1 cm/s. Perseverance uses 130 N m and [NASA's 152 m/h flat-ground speed](https://science.nasa.gov/mission/mars-2020-perseverance/rover-components/). The radial installation includes a fixed support. See the [runway walkthrough](../examples/survey-rover.md) for controls.

Trail supplies 2,350 N·m per hub at up to 6 m/s tread speed. Quarry supplies
17,500 N·m at up to 4 m/s. Divide torque by tyre radius to estimate the
available force before rolling resistance and traction limits. This gives
5.1 kN per Trail and 22.4 kN per Quarry. A stalled motor can still draw power.

Each axle follows the tangent of a commanded turn. Terrain contact limits longitudinal impulse by the shared axle torque and tire grip. Housekeeping and robotic joints have priority over wheel motors. The bus pays for positive tractive work and rolling resistance at an estimated 70% efficiency. The parking brake has no regeneration. Wheel inertia, steering delay and rocker-bogie motion are omitted.

## Jet engines and ducts

The [Dove Jet](../examples/ducted-jet.craft) combines a Dove cockpit and two resized 5 m LF sections, Skyhawk wing panels at 4° incidence, a Cub rudder, Archer stabilators at 3°, three Caravan wheels, a dorsal S-duct and one tail engine. This is a game trainer. The [airframe survey](../research/hardware/catalogue/airframes.toml) describes the individual aircraft. The hangar loads the trainer automatically. Throttle up with Z, then use S and W for small corrections towards 3–4° nose up above 62 m/s. The hangar estimates takeoff conditions at rest. In flight, right-click an engine to see how much of its inlet demand can be met.

| Engine | Intake | Static thrust | Fuel at full power |
|---|---|---:|---:|
| Breeze turbofan (Survey) | Integral | 120 kN | 1.165 kg/s |
| Spear reheated turbojet | Two Comet intakes | 160 kN | 4.532 kg/s |
| Ghost turbojet | Comet root intake | 22.2 kN | 0.625 kg/s |
| JT8D-17 low bypass | 727 S-duct | 71.2 kN | 1.15 kg/s |
| HF120 light fan | Integral | 8.845 kN | 0.090 kg/s |
| PW1524G geared fan | Integral | 105.284 kN | 0.7879 kg/s |
| PT6A-140 turboprop | Integral | 13.305 kN | 0.1192 kg/s |

[Palermo's Ghost section](https://museomotori.unipa.it/scheda.php?id=82&lang=en) informs the early turbojet's dimensions, mass and approximate thrust. [NASA's JT8D-17 table](https://ntrs.nasa.gov/api/citations/19780003124/downloads/19780003124.pdf#page=18) supplies bare dimensions, thrust and airflow. The installed JT8D uses a 1.25 m outer cowling. Static fuel rates for both engines and the Ghost's 38 kg/s demand are estimates. The [jet survey](../research/hardware/catalogue/jets.toml) gives the other two pods' installed thrust and fuel flows.

The Comet and S-duct supply turbines. A ramjet needs a Cone or Spike, and a scramjet needs a Ramp or Wedge. Each class shares its available air across the attached aircraft in proportion to the engines’ requests. There is no air tank or manual duct connection. Fuel still requires a liquid fuel path. Engines with an integral intake stay independent. Only Earth supplies oxygen.

### High-speed air engines

Use another engine to accelerate. Point the inlet openings and the engine’s forward axis along the direction of flight. Both the aircraft’s Mach number and its component along each installation must clear the lower limit. The high limit uses the full airspeed. Output fades to zero at the edges of either the engine or intake envelope. All four [fictional engines](../content/parts.toml) have **zero static thrust**. The table gives full power at the design Mach with enough air.

| Engine | Mach range | Pressure (atm) | Design Mach | Net thrust | Air | Liquid fuel | Suggested intakes |
|---|---:|---:|---:|---:|---:|---:|---|
| Dart ramjet | 1.0–4.4 | 0.012–1.2 | 2.5 | 72 kN | 120 kg/s | 3.415 kg/s | Two Cone |
| Lance ramjet | 1.6–5.5 | 0.006–0.7 | 3.4 | 165 kN | 250 kg/s | 8.207 kg/s | Two Spike |
| Arrow scramjet | 3.8–7.4 | 0.003–0.32 | 5.2 | 66 kN | 150 kg/s | 5.099 kg/s | Two Ramp |
| Meteor scramjet | 4.8–9.0 | 0.0015–0.18 | 6.8 | 120 kN | 300 kg/s | 12.486 kg/s | Two Wedge |

| Intake | Family | Rated air (kg/s) | Mach range | Pressure (atm) |
|---|---|---:|---:|---:|
| Comet | Turbine | 38 | 0–3.0 | 0.01–1.35 |
| S-duct | Turbine | 148.3 | 0–1.4 | 0.02–1.35 |
| Cone | Ramjet | 65 | 0.9–4.6 | 0.01–1.25 |
| Spike | Ramjet | 140 | 1.3–5.7 | 0.005–0.8 |
| Ramp | Scramjet | 80 | 3.5–7.6 | 0.0025–0.35 |
| Wedge | Scramjet | 160 | 4.2–9.2 | 0.001–0.22 |

A [ramjet](https://www.grc.nasa.gov/www/k-12/airplane/ramjet.html) slows the air to subsonic speed before combustion. Scramjet combustion keeps it supersonic. The two [inlet types](https://www.grc.nasa.gov/www/k-12/airplane/inlet.html) represent these different compression requirements. Each high-speed duct uses [mass flow](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/mass-flow-rate/) through 80% of a circular area of the catalogue width, capped at its rating. That area is an estimate even for a rectangular ramp. A damaged inlet loses capacity with its health. An additional duct can relieve a shortage, but cannot extend an engine’s own operating range.

### Installed performance estimates

The [maps](../src/craft/catalog/intake.rs) linearly interpolate net thrust or shaft power and fuel flow against Mach in rotating air. The manifest supplies reference thrust and effective specific impulse. Their ratio divided by standard gravity gives the reference liquid fuel rate. The pressure factor rises linearly from zero at the minimum pressure to one at twice the minimum. Above 85% of maximum pressure it falls linearly to zero. The Comet and S-duct can draw still air. Their suction vanishes at 35 m/s of reverse flow. A high-speed intake needs forward motion and reaches full capture efficiency 0.5 Mach above its minimum, then loses efficiency over its final 0.65 Mach.

For a high-speed core the available mass flux is air density times forward speed. Divide it by 160, 170, 90 or 75 kg/(m² s) for Dart, Lance, Arrow or Meteor and cap the result at one. The lower reference fluxes let scramjets operate higher. The Mach curves and pressure window then limit the available force, fuel and air demand. At Mach 2.5, 750 m/s and 0.08 kg/m³ in the full pressure window, Dart gets 60/160 of its rating, or 27 kN, and requests 45 kg/s of air. The inlet allocation reduces delivery only if actual capture falls short of that request. This avoids charging the same loss of density twice.

Conventional turbine charge follows corrected flow, approximated by the square root of the product of relative pressure and relative density at rest. Forward motion adds a fraction of axial dynamic pressure to the static pressure before correction. The assumed fractions are 6% for Caravan, 10% for the integral fans and 20% for Ghost and JT8D. Spear retains its 64% pressure recovery without temperature correction. Wren uses relative density for a naturally aspirated piston charge. The governor maps hold fuel per unit shaft work constant. The disk then converts shaft power to thrust.

Conventional engines can start from rest. Each has an upper pressure limit of 1.35 atm. Rise and fall times below are the estimated time constants for each installation.

| Engine | Upper Mach limit | Minimum pressure (atm) | Rise / fall (s) |
|---|---:|---:|---:|
| Wren 140 | 0.47 | 0.15 | 0.20 / 0.70 |
| Wren 180 | 0.47 | 0.15 | 0.24 / 0.78 |
| Caravan | 0.62 | 0.07 | 0.75 / 1.10 |
| HF120 | 1.05 | 0.035 | 0.95 / 1.30 |
| PW1524G | 1.08 | 0.035 | 2.10 / 2.65 |
| Breeze | 1.15 | 0.035 | 1.65 / 2.10 |
| JT8D | 1.25 | 0.035 | 1.55 / 2.00 |
| Ghost | 1.35 | 0.035 | 1.35 / 1.80 |
| Spear | 2.8 | 0.015 | 1.05 / 1.50 |

The larger estimate for the geared fan represents a slower rotor response. The four high-speed engines have no compressor to spin up. Their much shorter rise and fall times represent combustion response. Dart uses 0.12 / 0.07 s, Lance 0.16 / 0.09 s, Arrow 0.08 / 0.05 s and Meteor 0.10 / 0.06 s.

All off-design curves, pressure recovery, flow limits and response times are game estimates. The [catalogue checks](../src/craft/catalog/air_checks.rs) bound mechanical power against an assumed 43 MJ/kg liquid fuel budget. They do not establish real engine efficiency, thermal endurance, inlet shock stability or a safe aircraft operating envelope.

### Propeller power

The [Grand Caravan EX](https://cessna.txtav.com/en/turboprop/grand-caravan-ex) and [PT6A survey](../research/hardware/catalogue/reserve.toml) give the installed engine 647 kW at the shaft and a 2.5908 m propeller. The throttle, power limit and damage reduce shaft output and fuel use together. The [actuator disk calculation](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/propeller-thrust/) uses local density and airspeed along the propeller axis. Airflow induced through the disk allows a stationary aircraft to develop thrust with zero useful forward power.

Assume 66% of shaft power goes into the disk at rest, rising to 85% at 85 m/s. The resulting 6.095 kN at 85 m/s is about 80% efficient at sea level. Half power at rest gives 63% of full static thrust. Static thrust, fuel use, power losses and the high-speed cutout are estimates. Reverse flow uses the static model. The calculation omits windmilling, shaft torque reactions and detailed propeller wash.

The game fits the engine as a pusher. Its four swept blades and spinner follow the [McCauley 102-inch Caravan EX option](https://mccauley.txtav.com/-/media/mccauley/files/stc_guide.pdf#page=145). Blade twist, chord and cowling shape are estimates. The 0.90 m circular mount accepts a matching fuselage or adaptor. Air loads and displaced water use the sealed casing. A separate 2.5908 m swept disk catches contacts even when stopped, with no water displacement. The estimated 65 kg of blades and spinner sits 1.72 m aft of the mount. The other 235 kg follows the casing profile.

The [PT6A-140 reference speed of 1,900 rpm](https://www.easa.europa.eu/sites/default/files/dfu/EASA_IM.E.094_TCDS_Issue_3_20230327.pdf#page=9) sets the full-command governor target. At part load the game scales target rpm by the cube root of the available drive command, an approximation for a similar propeller operating point. The disk receives the evolving shaft power. Rotation follows the accepted burn intervals through separation and save/load.

### Wren tractor installations

The two Wren engines are fictional piston installations. The engine, spinner and propeller share one part. Both attach to a 1.30 m rear rim and pull along the part’s forward axis (+Y). The disk centre is 0.24 m aft of the spinner tip and its contact volume extends 0.055 m to either side. The sealed casing widens to the rear rim over 1.20 m. The [installation data](../src/craft/catalog/intake.rs) specify each rotor’s share of dry mass. The inline two-seat command cabin weighs 210 kg and is 2.40 m long with matching rims at both ends.

| Part | Shaft power | Propeller | Governed speed | Dry mass including rotor | Rotor | Static thrust | Liquid fuel |
|---|---:|---|---:|---:|---:|---:|---:|
| Wren 140 | 140 kW | 2 blades, 1.90 m | 2,400 rpm | 140 kg | 18 kg | 3.900 kN | 0.011 kg/s |
| Wren 180 | 180 kW | 3 blades, 2.00 m | 2,400 rpm | 165 kg | 24 kg | 4.771 kN | 0.014 kg/s |

These are game estimates at full power, 1 atm and 1.225 kg/m³. The integral intake supplies ambient oxygen. Both use the Caravan disk losses with a lower estimated Mach cutoff. The [manifest](../content/parts.toml) uses `air_engine` for the installed map of each piston engine and turbine. Static thrust divided by effective specific impulse and standard gravity gives the rated liquid fuel flow.

At 40 m/s in forward flight the 140 and 180 kW disks deliver 2.238 and 2.828 kN respectively. The integral intake needs oxygenated air and a connected tank must supply liquid fuel. A tank behind the cabin can feed the tractor. Removing that connection stops thrust even while the spinner coasts. Cutting off the throttle or losing all shaft power has the same effect. The two tractors retain independent shaft speeds and phases.

### Engine response in flight

The [drive model](../src/craft/routing/response.rs) stores a normalized response for each physical airbreather. A propeller also retains its azimuth and shaft speed. The throttle and the individual valve setting determine the target after the limiter, damage and available inlet air. Each motor approaches its target exponentially, so one rise or fall time constant closes about 63% of the difference. For a ramjet or scramjet this lag represents the combustor. There is no simulated compressor on those engines.

The scheduler evaluates mean drive over a proposed pulse of at most one control interval. Fuel rate and the installed thrust or shaft-power map use that same drive. A changing rate near depletion is resampled to locate the first empty pool. During a transient, heat, steering, water or the existing near-ground step limit can shorten that interval before propagation. The scheduler samples again at most once, keeping the same valve commands. Once propagation starts, a collision or structural interruption can truncate the constant force and matching fuel rate. Only the accepted time advances the motor, turns the propeller and debits the fuel. Queries read the instantaneous state. Hangar performance, stage capacity and ideal burn planning use equilibrium output.

Closing the fuel valve, cutting throttle to zero or losing fuel, usable air or an intact engine removes powered thrust and fuel draw immediately. The residual spool or shaft speed decays in simulation time and can help a quick restart. Reducing to a smaller positive throttle instead leaves the engine powered while it slows. An unpiloted separated motor keeps its previous valve command and has access only to the fuel and inlet capacity on its own fragment.

## Electrical hardware

One EC represents one kilojoule. A watt-hour is 3.6 EC and one EC/s is one kilowatt. The [payload survey](../research/hardware/catalogue/payloads.toml) gives the electrical budgets for MarCO, the crew capsules and Perseverance. The [station ORU](../research/hardware/catalogue/reserve.toml) carries a 12 kWh cycling allowance. The rover pack and ORU use estimated usable capacities. Each Columbus lab draws an estimated 2 kW for circulation, control and lights. Its 13.5 kW payload allocation is a ceiling for experiments and is not drawn automatically. The crew seats have no continuous life-support load in this game. Wheel draw follows torque demand. A powered joint adds its idle travel cost to the positive mechanical work at an assumed 80% efficiency.

The fixed Sojourner deck measures 0.55 × 0.40 m and has a reference output of 16 W at Mars. The Hubble SA3 stays deployed at 7.1 × 2.6 m with a 0.12 m allowance for the frame. A single wing delivers 2.5 kW near Earth. Both use the same ideal tracking model as the MarCO core. Multiply the 1 AU rating by the square of Earth's orbital radius divided by the square of the current distance to the Sun. A body crossing the line of sight cuts output completely. This omits atmospheric extinction, partial eclipses, self-shadowing, thermal derating and aging. The 110 W MMRTG remains available during eclipses.

### Electric propulsion

The [Deep Space 1 reference](../research/hardware/catalogue/reserve.toml) combines the NSTAR thruster, processor, tank and plumbing into one 48 kg dry assembly with 81.5 kg of xenon. The 30 cm grid delivers 92 mN at 3,100 s specific impulse in vacuum. The bus supplies 2.5 kW including the processor. The throttle and power limit scale thrust and mass flow together at constant specific impulse. The game allows continuous turndown to zero and instantaneous starts. The [two-part probe](../examples/ion-probe.md) shows the difference between a charged battery and sustained solar operation.

Housekeeping loads draw first. Active ion grids share the remaining generation and up to one control interval of stored charge in proportion to their requests. Reaction wheels use the balance. Contact searches debit only accepted time. The local inventory field belongs to one solid case or one xenon pack, so no feed path can move xenon into a chemical motor. A separated wreck retains its gas and loses electrical drive. Vacuum delta-v and maneuver duration assume uninterrupted rated power. Solar and storage limits apply during flight. A powered maneuver still uses physics warp.

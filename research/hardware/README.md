# Real hardware survey · six independent assignments

Build a reference library for the Astral Explorers assembly bay. A player should be able to recognize the hardware, compare alternatives, build an aircraft, launch a satellite and land a crew on the Moon. An artist should be able to block out a part without guessing its scale. An engineer should be able to trace a number back to a specific piece of hardware.

**This is a dispatch plan.** The example names are search leads. No measurements, asset permissions or completed surveys are implied. The six agents can start separately, in any order. R6 also assembles the index after the reports arrive.

## Dispatch

Give each agent this paragraph and one row from the table. Each assignment below names the stock roles it covers. Use the [record guide](records.md) for the common handoff.

> Take assignment Rn in research/hardware/README.md. Read the project instructions, this brief, the record guide and your full assignment. Research public sources, including original-language material where possible. Work only in research/hardware/Rn/ and later submit your assigned check under research/hardware/checks/. Replace Rn with your actual number. Produce report.md, parts.json and any supporting tables. Cite exact variants, operating conditions and drawing or photo references. Document missing data, uncertainty and differences between historical values and proposed game values. Run the packet check before handoff. Leave runtime files, shared trackers, other reports and the stock manifest alone. Return the paths, coverage, best-supported candidates and unresolved issues. Do not wait for another agent to start.

| Agent | Scope | Target distinct records | Checks |
|---|---|---:|---|
| [R1](#r1) | Liquid launch and upper-stage engines | 16 | R6 |
| [R2](#r2) | Spacecraft propulsion, attitude jets and solid motors | 16 | R1 |
| [R3](#r3) | Tanks, stage structures, propellant and storage reference | 12 plus storage table | R2 |
| [R4](#r4) | Crew vehicles, landers, entry and recovery | 14 | R3 |
| [R5](#r5) | Spacecraft bus, power, coupling, surface hardware and robotics | 18 | R4 |
| [R6](#r6) | Aircraft propulsion, intakes, aerodynamic parts and running gear | 18 | R5 |

Aim for **94 records** and a first playable shortlist of 4–6 per packet. Prioritize distinct engineering choices over variants or recolors. If a target cannot be supported, report the shortfall and best next source. Use zero records from other games. Keep future speculative technology in a separate ideas list without mixing conjecture into measured data.

## Assignments

### R1

Provisional presets to cross-check here include `FiveF1`, `FiveJ2`, `J2`, `Rutherford`, `NineRutherford`, `RutherfordVac`, `Merlin`, `NineMerlin`, `MerlinVac`, `RL10`, `TwinRL10`, `RS25`, `F1`.

**Which engines make sense at liftoff, in thin air and on a transfer stage?** Cover early liquid rockets, the first orbital launchers, lunar programs, the Shuttle era, expendable international launchers and modern reusable stages. Compare small and large, pressure-fed and pump-fed, sea-level and vacuum nozzles and an authentic multi-chamber example. Include kerosene, hydrogen, methane and storable pairs.

- Search leads include Goddard, Redstone, RD-107/108, F-1, J-2, RL10, Viking, RD-170 family, RS-25, LE-7A, Vulcain, Vikas, YF-100, Merlin and Rutherford. Pin the exact version and year. Distinguish a single engine from a cluster, verniers and the whole stage.
- For each candidate deliver the [rocket curves](records.md#rocket-curves), envelope, mount and nozzle observations. Separate nominal, maximum and uprated performance. Identify a small launcher, a controllable core and a restartable upper stage. Send propellant names and stage identifiers to R3.
- Map `Main` and `Engine` with alternatives. Leave lander and spacecraft service engines to R2. Check R6's fuel-only mass flow and intake assumptions.

### R2

Provisional presets to cross-check here include `LMDE`, `PSOM`, `P120C`, `GR1`, `MR80`, `R4D`, `SurveyorJet`, `LMAPS`, `AJ10`, `LMDPS`.

**How does propulsion change from a docking pulse to a fixed-duration booster?** Survey at least five solids from strap-ons to small kick stages, four monopropellant thrusters spanning fine control and translation, one cold-gas comparison, one bipropellant attitude set and representative service, ascent and throttleable descent engines.

- Search leads include Scout and STAR stages, Shuttle and Ariane boosters, GEM, H-II and PSLV strap-ons, Soyuz and Apollo attitude systems, MR-series thrusters, ESA spacecraft thrusters, Apollo SPS and LM engines, Surveyor and modern lunar landers. Identify where a quad shares hardware. Separate thrust per nozzle and per pod.
- Record pulse limits, impulse bit, restart and throttle envelopes when published. Include real propellant identity even for a proposed one-resource approximation. Report solid thrust **over the burn** independently from ambient pressure. Compare at least two sizes in one family. Propose bounded diameter and length scaling for the game using impulse, loaded mass and burn duration, with no internal motor construction assumptions.
- Map `Jet` (reaction control), `Booster` and the descent role. Send fuel and oxidizer names to R3. Check R1 for mixed engine versions, chamber counts and pressure endpoints.

### R3

Provisional presets to cross-check here include `SIC`, `SII`, `SIVB`, `SIITaper`, `LunarTaper`, `DescentTank`, `ElectronCoreTank`, `ElectronUpperTank`, `FalconCoreTank`, `FalconUpperTank`, `SmallCoreTank`, `MediumCoreTank`, `CentaurTank`, `MediumUpperTank`, `AscentPropellantTank`, `ServiceRCSTank`, `SurveyorVernierTank`, `MarsDescentTank`, `LunarAscentTank`, `LunarDescentPlatformTank`, `ApolloServiceTank`, `DecorCharcoalColumn`, `DecorIvoryColumn`, `DecorSmallIvory`, `DecorBroadIvory`, `DecorSatinDrum`, `DecorSilverPod`, `DecorBronzePod`, `DecorBronzeCover`.

**What should a tank preset look like, hold and weigh?** Cover cylindrical cores, upper stages, tapered transitions, external tanks, compact service or landing tanks and aircraft fuselage tanks. Search leads include Atlas, R-7, Saturn stages, Centaur, Shuttle external tank, Ariane, Long March, H-II, PSLV and reusable stages. Look for stage diagrams with component mass breakdowns and intertank sections.

- Provide top and bottom **diameters**, height, usable volumes, dry shell versus installed mass, load by constituent, residuals, insulation, bulkheads, attach planes and skin cues. Identify tapered outer shells enclosing cylindrical or spherical vessels. Separate engines, payload and interstage mass from tank mass. Include two sizes to test extrapolation.
- Own `storage.csv` per the [storage guide](records.md#storage-and-presets). Start with oxygen, hydrogen, methane, kerosene, aviation fuels, alcohol blends, nitrogen tetroxide and mixed oxides, hydrazine family, peroxide, modern monopropellants and pressurant or cold gases. Reconcile names with R1, R2 and R6 at review. Record storage constraints for both sides of each liquid pair.
- Map `Tank`, `Core`, `Fuselage`, `Adapter` and interstage shells. A named tank is a skin and initial dimensions and contents for the same adjustable part. Leave separation fittings to R5. Check R2's total impulses and dry versus loaded masses.

### R4

Provisional presets to cross-check here include `MercuryPassengerCabin`, `ColumbiaPassengerCabin`, `EaglePassengerCabin`, `MercuryPackedShell`, `ApolloPackedShell`, `FriendshipCommand`, `ColumbiaCommand`, `EagleCommand`, `MercuryRingsail`, `ApolloRingsail`, `SurveyorLandingGear`, `EagleLandingGear`.

**What must survive launch, lunar landing and return?** Compare one-person through multi-crew capsules, a lifting entry vehicle, crew or cargo cabins, an uncrewed lander and a crewed descent and ascent pair. Search leads include Vostok, Mercury, Gemini, Soyuz, Apollo, Shenzhou, Orion, Dragon, Luna, Surveyor, Chandrayaan and Hayabusa. Separate command, orbital, service and return modules.

- Include heat shields, escape towers, drogues, main and radial recovery packages, flotation, inflatable or crushable landing hardware and deployable legs. Document seat count, hatch direction, ladder and sightlines, packed versus deployed geometry, feet and ground clearance, parachute area and deployment envelope. Attribute capacities to the correct assembly.
- Supply an exploded Moon stack with mass exclusions, crew, payload, descent engine and foot pad clearances. R2 owns the engine and motor data. R5 owns docking and electrical components. Cross-reference by identity to prevent double counting.
- Map `Capsule`, `Cabin`, `Gear`, `Parachute` and `SideChute`. Check R3 by reconstructing one stage mass and comparing one capacity with a drawing.

### R5

Provisional presets to cross-check here include `SICCollar`, `SIICollar`, `LunarCollar`, `DockingRing`, `MarcoPassivePayload`, `VoyagerPassivePayload`, `RoverCellPair`, `SojournerSolarDeck`, `HubbleSolarWing`, `RoverPowerModule`, `HubbleWheelShell`, `DecorIvoryTaper`, `DecorIvoryRing`, `DecorIvoryDome`, `DecorCharcoalDome`, `LaunchVehicleStageAdapter`, `MotorizedLightband`, `FalconInterstage`, `ElectronInterstage`, `ShuttleBoosterFitting`, `DragonDockingPort`, `StationDockingAdapter`, `MarCOCore`, `VoyagerBusCore`, `HubbleWheelSet`, `ColumbusLaboratory`, `StationBatteryORU`, `MastcamPayload`, `VoyagerDish`, `CanadarmPayload`, `NSTARPayload`, `SojournerRollingWheel`, `PerseveranceRollingWheel`, `Cannon`, `Ballast`, `Nova`, `Slew`, `Elbow`, `Ram`.

**What keeps a small probe or crew vehicle working and connected?** Cover a probe bus and avionics, batteries, body-mounted and unfolding solar arrays, fuel cells or radioisotope power, reaction wheels, communications, trusses, docking ports, inline and radial release fittings, spring separators, wheels, a motorized hinge, a telescoping section and a robotic arm or grapple.

- Search leads include early satellites, Apollo and Skylab, Salyut and Mir, Voyager, Hubble, ISS and Canadarm, Rosetta, Mars rovers, JAXA sample return and small satellite vendor data. Compare one low-power bus and one large deployable.
- Separate panel, wing, pair and complete array. Record area, orientation, beginning or end of life, illumination distance and rated electrical output. Keep watts, watt-hours, stored momentum and torque distinct. Give joint axes, travel, rate, stowed and swept envelopes, mechanical interfaces and load assumptions. Distinguish a landing foot from a drive wheel.
- Map `Probe`, `Battery`, `Solar`, `Generator`, `Wheel`, `Split`, `Radial`, `SpringRail` and struts. Flag the existing gameplay-only `Impactor`, `Radiant` and `Burst` in the coverage table. Those effects get separate game tuning. No real armament design is needed. Check R4's subsystem boundaries and deployed geometry.

### R6

Provisional presets to cross-check here include `Ghost`, `JT8D`, `HF120`, `PW1524G`, `RootInlet`, `SDuct`, `DoveFrontCabin`, `DovePassengerCabin`, `AtrFrontCabin`, `AtrPassengerCabin`, `SicFixedFin`, `DoveLfFuselage`, `AtrLfFuselage`, `SkyhawkWing`, `AirlinerWing`, `CubRudder`, `ArcherStabilator`, `ShuttleElevon`, `CaravanGear`, `Dash8Gear`, `CaravanTurboprop`.

**Which propulsion and inlet combinations give aircraft different operating envelopes?** Include turbojets, low- and high-bypass turbofans, an afterburning example, a turboprop or turboshaft and a ramjet. Compare fixed pitot, side, ramp and centerbody or cone intakes. Search leads include early centrifugal jets, J79, J58, Olympus, JT8D, CFM56, GE90, modern geared fans, PT6, Soviet and European civil engines and high-speed research aircraft.

- Provide [air-breathing tables](records.md#air-breathing-engines), compatible intakes, capture area, air demand, recovery or speed limitations, operating modes and installed dimensions. Include a static start, cruise and an out-of-envelope example. Preserve unknowns.
- Include rounded, conical and ogive nose caps, payload fairings, fixed and steerable fins, wings, canards, elevons, tailplanes and fixed or retractable gear. Record planform, chords, span, hinge positions, travel and usable mounting faces. Keep payload fairing shells distinct from pressure vessels and intake cones.
- Map `Turbofan`, `SurveyWing`, `ScoutWing`, `SwiftWing`, `Fin`, `Keel`, `SteeringFin`, `Canard`, `Elevon`, `Stabilator` and `RunwayWheel`. Check R5's power units, panel counts and mechanical limits. Assemble the [final index](#handoff) once all six reports exist.

## Source and modeling brief

Start with flight manuals and mission reports, agency archives, manufacturer data sheets, launch service user guides, airworthiness type certificates, technical papers and museum drawings. Useful search venues include [NASA NTRS](https://ntrs.nasa.gov/), [NASA Images](https://images.nasa.gov/), [ESA](https://www.esa.int/), [JAXA](https://global.jaxa.jp/), [ISRO](https://www.isro.gov.in/) and [EASA type certificates](https://www.easa.europa.eu/en/document-library/type-certificates). Seek independent corroboration for shortlist mass, scale and propulsion. Trace reused tables to their common origin.

Across the survey, cover pre-orbital work, early orbital flight, the lunar race, Shuttle and station programs and current flight hardware. Include the US, USSR/Russia, Europe, China, Japan and India, plus other programs where evidence permits. Mark flown, ground-tested and proposed hardware separately. Include domestic designations and translated names for searchability.

For **each record**, link a photograph, dimensioned drawing or comparably useful shape reference. Prefer two viewpoints and a scale anchor. Describe silhouette, nozzle count or openings, fittings, markings, materials and color breaks. Identify restored exhibits and artist impressions. Record creator, image ID, view, rights and the precise page or figure. Link restricted or unclear material for observation only. Never assume reproduction rights. Plan original meshes, textures and UI artwork.

## Handoff

1. **Draft independently.** In each report give a one-page shortlist with design tradeoffs, a coverage table, evidence and uncertainty notes, calculations and links to the records. Map every assigned stock role to a candidate, a deliberate merge or a named gap. List additions separately. Run `python3 research/hardware/check.py R1` with your own packet ID.
2. **Review in a ring.** Only after the target packet arrives, write `checks/Rn-by-Rm.md` where n is the packet being checked and m is the reviewer. Reopen a decisive primary source and a geometry reference, redo a unit conversion and one representative calculation, and challenge the weakest assumption. Give record IDs, expected and observed values, and a disposition of supported, disputed or missing. Authors reconcile their own records and retain disagreements.
3. **Synthesize.** R6 writes `research/hardware/INDEX.md` with links to all reports and checks, counts by era, region and role, duplicate and mass-overlap decisions, unmapped stock entries and unresolved issues with owners. Run `python3 research/hardware/check.py --all`. R1 checks the index against [the stock manifest](../../content/parts.toml) excluding test fixtures. Keep an explicit row for unsupported or gameplay-only roles.
4. **Demonstrate fit on paper.** Use record IDs for a probe launcher, crewed Moon stack and jet aircraft. Show socket matches, mass ledger, thrust-to-weight at the relevant pressure and gravity, stage Δv and fuel reserves, power budget and any unavailable control or recovery hardware. For the aircraft, check inlet supply and fuel endurance instead of rocket Δv. Keep truth data and game scaling in separate columns. Explain where a smaller world, dry-mass allowances or simplified fuel recipes change the result.
5. **Leave implementation checks ready.** The next implementation should replay the [guided flight](../../README.md#run-the-offline-simulation-check) through launch, staging, orbit, transfer and touchdown below 2 m/s with propellant left in both profiles. Also test manual throttle authority near landing, partial fills, undo, save and reload, fuel starvation, solid burnout and air loss. Record proposed test inputs here. These runs belong to implementation.

The survey is ready for integration when six reports and data files, six checks, the storage table and reviewed index exist, every required role has a disposition and each shortlisted value has traceable evidence or an explicit uncertainty. A missing dimension or unsupported curve is a research finding. It must remain visible.

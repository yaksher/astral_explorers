# Propellant families and storage

This reference connects the game's propellant labels to the hardware that inspired them. Part-specific ratings, sources and estimates live in the [hardware catalogue](../research/hardware/catalogue/README.md).

## Liquid rocket pairs

- **RP-1 and liquid oxygen (kerolox).** The F-1, Merlin and Rutherford references use rocket-grade kerosene with liquid oxygen (LOX). The dense fuel can be stored at ordinary temperatures. LOX is cryogenic, so the oxidizer inventory can boil off as heat enters the tank. Oxygen service also has its own material compatibility constraints. [NASA F-1 history](https://www.nasa.gov/image-article/f-1-engine-refurbishing/) · [SpaceX Falcon guide](https://www.spacex.com/assets/media/falcon-users-guide-2025-05-09.pdf#page=17) · [Rocket Lab Electron guide](https://rocketlabcorp.com/assets/Rocket-Lab-Electron-Payload-User-Guide-8.0.pdf#page=11) · [NASA oxygen compatibility](https://www.nasa.gov/centers-and-facilities/white-sands/material-component-compatibility/)
- **Liquid hydrogen and liquid oxygen (hydrolox).** The J-2, RL10 and RS-25 references use two cryogenic liquids. Liquid hydrogen is much less dense than kerosene, so the fuel needs more tank volume per kilogram. Heat leak can drive boil-off on a long coast. Insulation limits heat ingress, while active cooling trades power and hardware mass for retained propellant. [NASA Apollo-era propulsion history](https://www.nasa.gov/rocket-engine-test-facility-apollo-era-testing/) · [NASA Saturn V development history](https://www.nasa.gov/wp-content/uploads/static/history/SP-350/ch-3-2.html) · [NASA cryogenic storage tests](https://www.nasa.gov/directorates/stmd/tech-demo-missions-program/cryogenic-fluid-management-cfm/stay-cool-nasa-tests-innovative-technique-for-super-cold-fuel-storage/)
- **Liquid methane and liquid oxygen (methalox).** Methane is an option in the custom engine editor. It is denser than liquid hydrogen and can remain liquid at warmer temperatures, closer to those of LOX. Both sides of the pair still need cryogenic storage, and heat leak remains a long-coast concern. [NASA methane propulsion research](https://www.nasa.gov/technology/space-travel-tech/nasa-tests-methane-powered-engine-components-for-next-generation-landers/) · [NASA methane storage demonstration](https://www.nasa.gov/isam/robotic-refueling-mission-3/)
- **Storable hypergolic pairs.** The Apollo service and lunar module engine references use Aerozine 50 with nitrogen tetroxide (NTO). The RCS catalogue also includes monomethylhydrazine (MMH) with NTO and a Surveyor reference with mixed oxides of nitrogen (MON). These fluids can be stored as liquids around room temperature. The fuel and oxidizer ignite on contact and occupy separate compatible tanks and feed paths. Toxicity, corrosivity and cold-soak freezing remain constraints. MON grades differ in cold tolerance. [NASA Apollo service propulsion](https://www.nasa.gov/history/60-years-ago-first-test-firing-of-the-apollo-service-propulsion-system/) · [Apollo 11 press kit](https://science.nasa.gov/wp-content/uploads/2023/09/Apollo_11.pdf#page=110) · [NASA propellant compatibility](https://www.nasa.gov/isam/propellant-transfer-technologies/) · [NASA storable propulsion overview](https://www.nasa.gov/smallsat-institute/sst-soa/in-space_propulsion/) · [NASA low-temperature propulsion](https://www.nasa.gov/stmd-game-changing-development/thruster-advancement-for-low-temperature-operation-in-space-talos/)

## Single feeds, solid charges and air

- **Monopropellants.** Hydrazine powers the Mars landing engine reference, and ASCENT (formerly AF-M315E) powers the GR-1 reference. Each supplies thrust from a single storable liquid. Hydrazine is toxic and can freeze in cold spacecraft hardware. ASCENT has lower toxicity and different thermal and material compatibility requirements. [NASA Mars Science Laboratory landing press kit](https://science.nasa.gov/wp-content/uploads/2024/03/44747_MSL-Landing.pdf#page=37) · [NASA ASCENT development](https://spinoff.nasa.gov/node/11576) · [NASA reactive-fluid compatibility](https://www.nasa.gov/centers-and-facilities/white-sands/reactive-fluids/)
- **Solid motors.** The PSOM-XL and P120C carry their propellant as a solid charge within the motor case. The charge needs no cryogenic storage or external propellant feed. Storage history and ageing can affect its service life. In the game, the charge stays with the case and its burn follows the motor's thrust profile after ignition. [ISRO PSLV-C11](https://www.isro.gov.in/ISRO_EN/mission_PSLV_C11.html) · [ESA P120C](https://www.esa.int/articles/about-us/directorates/space-transportation/ariane/final-hot-firing-proves-p120c-booster-for-ariane-6) · [NASA solid motor service life](https://ntrs.nasa.gov/citations/20120001765)
- **Turbine fuel.** Jet A and Jet A-1 are aviation kerosene grades stored at ordinary temperatures. A turbine takes oxygen from ambient air, supplied through an inlet. Long, cold flights can expose fuel systems to fuel freezing and to ice from water in the fuel. [FAA aviation maintenance handbook](https://www.faa.gov/regulations_policies/handbooks_manuals/aviation/amtg_handbook.pdf#page=46) · [FAA cold fuel case study](https://www.faa.gov/lessons_learned/transport_airplane/accidents/G-YMMM)
- **Cold gas.** The MarCO reference uses a stored fluid that expands through a thruster without combustion. Its inventory and pressure matter even though it has no chemical fuel or oxidizer. [NASA small spacecraft propulsion overview](https://www.nasa.gov/smallsat-institute/sst-soa/in-space_propulsion/)

- **Xenon.** The [NSTAR pack](../research/hardware/catalogue/reserve.toml) carries compressed inert propellant in a dedicated vessel. The game tracks xenon by mass. A breach vents the gas without contributing combustion energy. Its stored pressure, temperature and regulator limits are omitted.

## What Astral Explorers models

**LF** and **Ox** are shared gameplay resources. Stock bipropellant engines use
family-specific O/F ratios. The manifest's `oxidizer_ratio` is kilograms of
oxidizer per kilogram of liquid fuel. A custom engine's selected fuel overrides
that ratio and changes its ratings. Mixed tanks retain the same total capacity
by mass. At build time, connected dual-resource main engines set the split by
their summed full-limited component mass flows. With only dual-resource RCS
motors, those set the split. With neither, the tank uses its surveyed ratio
or defaults to 45% LF and 55% Ox. Separate LF and Ox tanks remain available.

Fuel-only spacecraft thrusters draw LF, turbines draw LF and use breathable
air, and solid motors have separate charges. Tank chemistry, fluid
compatibility, freezing and passive boil-off are outside the current model.
[Fuel routing and the engine editor](../README.md#design-a-liquid-rocket-engine) · [Tank and motor rules](hardware.md#adjustable-tanks-and-booster-cases)

For future design, a long-coast mission could make cryogenic tank volume, insulation mass and cooling power visible choices. A tank's preflight readout could identify compatible engines and flag the need for temperature control. The solid motor's fixed burn and the turbine's dependence on air already give their propulsion families distinct roles in play.

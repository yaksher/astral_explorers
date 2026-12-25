# A compact real-world parts catalogue

**Start with 45 choices in the assembly bay.** Add three more when hydrogen and kerosene stages compete on tank volume and mass. This gives players a route from a small satellite launcher to a crewed Moon mission, plus enough aircraft parts for a light survey jet and a transport.

Each numbered row is one picker tile. **†** marks the three to hold back under the [current shared liquid model](hardware.md). Tank lengths, mirrored panels and engine clusters are settings. A nine-engine mount takes one placement and carries the mass of the entire assembly.

For implementation, look up the row number in [dimensions, masses and ratings](../research/hardware/catalogue/ratings.md). The [data guide](../research/hardware/catalogue/README.md) explains the sources, estimates, mounting boundaries and performance models. The historical comparisons below retain their original variants.

| Category | First | Later † | Range |
|---|---:|---:|---|
| [Launch and upper stages](#launch-and-upper-stages) | 8 | 2 | Electron to Saturn V, plus two solid motors |
| [Spacecraft propulsion](#spacecraft-propulsion) | 7 | — | A 1 N jet through a crew transport engine |
| [Tanks, structures and coupling](#tanks-structures-and-coupling) | 7 | 1 | Small payload release through 10 m interstage |
| [Command and recovery](#command-and-recovery) | 6 | — | CubeSat, deep-space probe, two return capsules, lunar cabin and parachutes |
| [Power and pointing](#power-and-pointing) | 5 | — | Fixed panel through deep-space generator |
| [Landing and atmospheric flight](#landing-and-atmospheric-flight) | 12 | — | Robotic and crewed legs, rocket fin, light jet and transport |
| **Total** | **45** | **3** | |

This is a design proposal. Several choices need editor or simulation work. The [other candidates](#when-to-add-another-part) stay outside both counts.

## Pick a rocket size

Use these as starting points for the builder. Diameters refer to the stage body. These proposed game presets still need fit and flight checks.

| Scale | Tank diameter | Lower stage | Upper stage |
|---|---|---|---|
| Small satellite | 1.2 m | Rutherford ×9 | Rutherford Vacuum |
| Light crew or probe | 2.5 m game size | Single Merlin, optional PSOM-XL pair | Single RL10 |
| Transport | 3.7 m core, 3.05 m upper | Merlin ×9 | Twin RL10 or, later, Merlin Vacuum on a 3.7 m upper |
| Lunar | 10.06 m lower stages, 6.61 m upper | F-1 ×5, then J-2 ×5 | Single J-2 |

## A practical efficiency frontier

Compare parts doing the **same job at the same scale**. Keep a candidate if replacing it would reduce payload, take more space, compromise touchdown control, lengthen a burn, shorten battery life or require many more fittings. Prefer one well-documented example where two choices would fly alike. Count the tank, mount and power supply when judging a design.

The [six survey packets](../research/hardware/INDEX.md) contain 181 historical records. Their art shortlist favors distinctive appearances. The survey lacks the common installed masses, curves and tank data needed to compute a global efficiency ranking. The **player choice** column gives the reason to include each part in the game.

Look up record IDs in [R1 launch engines](../research/hardware/R1/parts.json), [R2 spacecraft propulsion and solids](../research/hardware/R2/parts.json), [R3 stage bodies](../research/hardware/R3/parts.json), [R4 crew and recovery](../research/hardware/R4/parts.json), [R5 spacecraft equipment](../research/hardware/R5/parts.json) or [R6 aircraft](../research/hardware/R6/parts.json). Additional sources identify variants and fill gaps.

### What the numbers change

These rounded **single-engine** figures come from one historical comparison. Higher specific impulse (Isp) means more impulse per unit propellant. [Eagle Engineering for NASA, tables 2.2-1 to 2.2-3, pp. 19–21](https://ntrs.nasa.gov/api/citations/19880020452/downloads/19880020452.pdf#page=28)

| Engine | Engine mass (kg) | Vacuum thrust (kN) | Vacuum Isp (s) |
|---|---:|---:|---:|
| Centaur RL10, early 15,000 lbf class | 132 | 66.7 | 444 |
| Saturn J-2 | 1,579 | 1,023 | 422 |
| Shuttle main engine | 3,175 | 2,091 | 453 |
| Saturn F-1 | 8,391 | 7,758 | 302 |
| Apollo lunar ascent | 104 | 15.6 | 306 |
| Apollo lunar descent | 188 | 43.4 | 303 |
| Apollo service propulsion | 373 | 91.2 | 314 |

- **Light transfer or heavy upper stage?** The RL10 saves propellant and engine mass at low thrust. It takes 16 of these early RL10s to match or exceed one J-2's thrust. Together they weigh about 2.12 t against 1.58 t for the J-2, even before fitting the cluster.
- **Landing or transfer?** Two descent engines weigh about as much as one service engine, give less peak thrust and have lower Isp in this comparison. The reason to take the descent engine is its [throttle control near the surface](https://www.nasa.gov/wp-content/uploads/static/history/alsj/LM09_Main_Propulsion_ppMP1-22.pdf#page=5). The ascent engine saves about 84 kg over taking another descent engine back up.
- **Heavy liftoff?** The F-1 delivers more thrust per mount. The Shuttle engine uses propellant more efficiently but requires bulky hydrogen storage. Compare liftoff at sea level and include the tank mass. [Storage tradeoffs](../research/hardware/R3/report.md#historical-tradeoffs-what-wet-and-dry-mass-actually-describe)

These are comparison points, with 0.45359237 kg/lb and 4.44822 N/lbf. Use the original figures before rounding. [Stock Saturn and lander ratings](hardware.md#saturn-lunar-stack) have a different basis. For example, the game uses 45.04 kN and 311 s for descent. Keep that calibration separate.

## Launch and upper stages

Use one engine per placement by default. Offer the named packs as **one installed assembly** when the player wants one throttle and steering command. A player who needs independent control can still place separate engines. Sea-level and vacuum models are separate picks with different nozzles.

| # | Hardware and scale | Player choice | Evidence |
|---:|---|---|---|
| 01 | **Rutherford**, Electron first stage | Smallest liquid lifter. Offer the nine-engine base as one placement. The whole base gives 190 kN at liftoff. | `R1-rutherford` · [Rocket Lab](https://rocketlabcorp.com/launch/electron/) |
| 02 | **Merlin**, Falcon 9 first stage, 845 kN sea level per engine | Use one on an intermediate core or the nine-engine base on a full-sized one. This covers the gap between Electron and a heavy lifter. | `R1-merlin` · [SpaceX](https://www.spacex.com/vehicles/falcon-9/) |
| 03 † | **RS-25**, Shuttle, 1.67 MN sea level at rated power | Choose hydrogen when saving propellant mass is worth the tank volume. In the first set, use two Merlins for similar liftoff thrust. | `R1-rs25` · [Shuttle engine ratings](https://ntrs.nasa.gov/api/citations/19880003155/downloads/19880003155.pdf#page=9) |
| 04 | **F-1**, Saturn V, about 6.83 MN each at Apollo 10 liftoff | Largest single booster engine here. One five-engine base carries the lunar stack. | `R1-f1` · [Apollo 10 press kit](https://assets.science.nasa.gov/content/dam/science/psd/solar/2023/09/a/Apollo_10.pdf#page=96) |
| 05 | **Rutherford Vacuum**, 25.8 kN, 343 s | Small upper stage that avoids moving a light satellite to a much larger launcher. | `R1-rutherford` · [Electron second stage](https://rocketlabcorp.com/launch/electron/) |
| 06 | **RL10**, early Centaur, 66.7 kN vacuum | Light, efficient transfer stage. Offer a twin mount for the Centaur D-1. | `R1-rl10` · [Centaur history](https://ntrs.nasa.gov/api/citations/20140011176/downloads/20140011176.pdf#page=3) |
| 07 † | **Merlin Vacuum**, 981 kN | Restartable upper stage near the J-2's thrust. Choose compact kerosene storage when volume is tight. Compare total length including the nozzle. | `R1-merlin` family · [Falcon 9 second stage](https://www.spacex.com/vehicles/falcon-9/) |
| 08 | **J-2**, Saturn upper stages, 1.02 MN vacuum | High thrust on hydrogen. One on S-IVB or five on S-II. | `R1-j2` · [Saturn stages](hardware.md#saturn-lunar-stack) |
| 09 | **PSOM-XL**, 1 m solid | Add a small increment of liftoff thrust without plumbing another liquid stage. Commit to burnout. | `R2-pslv-xl-chandrayaan` · [ISRO C49 size reference](https://www.isro.gov.in/media_isro/pdf/Missions/PSLV-C49%20EOS-01%20Mission.pdf#page=3) |
| 10 | **P120C**, roughly 3.4 m solid | One large motor serves as a Vega-C first stage or an Ariane 6 side booster. Include casing and propellant in the part. | `R2-vega-p120c` · [ESA](https://www.esa.int/ESA_Multimedia/Images/2019/01/Preparing_the_P120C_solid_rocket_motor) |

**Why omit the HM-7B?** The Ariane 5 ECA upper stage delivered 64.8 kN with one ignition. That is within 3% of the early RL10's thrust, and Centaur demonstrated a restart. Keep the RL10 for both direct insertion and a second burn after coasting. [ESA Ariane 5 ECA](https://www.esa.int/esapub/br/br250/br250.pdf#page=89) · [NASA Centaur flight history](https://www.nasa.gov/wp-content/uploads/2023/04/sp-4230.pdf#page=107)

KRE-075 and the Vulcain variants compete for occupied launch roles. Revisit LE-5 or Vinci if a payload is too large for twin RL10s and too small to justify a J-2. Leave out the Shuttle solid unless the P120C forces an unwieldy number of boosters.

## Spacecraft propulsion

| # | Hardware and scale | Player choice | Evidence |
|---:|---|---|---|
| 11 | **GPIM GR-1**, 1 N class | Place a single directional jet for fine translation on a small probe. | `R2-gpim-gr1` · [NASA small spacecraft survey](https://www.nasa.gov/sites/default/files/atoms/files/4.soa_in-space_propulsion_2021.pdf#page=17) |
| 12 | **Apollo service module RCS quad**, four jets of about 445 N each | A crew vehicle gets several directions from one mounting point. Fire individual jets. The four ratings cannot be added along one axis. | `R2-apollo-sm-quad` · [Apollo 11 press kit](https://assets.science.nasa.gov/content/dam/science/psd/solar/2023/09/a/Apollo_11.pdf#page=97) |
| 13 | **Surveyor I vernier**, 133–462 N per chamber | Fine descent control for a light lunar probe. Place three with radial symmetry. | [Surveyor I report](https://ntrs.nasa.gov/api/citations/19660020191/downloads/19660020191.pdf#page=12) · `R2-surveyor-vernier` covers Surveyor III |
| 14 | **Mars Lander Engine**, Perseverance, 0.4–3.1 kN each | Land a heavier robot. One engine delivers almost seven verniers' peak thrust, but its minimum thrust is three times as high. | `R2-perseverance-descent` · [NASA descent comparison](https://ntrs.nasa.gov/api/citations/20220010984/downloads/PSI_Summer2022Seminar.pdf#page=3) |
| 15 | **Apollo LM ascent engine**, 15.6 kN | Minimize the mass that flies back to orbit after leaving the landing equipment on the ground. | `R2-apollo-lm-ascent` |
| 16 | **TRW Apollo LM descent engine**, 43.4 kN reference | Throttled crew landing. Keep the existing direct-descent option as well as a separable descent stage. | `R2-apollo-lm-descent` |
| 17 | **Apollo AJ10-137 service engine**, 91.2 kN | Move a large crew or cargo craft after a long coast without carrying a hydrogen stage. | `R2-apollo-sps` |

Skip `R2-prisma-ecaps` because its [1 N thruster](https://indico.esa.int/event/46/attachments/1989/2322/OHB_Sweden_eDeorbitWorkshop_PRISMA_and_IRIDES.pdf#page=8) fills the GR-1 slot. Reconsider a [cold-gas alternative](../research/hardware/R2/report.md#coverage--disposition) when the smallest controllable pulse matters for a mission.

## Tanks, structures and coupling

Use **diameter and length controls** with named starting shapes, following the [tank brief](../research/hardware/README.md#r3). Keep real reference sizes in the picker. Offer 1.25 m and 2.5 m as convenient game sizes for current designs. Changing the size also changes capacity, empty mass and structural limits. A diameter is the width of the named body, never a promise that two real interfaces mate.

| # | Hardware and scale | Player choice | Evidence |
|---:|---|---|---|
| 18 | **Liquid stage tank** · Electron 1.2 m, Falcon 9 3.7 m, S-IC 10.06 m | Adjust length in one placement. Start with all liquid stage shapes here. Keep the kerosene and oxygen shapes here after the split. | [Electron](https://rocketlabcorp.com/launch/electron/) · [Falcon 9](https://www.spacex.com/vehicles/falcon-9/) · `R3-falcon9-crew1` · `R3-apollo11-s-ic` |
| 19 † | **Hydrogen and oxygen tank** · Centaur D-1 about 3.05 m, S-IVB 6.61 m, S-II 10.06 m | Move these presets out of 18 when hydrogen needs more volume for the same propellant mass. | [Centaur D-1](https://ntrs.nasa.gov/api/citations/20140011176/downloads/20140011176.pdf#page=3) · `R3-apollo11-s-ivb` · `R3-apollo11-s-ii` |
| 20 | **Spacecraft tank pack** · small radial or axial, Apollo service and LM descent layouts | Keep a lander low or fit propellant around a payload. Select the appropriate storable feed for the engine. A pack includes its tanks and support, with engines separate. | `R3-apollo11-service` exterior · [LM tanks](https://www.nasa.gov/wp-content/uploads/static/history/alsj/LM09_Main_Propulsion_ppMP1-22.pdf) · [Mars 2020 tanks](https://www.nasa.gov/missions/mars-2020-perseverance/mars-helicopter-attached-to-nasas-perseverance-rover/) |
| 21 | **Artemis I launch vehicle stage adapter** | Set both end diameters. A light, empty transition also serves as a straight spacer. Keep it attached across a burn. | `R3-artemis1-lvsa` |
| 22 | **Inline release** · Mk II Motorized Lightband for payloads, Falcon interstage for stages | One staged cut. Pick a low ring for a satellite or a skirt that clears an upper engine. The two mechanisms share a game action. | [Rocket Lab ring](https://rocketlabcorp.com/space-systems/separation-systems/motorized-lightband/) · [Falcon guide, fig. 1-3](https://www.spacex.com/assets/media/falcon-users-guide-2025-05-09.pdf#page=14) |
| 23 | **Shuttle booster attachment set** | One side release per booster, with an optional separation push. Group the attachments into a single editor part. | [STS-112 press kit](https://www.nasa.gov/wp-content/uploads/2023/05/spk-112-press-kit.pdf#page=77) |
| 24 | **Atlas V two-piece payload fairing**, Lucy 4 m reference | Fit the shell to the payload, then shed it. A closed, empty tip can streamline an exposed tank. | [ULA fairing](https://www.ulalaunch.com/missions/archived-launched/atlas-v-lucy) |
| 25 | **IDSS docking port** · Crew Dragon and station IDA-2 faces | One standard for repeat encounters, with vehicle and station faces selected on placement. Keep both distinct from one-use releases and cargo berthing. | `R5-dragon-idss` · `R5-ida2` · [documented pairings](../research/hardware/INDEX.md#dedicated-civil-docking-and-berthing-history) |

Keep the **two-click strut** as a tool. Use the [Shuttle ACCESS experiment's individual struts](https://historycollection.jsc.nasa.gov/JSCHistoryPortal/history/shuttle_pk/pk/Flight_023_STS-61B_Press_Kit.pdf#page=16) for reference. An equipped ISS truss would charge a simple brace for an entire station section.

For a stage preset, account for the shell, engine mount, instruments and release once each. Keep the instrument unit in the S-IVB preset. The [tank and propulsion checks](../research/hardware/catalogue/ratings.md#tank-and-propulsion-checks) give capacities and loaded subtotals for comparing equal-payload stages before adding the three † choices. Pair 18 with Rutherford, Merlin and F-1, and 19 with RS-25, RL10 and J-2.

## Command and recovery

| # | Hardware and scale | Player choice | Evidence |
|---:|---|---|---|
| 26 | **MarCO 6U CubeSat**, about 37 × 24 × 12 cm stowed | Smallest useful independent payload. Bundle basic pointing, storage, radio and folding panels for its own needs. Limit external loads. | [JPL spacecraft dimensions](https://www.jpl.nasa.gov/news/press_kits/insight/landing/appendix/mars-cube-one/) · [spacecraft systems](https://descanso.jpl.nasa.gov/DPSummary/DESCANSO18_MarCO.pdf#page=33) |
| 27 | **Voyager 2 electronics bus**, about 1.8 m across | Choose a rigid equipment platform for a large probe or uncrewed tug. Carry external power and payloads. Dish and generators are separate. | `R5-voyager-bus` |
| 28 | **Mercury Friendship 7**, one seat, 1.9 m class | Small crew return vehicle. Take one pilot without lifting spare cabin volume. | `R4-mercury-friendship7` · [NASA capsule](https://www.nasa.gov/image-article/mercury-spacecraft/) |
| 29 | **Apollo Columbia command module**, three seats, 3.91 m exhibit base | Bring a crew home in one protected vehicle. Keep the service section detachable. | `R4-apollo-columbia` · [capsule scale](../research/hardware/R4/report.md#historical-scale-and-uncertainties) |
| 30 | **Eagle lunar cabin**, two crew | Vacuum command and surface access. Leave the return shield in orbit. Cabin, engines and landing gear can separate. | `R4-eagle-cabin` |
| 31 | **Ringsail main parachute pack** · Mercury single or Apollo triple | Pack one deployment group. Trade packed bulk against landing mass. Inline and side mounting are editor options. | [Mercury 63 ft main](https://www.nasa.gov/wp-content/uploads/2015/04/695726main_ComingHome-ebook.pdf#page=101) · [Apollo 83.5 ft mains](https://ntrs.nasa.gov/api/citations/19740011560/downloads/19740011560.pdf#page=78) |

Include the heat shield with each return capsule and the hatch and access hardware with each crew compartment. Crew counts describe the reference craft. The [current pilot](../README.md#fly-with-jedidiah-yakman) occupies one seat. Keep the three-seat option meaningful through return payload capacity. The survey's Orion and Dragon canopies do not establish a historical side mount.

## Power and pointing

| # | Hardware and scale | Player choice | Evidence |
|---:|---|---|---|
| 32 | **Perseverance lithium-ion battery pair**, 26.5 kg together | Buffer eclipse and short loads. Repeat for a longer night. The 2,408 Wh figure is a requirement at 20 °C. Usable energy remains unverified. | `R5-perseverance-battery` |
| 33 | **Sojourner fixed solar deck**, 0.2 m² | Low profile and no deployment clearance. The vehicle has to face the light. | `R5-sojourner-solar` |
| 34 | **Hubble SA3 solar wing**, 7.1 × 2.6 m per wing | One large deployable surface replaces many body panels. Allow room for deployment. The roughly 5 kW figure covers **both** wings. | `R5-hubble-sa3` |
| 35 | **Perseverance MMRTG**, 45 kg, about 110 W electrical at launch | Reliable output in shadow or far from the Sun at the cost of mass and modest peak power. | `R5-mmrtg` |
| 36 | **Hubble reaction wheel assembly**, 45 kg each | Turn without spending propellant. Offer the four-wheel complement as one balanced installation, charging for all four wheels. Jets still handle translation. | [NASA pointing control](https://science.nasa.gov/mission/hubble/observatory/design/pointing-control/) |

One deployed Hubble wing occupies an 18.46 m² rectangle, about 92 times the Sojourner deck area. The survey lacks matched power per square metre. Keep [published power and energy](../research/hardware/R5/report.md#quantitative-supplement--revised-evidence-safe-component-facts-only) separate from game charge until calibrated. The [stock `Wheel`](../content/parts.toml) controls spacecraft attitude. The survey maps that name to rover wheels, which have a different job.

## Landing and atmospheric flight

| # | Hardware and scale | Player choice | Evidence |
|---:|---|---|---|
| 37 | **Surveyor landing leg**, light | A low robotic platform can land on three small feet without carrying crew-scale gear. | [Surveyor I](https://science.nasa.gov/mission/surveyor-1/) · `R4-surveyor-3` family context |
| 38 | **Eagle deployable landing leg**, heavy | Wider stance and clearance around a large engine. Place one leg or use fourfold symmetry. | `R4-eagle-landing-feet` · [Apollo gear assemblies](https://www.nasa.gov/wp-content/uploads/static/history/alsj/LM04_Lunar_Module_ppLV1-17.pdf#page=16) |
| 39 | **Saturn S-IC fixed fin** | Passive rocket stability with no actuator. Scale the panel to suit the core. | [Saturn V flight manual](https://www.nasa.gov/wp-content/uploads/static/history/afj/ap12fj/pdf/a12_sa507-flightmanual.pdf#page=62) |
| 40 | **Airframe section** · de Havilland Dove or ATR 72-600 | Select light or transport size, cockpit or straight ends, cabin space or liquid fuel. Choose length and fill to trim the aircraft. | `R6-dove-cabin` · `R6-atr72-cabin` exteriors |
| 41 | **GE Honda HF120**, 9.12 kN derated, uninstalled | Light jet. Include the inlet and nacelle so a twin takes two placements. | `R6-hf120` |
| 42 | **Pratt & Whitney PW1524G**, 108.54 kN sea-level static takeoff | Transport thrust without a dozen small nacelles. Needs more clearance. | `R6-pw1500g` family |
| 43 | **Cessna Skyhawk wing**, 11 m aircraft span | Straight wing for low-speed survey flights and short approaches. | `R6-skyhawk-wing` · [Cessna](https://cessna.txtav.com/en/piston/cessna-skyhawk) |
| 44 | **Boeing 737-100 wing**, 28.35 m aircraft span | Swept transport wing. Carry a larger load with fewer panel joints and make room for larger engines. | `R6-737-wing` · [Boeing span table](https://www.boeing.com/content/dam/boeing/v2/airports/faq/arcandapproachspeeds.pdf#page=1) |
| 45 | **Piper J-2 Cub fin and rudder** | One vertical surface for stability and active yaw. Reverse its mounting for a ventral fin. | `R6-cub-tail` |
| 46 | **Piper Archer horizontal tail** | Pitch authority on a conventional tail. Allow forward placement for a canard layout. | `R6-archer-tail` |
| 47 | **Shuttle orbiter elevon** | A movable trailing-edge panel combines pitch and roll on a tailless craft. Set roll only for a conventional aileron. | [NASA orbiter aerodynamics](https://www.nasa.gov/centers-and-facilities/langley/the-aeronautics-of-the-space-shuttle/) |
| 48 | **Runway gear** · Grand Caravan EX wheel or Dash 8-400 transport unit | Size for wheel load and engine clearance. Fit steering and brakes on the same part. | `R6-caravan-gear` · `R6-dash8-gear` |

Wing spans refer to the full aircraft. Place and mirror **one side**. The [two fan ratings](../research/hardware/R6/report.md#individual-published-civilian-nameplate-facts) show the size gap. Comparing fuel efficiency requires matched installed cruise data. The configurable fuselage, control assignments and wheel settings are game adaptations.

## Try to remove a part

Use these as **editor and flight checks for the proposed catalogue**. Compare at the same payload and mission objective. Keep a second option only if a smaller envelope, lower mass, fewer components or better control changes the outcome.

| Build | Check what the choice buys |
|---|---|
| Small satellite | Place MarCO inside a fairing on two Electron-sized stages. Choose two tanks, the Rutherford nine-pack and vacuum engine, an interstage and a payload ring. That is **eight parts** including the satellite and fairing. Replacing the nine-pack with individual engines brings it to 16 even with symmetry. Check shell clearance, release and autonomous power. |
| Lunar mission | Rebuild the [guided stack](hardware.md#saturn-lunar-stack) using the three Saturn tank presets, F-1 and J-2 packs, a single J-2, adapters and releases. Retain the lightweight game lander for regression. Separately try an Eagle cabin that can leave its descent engine and legs behind. Compare landing control and return mass. |
| Probe lander | Swap Surveyor verniers for Mars lander engines. Check the minimum controllable descent thrust as fuel runs down, then stowed leg and deployed foot clearance. Compare a fixed deck plus battery with a generator during darkness. |
| Rendezvous | Coast and point on wheels, translate on quads and dock two compatible ports. Drop the service module on an inline release and recover the capsule under one staged canopy group. |
| Aircraft | Test a light survey jet and a loaded transport separately. Within each payload class, swap only the wing, then compare engine sets at similar installed thrust. Check runway distance, fuel used, pitch authority and wheel loads. |

## When to add another part

Leave these out until the stated decision exists. Prefer replacing a weak choice before expanding the catalogue.

| Decision that would justify more hardware | First candidate to revisit |
|---|---|
| Build a rover in the bay and drive it over the same step with different clearance and power budgets | **Sojourner** 13 cm and **Perseverance** about 52.5 cm drive wheels (`R5-sojourner-wheel`, `R5-perseverance-wheel`). The current track uses a separate rover. |
| Trade months of powered flight and a large electrical system for propellant savings | **Deep Space 1 NSTAR** with xenon storage and powered-flight planning. At peak the processor takes 2.5 kW for 92 mN of thrust. Start with one electric engine. `R2-deep-space1-ion` · [JPL](https://www.jpl.nasa.gov/nmp/ds1/DS1_Primary_Mission.pdf#page=3) |
| A station needs crew workspace or enough overnight storage to make repeated batteries cumbersome | **Columbus** laboratory, 6.87 × 4.48 m, and **ISS lithium-ion battery ORU**, about 15 kWh per unit (`R4-iss-columbus`, `R5-iss-liion-oru`). |
| A mission requires imaging, a long-distance radio link or physical cargo handling | **Mastcam-Z** stereo pair, **Voyager** 3.7 m high-gain dish or **Canadarm2** respectively (`R5-mastcam-z`, `R5-voyager-hga`, `R5-canadarm2`). |
| Propeller efficiency and ground clearance can compete with a light jet | **PT6A-140** with propeller (`R6-pt6a140`). Its 647 kW rating is shaft power. |

The [existing game-only effects](../research/hardware/INDEX.md#stock-coverage) remain outside this real-hardware selection. None of these recommendations removes a preset or changes a flight rating.

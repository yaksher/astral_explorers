# R5 · scientific spacecraft exterior, electrical systems and robotics

**Scope / evidence accessed 25 December 2026.** This is a civilian artwork and component-boundary reference packet, not an engineering specification for vehicles. All 18 records are flight hardware families; ground images, illustrations and models are individually identified. No image files copied or redistributed. No operational launch release fittings, attitude control equipment sizing, mechanism design, moving-part loads, or weapon systems collected. Physical dimensions are exterior scale anchors subject to the assembly boundary indicated in the record; null is intentional. No existing runtime code or stock manifest touched.

## First playable shortlist (five)

| Record | What the artist should recognize | Tradeoff and evidence |
|---|---|---|
| R5-vanguard1 | Tiny bright metallic sphere, dark solar patches, wiry aerials | Small probe with integral solar; body 0.165 m, not aerial envelope, no isolated bus dry mass. NASA historical photograph plus 2015 NASA historical slide. |
| R5-rosetta-wing | Two broad articulated strips of dark cells | Deep-space power is distinctly condition-dependent; giant arrays with 64 m² total and 400 W at 5.2 AU. ESA ground photos, scale anchors from ESA FAQ and mission publication. |
| R5-hubble-bmu | Low rectangular service module with an equipment cover | Makes a battery visually separate from a generator. Outreach module 209 kg versus replacement workshop ~215.5 kg, 91 × 81 cm face; settled dry mass and height unresolved. NASA SM4 sources and later workshop disagreement retained. |
| R5-mmrtg | Short finned cylindrical generator | Persistent electrical output at launch about 110 W, independent of solar illumination. NASA rover components table and two exterior photos; not a heater output or a battery. |
| R5-perseverance-wheel | Open aluminum shell with curved cleats | Surface drive wheel, not a landing foot or aircraft wheel. NASA flight-wheel photo PIA23822 and NASA comparative illustration, 52.6 cm diameter (52.5 cm from engineering-model article). |

These are alternatives and recognizable meshes, not recommended flight-component sizing. For a generic player-facing battery, power and stored energy should be separate UI concepts. The initial art shortlist is not a mandate to duplicate historical branding or to simulate real control systems.

## Coverage

| Assigned stock | Disposition |
|---|---|
| Probe | Vanguard I and Voyager electronics bus (contrast sphere / faceted housing). |
| Battery | Hubble BMU, ISS Li-ion ORU, Perseverance battery pair. |
| Solar | Vanguard body surface cells; Rosetta pair; Juno wing; Hubble third-generation wing; ISS iROSA. |
| Generator | MMRTG exterior and published electrical output only. No fuel-cell internal design or rating gathered. |
| Wheel | Perseverance wheel. Distinct from landing leg/foot (R4) and RunwayWheel (R6). |
| Split | Gap, no operational inline rocket release mechanism; generic original game visual only. IDA ring is a civil station docking exterior, not a separation fitting. |
| Radial | Gap, no operational rocket radial release mechanism; original game visual only. |
| SpringRail | Gap, no spring separator or launch coupling hardware. NuSTAR lattice is a deployable science boom visual reference, not a launcher or separator. |
| struts | S1 station truss exterior, image-based art only. Not a load-bearing rocket-frame specification. |
| Impactor, Radiant, Burst | Game-only; no real-world analogue researched, no numerical real-world effect data. |

Other additions: Voyager dish and Mastcam-Z scientific camera housings; IDA exterior; Canadarm2 and Dextre civilian maintenance robotics; NuSTAR observatory boom. Explicit gaps: independent avionics housing, reaction-wheel/control design, fuel cell, real motorized hinge travel/rate, true telescoping section (NuSTAR mast is a lattice, not a telescoping tube), spring/inline/radial launch hardware. No real mechanism dimension or actuator-load/timing estimates supplied for these. The scope does not cover all geographic programs: the well-supported sources here are US, Europe, and Canadian/international ISS; the IDA primary structure is Russia-built. Further civil spacecraft **external-only** image searches from JAXA, ISRO and CNSA would improve geographic breadth. No coverage inferred merely from leads.

## Safe electrical bookkeeping

- W is a rate (J/s); Wh is energy. Multiply watts by time in hours to obtain Wh. For example, the approximate 110 W published start-of-mission MMRTG electrical rating implies 110 Wh over one hour **if constant**, not a 110 Wh storage capacity or electrical load limit. This is a unit demonstration independent of any integrated spacecraft.
- ISS Li-ion outreach workshop gives about 15 kWh per replacement battery: 15,000 Wh = 54 MJ of electrical energy, not 15 kW. Nominal stored energy is not necessarily usable energy.
- Hubble has three independent batteries per module. 88 Ah each and 528 Ah quoted for six batteries are charge capacities, not Wh. No conversion to Wh without suitable voltage/operating condition; no assumption of series or parallel arrangement. Perseverance's 43 Ah per battery likewise remains Ah.
- Rosetta: two wings of 14 m each, five panels per wing, 64 m² combined area. ESA SP-1276 gives 400 W at 5.2 AU for pair. Do not assign 400 W independently to each wing. BOL/EOL and illuminated active-cell area convention not explicit in this source; no solar curve inferred.
- Hubble: two 7.1 × 2.6 m rigid wings and eight constituent panels total. Rectangular envelope estimate 18.46 m² per wing / 36.92 m² both (from rounded measurements), not active cell area. The published 20% improvement is relative, not a watt rating.
- Juno: a single wing measures 8.9 × 2.65 m; ~450 W is an early outreach figure for all three arrays near Jupiter. NASA's later solar-power overview gives roughly 500 W near Jupiter ([NASA](https://science.nasa.gov/sun/how-nasa-uses-and-improves-solar-power/)); do not average different outreach values or assign one per wing. No common BOL/EOL calibration established.
- ISS 1B iROSA: dimensions 18.2 × 6 m in NASA's rounded metric description; each new array is stated to provide more than 20 kW. Not net increase for the whole station, since legacy arrays are partially shaded. No angle/age-dependent curve inferred.
- Vanguard's 5 mW solar-powered transmitter and 10 mW battery-powered transmitter are not cell output or charge storage ratings. The visible solar clusters and body geometry are the historically useful scale/appearance data.

## Records, image rights and evidence notes

The following index is intentionally linked rather than reproducing agency images. The full direct URLs, precise page/photo locators and fact groups are in [parts.json](parts.json). Access date for all is Dec 25, 2026. Source authors are the named agencies/contractors unless individually credited below. Government agency pages often contain third-party content: NASA-origin images may be usable under its [media guidelines](https://www.nasa.gov/nasa-brand-center/images-and-media/), but no individual asset licence or commercial clearance is asserted here. ESA, CSA, JPL/Caltech, contractor materials and branded marks are **reference only; permission/terms not independently cleared**. Original meshes and textures, no agency branding. Photo IDs are included where the page supplies an ID; otherwise precise page title/caption/date is the locator.

| ID suffix | Public source / credited visual locator | Important boundary |
|---|---|---|
| vanguard1 | NASA, *Vanguard Satellite, 1958* archival image; Normark 2015 historical presentation p.29, see record links | Whole original satellite mass is 1.47 kg; body sphere diameter excludes antenna rods. Body cells incorporated; don't add them twice. |
| voyager-bus | NASA/JPL *Images of Voyager* gallery, Voyager 2 assembly photo; NASA/JPL-Caltech artist concept PIA14111; NASA FAQ size question | Approx. electronics housing diameter 1.8 m; no bare bus mass. Artist concept is not flight photograph. |
| voyager-hga | NASA/JPL PIA21480 and PIA21479, construction photos July 9 1976; NASA FAQ | 3.7 m antenna reflector alone. Not full spacecraft. No feed design. |
| rosetta-wing | ESA *Rosetta solar wing*, 2002 ground test published November 2014; ESA January 2014 deployment photo; FAQ; ESA SP-1276 page 67 | Pair area and output, individual wing length. Ground rig excluded; no hinge sizing. |
| juno-pva | NASA/JPL test photos Sept 2010 / Feb 2011 at Lockheed Martin; NASA Juno Paper Model PDF p.5 | Single wing dimensions, three-array output. Model publication cited for text only. |
| irosa-1b | NASA June 15 2023 installation view and June 9 2023 update | 1B wing as pictured, not complete station. |
| hubble-sa3 | NASA *Electrical Power* and *Hubble Restored*, March 2002 orbit photo | Third generation only; first two flexible sets differ. |
| hubble-bmu | NASA GSFC SM4 engineering components photo; NASA *Electrical Power* and Bay 3 replacement photo; 2017 battery workshop slide 6 | Three batteries per one module; outreach 460 lb ≈209 kg, replacement workshop slide 6 gives 475 lb ≈215.5 kg. No settled dry mass. Conflicting thickness references: outreach 11 in/28 cm, later slide lists 15 in with ambiguous dimension wording. Height left null. |
| iss-liion-oru | NASA ISS photo iss063e049941 July 16 2020 spacewalk context; NASA battery workshop 2017 slide 4 | Battery ORU, not nickel-hydrogen predecessor or individual cell. |
| perseverance-battery | NASA/JPL Mars 2020 launch press kit Power; NASA workshop slide 4, cell photo | Total two batteries 26.5 kg; cell picture is proxy and not whole-pack enclosure. No art shortlist. |
| mmrtg | NASA/JPL Photojournal *Mars 2020's MMRTG*; NASA rover component table; NASA/JPL PIA23982 | Complete installed generator mass 45 kg, not empty housing. About 66 × 64 cm, electrical output only. |
| perseverance-wheel | NASA/JPL March 30 2020 flight wheel PIA23822; June 2019 engineering-model installation photo; comparison illustration Apr 2020 | 52.6 cm flight / 52.5 cm engineering model, same nominal 20.7 in; 48 cleats per wheel. Width and mass unknown. |
| mastcam-z | NASA Science *Perseverance Science Instruments* Mastcam-Z twin cameras with scale object, 2020 article model | Approx. 4 kg system, no isolated single camera mass; printed model not flight article. |
| s1-truss | NASA image 0203031, STS-112 departure orbital photo, NASA ISS Assembly Elements | 45 × 15 × 10 ft / approx. 32,000 lb refers to equipped truss, not empty structure. No member size/load specification. |
| ida2 | NASA *Meet the International Docking Adapter*: Charles Babir / Cory Huston, Kennedy Space Center photographs; 2016 EVA preparation image | Only exterior body and total silhouette sizes. No coupling geometry or operational data. Not a stage adapter/release device. |
| canadarm2 | CSA 2019 data sheet and CSA image 16446, David Saint-Jacques, full extension | Whole arm 17 m long and 1,497 kg, excludes station and held objects. |
| dextre | CSA Dextre data sheet and images 8412, 6979, orbital civilian maintenance | Robot alone height 3.70 m, mass 1,850 kg, separate from Canadarm2. |
| nustar-mast | NASA/JPL-Caltech PIA15265 artist concept, NASA mission poster | Deployed lattice boom 10 m, not entire spacecraft; no stowed scale known from this visual. |

## Geometry, uncertainty, and handoff

For rectangular single assemblies mapped to the schema, height is principal long dimension unless explicitly noted; width is the cross-envelope where established, not socket size. For deployed wings, all quoted dimensions are deployed unless otherwise labelled. For wheel, diameter is radial height, width is axial and unknown. For Rosetta's pair, separate wing length and aggregate area are preferable to inventing a span or width. For truss, principal axial length 45 ft × 0.3048 = 13.716 m; exact conversion factor does not imply precision beyond source. Mass 32,000 lb × 0.45359237 ≈ 14,515 kg equipped. For IDA, exterior 94 in × .0254 = 2.3876 m; nominal body 63 in and height 42 in are distinct. Dimensions rounded historically; decimals from conversions retain provenance, not fabrication tolerances.

Do not double count R5 subassemblies in complete spacecraft or cabin mass from other packets. Do not combine Canadarm2, Dextre or S1 equipped station truss mass if already included in a section/whole station total. Rosetta wing, Voyager housing/dish and Hubble power components are externally visible subassemblies. MMRTG and rover batteries belong to Perseverance's installed rover mass when quoted. No exact joint axes, travel, actuator ratings or swept collision envelope inferred from imagery; these are gaps. Record local decorative mounting orientation from visible topology only (e.g. wheel center, dish rear, array root), not a real engineering socket. No integrated vehicle calculations or simulated flight checks are supplied.

**Reviewer guidance:** reopen NASA SM4 battery source and slide 6 to confirm disputed height; verify Rosetta SP-1276 p.67 row (400 W at 5.2 AU), ensure pair vs wing; convert ISS 15 kWh to Wh; check PIA23982 and rover components table for generator size/power. Image rights remain reference-only unless independently cleared.

Validation: run from project root `python3 research/hardware/check.py R5`. Checker validates schema, not historical truth, dimensions or rights.

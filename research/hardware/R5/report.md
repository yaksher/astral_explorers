# R5 · scientific spacecraft exterior, electrical systems and robotics

**Scope / evidence accessed 25 December 2026.** This is a civilian artwork and component-boundary reference packet, not an engineering specification for vehicles. All 37 records are flight hardware families; ground images, illustrations and models are individually identified. No image files copied or redistributed. No operational launch release fittings, attitude control equipment sizing, mechanism design, moving-part loads, or weapon systems collected. Physical dimensions are exterior scale anchors subject to the assembly boundary indicated in the record; null is intentional. No existing runtime code or stock manifest touched.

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

Other additions: Voyager dish and Mastcam-Z scientific camera housings; IDA exterior; Canadarm2 and Dextre civilian maintenance robotics; NuSTAR observatory boom. Explicit gaps: independent avionics housing, reaction-wheel/control design, fuel cell, real motorized hinge travel/rate, true telescoping section (NuSTAR mast is a lattice, not a telescoping tube), spring/inline/radial launch hardware. No real mechanism dimension or actuator-load/timing estimates supplied for these. The scope does not cover all geographic programs: the sources now cover US, USSR/Russia, Europe, Canadian/international ISS, India, Japan and China in the second-edition additions. Geographic coverage remains illustrative, not exhaustive. No coverage inferred merely from leads.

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

## Second edition · expanded civilian electrical and science catalogue

Thirteen new unique entries plus six civil docking records (37 total). Columbus is cross-referenced to R4 as the single canonical record. Original 18 IDs and five-item first-playable shortlist retained. The additional art choices span historical solar satellites, lunar surface power, solar rover panels, wheel styles, laboratory structures, specialized science antennas and manipulation hardware. All sources accessed Dec 25, 2026. All image rights reference only; NASA/JPL/Caltech or partner credits follow individual archive captions; ESA, JAXA/ISAS, ISRO (including Hindi original) and CNSA (including Chinese original) images remain uncleared for commercial reuse. No copied images or engineering drawings distributed.

| New record | Benign scale/electrical observation and source boundary | Visual evidence (direct reference keys in JSON) |
|---|---|---|
| R5-aryabhata | ISRO mission page reports 46 W onboard power; historical publication p.4 indexed extract describes generation from body-mounted cells, but independent full-text replay unavailable. 36,800 cm² = 3.68 m² reported surface, not effective illuminated area. Exact environmental condition unstated; do not treat onboard figure as separately verified array output. | ISRO English/Hindi satellite pages, historical publication p.4. |
| R5-giotto-body | ESA first Halley encounter 190 W from cylindrical body cells. Diameter 1.867 m, not dish or complete spacecraft extent. | ESA archival solar test photo, historical publication p.12 and mission overview. |
| R5-akatsuki-body | JAXA main-body 1.04 × 1.45 × 1.40 m, axes not labelled; not wing span. | ISAS/JAXA English and Japanese spacecraft pages, gallery including Akihiro Ikeshita concept art. |
| R5-sojourner-wheel | Individual wheel approximately 13 cm diameter. | PIA00608 photo on Mars, individual wheel in Sol 47 image. |
| R5-sojourner-solar | Rover top array 0.2 m², not one of lander panels supporting rover in photo. No watt figure. | JPL press-kit p.33, PIA00608 and JPL historical robotics page. |
| R5-snap27-apollo14 | Beginning mission nominal 70 W electric, Apollo lunar scientific package; no internals. | NASA Apollo 14 surface photo, NASA RTG mission history and ALSEP historical description. |
| R5-new-horizons-rtg | NASA historical approximate 250 W at launch and 200 W at Pluto encounter. Not exact rating or separate battery storage. | NASA/JHUAPL nh-1280 fit-check and same-event image. |
| R5-kibo-ef | Exposed Facility on Japanese Kibo lab, not residential or pressurized module. No isolated dimensions retained. | NASA ISS023-E-015831 (2010), 2009 interior-facing photo, JAXA Kibo overview. |
| R5-era | European Robotic Arm >11 m length in public facts; no actuation or load data. | ESA May 2021 Nauka ground installation image and 2022 orbital image. |
| R5-pragyan-solar | ISRO rover 50 W generation, not lander/parent vehicle. | Aug 2023 ISRO-hosted p.13 rover visual; not verified actual flight photo. |
| R5-opportunity-solar | 1.3 m² per rover; around 900 Wh/day just after 2004 landing; <375 Wh/day Jan. 2014, >620 Wh/day mid-Apr. 2014. Source documents change in dust and day length, not instantaneous watts. | PIA18079 self portrait (NASA/JPL-Caltech/Cornell Univ./Arizona State Univ.), Dec 2011 dusty selfie, 2004 mission status. |
| R5-smos-miras | ESA atmospheric/soil-ocean science receiver, around 3.5 m each arm, not complete span. | ESA 2007 Maxwell Facility photo (ESA-Anneke Le Floc’h; additional permissions may apply) and folded photo, plus flight history. |
| [R4-iss-columbus](../R4/report.md) (canonical cross-reference; not counted in R5) | ESA formal 6.871 m total length and 4.477 m largest diameter. Earlier ~6.7 m / ~7 m and 4.5 m outreach descriptions are approximate. | ESA lab facts, 2006 and 2025 images; see R4. |
| R5-yutu2-wheel | China lunar science rover appearance; no wheel size or performance claimed. | CNSA Chinese lander-camera gallery images 01–04 and English mission history. |

The historical tradeoffs are concrete: early body-mounted photovoltaics make a compact visual profile (Vanguard, Aryabhata, Giotto), but power varies with illumination. Outboard rigid or blanket panels add visible area (Rosetta, Juno, Hubble, iROSA). Actual rover energy varies enormously with light and dust: Opportunity's separate daily energy observations are not watt ratings, and cannot be treated as a single efficiency estimate. Batteries store finite energy and provide temporary output without sunlight; solar and radioisotope generators produce energy rather than store it. The older SNAP-27 lunar science station and New Horizons published electrical history provide meaningful visual contrast to MMRTG; comparisons involve different missions and ages, not interchangeable flight ratings. No fuel, internal construction, thermal sizing or operational procedures. An original game UI could use different visual indicators for remaining charge and current generation while keeping fictional values separate.

## Civil docking and berthing history (expanded)

These are civilian station and crewed-mission historical interfaces. Broad conceptual distinction: initial capture establishes a connection; rigid joining is the separate state in which the connected vehicles are held together for their intended civil service. A probe-and-drogue type visually uses unlike complementary sides; an androgynous family uses comparable peripheral interface types on opposing sides, but a family name never guarantees interchangeability across revisions or spacecraft. Docking is a visiting vehicle joining to its compatible station interface; berthing instead uses an external handler (e.g. station robotics) to bring a module or cargo vehicle into its berthing interface. Both may provide a passageway, but the mechanism families are not interchangeable. No joining sequence, geometry, alignment, forces, timing, loads, controls or implementation procedure included.

| Record | Historical identity and compatibility distinction | Primary public evidence and visual locator (links in JSON) |
|---|---|---|
| R5-apollo-probe-drogue | Apollo conventional probe-and-drogue CSM/LM family; distinct from Soviet standard despite similar conceptual shape. | NASA ASTP history describes original Apollo interface; NASA gallery hardware context. |
| R5-soyuz-progress-port | Conventional Russian crew/cargo probe-and-cone family. No guarantee across all variants, and not the modified Soyuz flown on ASTP. | NASA ISS040-E-070868, Progress 55, July 2014; ESA astronaut historical account, identity only. |
| R5-astp-apas75 | Apollo–Soyuz Test Project (1975) used a dedicated transfer/docking module. Apollo and Soyuz native docking systems were incompatible; one end connected to Apollo conventional family, other to modified Soyuz via the jointly developed peripheral androgynous system (APAS-75). Also addressed atmosphere differences. | NASA history, NASA *Mir Hardware Heritage* p.50, NASA Apollo viewed from Soyuz image (U.S.S.R. Academy of Sciences credit) and ASTP history gallery. |
| R5-apas95-sts71 | APAS-95 was used on Shuttle–Mir expedition beginning STS-71 in 1995, then Shuttle/ISS. NASA historical account traces APAS-95 to immediate predecessor, APAS-89, not proof of compatibility with APAS-75. | NASA STS-71 gallery, ODS view and joined flight photo STS071-S-072; NASA 2020 history. |
| R5-cbm-cygnus | ISS Common Berthing Mechanism family (CBM): separate from docking ports, particularly relevant to module and cargo service, including Cygnus and Japan HTV. Not an IDSS interface. | NASA Cygnus image iss058e011401, CBM identified but partly obstructed by another item; not bare-ring reference. HTV context; ISS Familiarization section. |
| R5-ida2 | IDSS-compatible International Docking Adapter, station side. IDSS is the ISS partners' standard, not a vendor product. | Original record NASA *Meet the International Docking Adapter*, NASA/C. Babir and C. Huston images. |
| R5-dragon-idss | Commercial Crew Dragon proprietary compatible vehicle-side interface, demonstrated joining IDA in Demo-1 2019 and crewed Demo-2 2020. NASA states SpaceX developed its own compatible system: do not relabel it NDS. | NASA Demo-1 docked photo, exposed nose image March 2019 and NASA Q&A. |

NASA's [2010 IDSS announcement](https://www.nasa.gov/news-release/space-station-partners-release-international-docking-standard/) identifies US, Russia, Japan, Europe, and Canada as participating ISS partners. The [NASA 2011 overview](https://ntrs.nasa.gov/citations/20110011510) identifies transition from NASA LIDS research to NASA Docking System (NDS), a particular NASA implementation of the emerging common IDSS, with APAS heritage. [NASA's Q&A in 2020](https://www.nasa.gov/humans-in-space/sealed-with-care-a-qa/) states NDS intended on Orion; separate from the specific Crew Dragon hardware. Do not assume an announced future interface is already flight-proven. The [NASA 2015 standard update](https://www.nasa.gov/news-release/international-space-station-partners-release-major-update-to-docking-standard/) confirms station IDAs intended for standard compatibility. The public historical references do not establish compatibility with contemporary Chinese station ports or all national variants, so no such claim is made.

Game mapping: R5's dedicated civil docking exterior additions are for a potential original fictional docking socket family or static paired spacecraft display; **not** stock Split/Radial/SpringRail real analogues. Compatibility of the fictional game socket is an independent game-design choice, not historical evidence. CBM artwork should visibly differ from probe-and-drogue, and peripheral ring families can have recognizable silhouettes without reproducing interface details. No operational release or approach is supplied. Images are reference-only, including astronaut-supplied photographs and international material; no licensed asset asserted.

### International mission comparison and evidence of actual compatibility

| Historical pair / program | What the historical account establishes | What it does not establish |
|---|---|---|
| Original Dragon CRS-20 vs upgraded cargo Dragon CRS-21 | NASA [CRS-20 archive](https://www.nasa.gov/blogs/spacestation/2020/03/09/robotic-arm-captures-dragon-packed-with-science/) and [CRS-21 overview](https://www.nasa.gov/blogs/commercialresupply/2020/12/04/spacexs-crs-21-a-mission-of-many-firsts/) differentiate earlier grapple/berth from subsequent direct docking. | Same brand does not imply same port. |
| Kounotori HTV, Japan | [JAXA archived HTV overview](https://iss.jaxa.jp/en/htv/overview/) explicitly describes Canadarm2-assisted berthing; pressurized logistics carrier accessible to crew when berthed. | Not evidence of IDSS vehicle-side compatibility. |
| ATV-5 Georges Lemaître, Europe | [ESA historical mission article](https://www.esa.int/Science_Exploration/Human_and_Robotic_Exploration/ATV_completes_final_automated_docking) identifies final ATV automated docking in 2014. | Does not establish compatibility with CBM or IDSS. |
| Shenzhou IX / Tiangong I, China | [China Manned Space 2012 mission history](https://en.cmse.gov.cn/missions/shenzhouix/) identifies domestic crewed docking demonstration and access to lab. | No claim of international standards compliance or interchangeability with other national docking families. |

The [IDSS committee FAQ](https://www.internationaldockingstandard.com/questions_answers.html) distinguishes the common interface standard from specific proprietary implementations. It also distinguishes APAS heritage from interoperability. A vehicle's actual demonstrated joining with one partner is stronger evidence than exterior similarity, and crew transfer is a further distinct activity from forming a connection. No compatibility is assigned to game sockets from these examples.

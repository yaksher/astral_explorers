# Hardware history and original-art reference index

25 December 2026. Six independent civilian hardware-history and visual-reference packets. **This is not a functional engineering catalogue.** The records organize recognizable exterior motifs and public historical evidence for original fictional game art. They intentionally avoid real propulsion, vehicle construction, operational performance and control-system implementation. The pre-existing brief's requested engineering/calibration tasks are outside this survey scope and not completed.

## Deliverables

| Packet | Scope | Records | Art shortlist | Report / data | Peer review |
|---|---|---:|---:|---|---|
| R1 | Civil launch-engine exterior history | 16 | 6 | [report](R1/report.md) · [records](R1/parts.json) | [R2 check](checks/R1-by-R2.md) |
| R2 | Civil spacecraft-propulsion exterior history | 16 | 6 | [report](R2/report.md) · [records](R2/parts.json) | [R3 check](checks/R2-by-R3.md) |
| R3 | Tank and stage skin history | 12 | 6 | [report](R3/report.md) · [records](R3/parts.json) | [R4 check](checks/R3-by-R4.md) |
| R4 | Crew, lander and recovery appearance | 14 | 6 | [report](R4/report.md) · [records](R4/parts.json) | [R5 check](checks/R4-by-R5.md) |
| R5 | Science spacecraft hardware and robotics | 18 | 5 | [report](R5/report.md) · [records](R5/parts.json) | [R6 check](checks/R5-by-R6.md) |
| R6 | Civil aviation exterior parts | 18 | 6 | [report](R6/report.md) · [records](R6/parts.json) | [R1 check](checks/R6-by-R1.md) |

**Total: 94 records, 35 shortlisted, 94 unique IDs.** A shortlist is an art recommendation, not permission to derive or change gameplay parameters. Some separate records describe overlapping exterior regions on one historical assembly. The number counts records, not independent hardware assemblies or individually verified serial-numbered objects.

[R3 storage-label table](R3/storage.csv) is provided in the expected schema but contains only fictional label placeholders, not real storage data. [Record guide](records.md), [survey brief](README.md), [structural checker](check.py) · [independent index audit](checks/INDEX-by-R1.md).

## Inventory counts

All category counts below use exact authored labels, including multinational labels as a single category. They are not country-by-country manufacturing totals. The date grouping is the named historical variant or mission/program context, not the date of photograph or restoration. Some era labels span multiple periods; no duplicate counting.

### Era

| Era | Records |
|---|---:|
| 1920s | 1 |
| 1930s | 2 |
| 1950s | 3 |
| 1960s | 18 |
| 1970s | 3 |
| 1970s–1980s | 1 |
| 1980s | 1 |
| 1980s–2010s | 1 |
| 1990s | 4 |
| 2000s | 11 |
| 2000s–2010s | 1 |
| 2010s | 24 |
| 2010s–2020s | 2 |
| 2020s | 22 |

### Region / program attribution

| Region / program attribution | Records |
|---|---:|
| Canada | 2 |
| Canada / US | 1 |
| Canada / multinational | 1 |
| China | 1 |
| Europe | 14 |
| Europe / ISS partnership | 1 |
| France / Germany | 1 |
| India | 4 |
| Japan | 6 |
| Russia | 2 |
| Sweden / ESA | 1 |
| UK | 1 |
| US | 31 |
| US / Japan | 1 |
| US/Russia/international | 1 |
| US/international | 3 |
| United States | 22 |
| United States / New Zealand | 1 |

### Role label

| Role label | Records |
|---|---:|
| airbreathing | 5 |
| antenna | 1 |
| battery | 3 |
| bipropellant-rcs | 1 |
| civil-docking-exterior | 1 |
| cold-gas | 1 |
| control-surface-art | 4 |
| crew-capsule | 4 |
| deployable-science-structure | 1 |
| fin | 1 |
| generator | 1 |
| intake | 1 |
| lander-cabin | 1 |
| lander-exterior | 2 |
| lander-gear | 1 |
| landing-gear | 2 |
| lifting-vehicle-exterior | 1 |
| liquid-rocket | 20 |
| monopropellant | 4 |
| nose-art | 1 |
| observation-cabin | 1 |
| orbital-cabin | 1 |
| parachute-art | 2 |
| probe-bus | 2 |
| robotic-arm | 1 |
| robotic-manipulator | 1 |
| sample-return-exterior | 1 |
| science-camera | 1 |
| solar-array | 4 |
| solid | 6 |
| tank-visual | 12 |
| truss | 1 |
| wheel | 1 |
| wing | 3 |
| wingtip-art | 1 |

### Historical flight status

| Historical flight status | Records |
|---|---:|
| flown | 92 |
| tested | 2 |

## Stock coverage

Rows use the 35 stock manifest names only; test fixtures excluded. A mapped row means artwork/history association, **not** a compatible physical equivalent, engineered mechanism, or calibrated part. Multiple records may represent distinct historical forms of a single stock role. Gap rows explicitly leave original game behavior and art independent of this research.

| Stock | Record IDs | Disposition |
|---|---|---|
| Capsule | `R4-mercury-friendship7`, `R4-gemini-iv`, `R4-apollo-columbia`, `R4-soyuz-tma19m` | Visual/history candidate(s); no real interoperability established. |
| Tank | `R3-apollo11-s-ic`, `R3-apollo11-s-ii`, `R3-apollo11-s-ivb`, `R3-shuttle-sts3-external`, `R3-ariane5-juice-upper`, `R3-ariane6-first-upper` | R3 exterior-only stage skins; no measured capacity or mass. |
| Gear | `R4-eagle-landing-feet`, `R4-surveyor-3`, `R4-vikram-chandrayaan3` | Visual/history candidate(s); no real interoperability established. |
| Engine | `R1-goddard-1926`, `R1-j2`, `R1-rl10`, `R1-vinci`, `R1-aestus`, `R1-ce20`, `R1-le5b`, `R2-apollo-sps`, `R2-apollo-lm-ascent`, `R2-apollo-lm-descent`, `R2-perseverance-descent` | R1/R2 cross-packet exterior references; Goddard 1926 is a contextual historical vehicle image, not an isolated engine. Physical equivalence not established. |
| Split | — | Unsupported historical inline release mechanism (R5); generic game-only design. |
| Core | `R3-apollo11-s-ic`, `R3-apollo11-s-ii`, `R3-apollo11-s-ivb`, `R3-artemis1-core`, `R3-ariane6-first-upper`, `R3-hiia-hayabusa2`, `R3-pslv-aditya` | Visual/history candidate(s); no real interoperability established. |
| Booster | `R2-shuttle-srb`, `R2-ariane5-webb-booster`, `R2-h2a-srba`, `R2-pslv-xl-chandrayaan`, `R2-vega-p120c`, `R2-vega-zefiro9` | Visual/history candidate(s); no real interoperability established. |
| Main | `R1-f1`, `R1-rs25`, `R1-viking5`, `R1-vulcain`, `R1-vulcain2`, `R1-vulcain21`, `R1-le7a`, `R1-le9`, `R1-rutherford` | Visual/history candidate(s); no real interoperability established. |
| Adapter | `R3-artemis1-lvsa`, `R3-artemis1-osa` | Visual/history candidate(s); no real interoperability established. |
| Radial | — | Unsupported historical radial release mechanism (R5); generic game-only design. |
| SpringRail | — | Unsupported historical separator/slide mechanism (R5); generic game-only design. |
| Jet | `R2-magellan-thrusters`, `R2-gpim-gr1`, `R2-prisma-ecaps`, `R2-rubicon-demo`, `R2-lisa-pathfinder`, `R2-apollo-sm-quad` | Visual/history candidate(s); no real interoperability established. |
| Probe | `R5-vanguard1`, `R5-voyager-bus` | Visual/history candidate(s); no real interoperability established. |
| Battery | `R5-hubble-bmu`, `R5-iss-liion-oru`, `R5-perseverance-battery` | Visual/history candidate(s); no real interoperability established. |
| Solar | `R5-vanguard1`, `R5-rosetta-wing`, `R5-juno-pva`, `R5-irosa-1b`, `R5-hubble-sa3` | Visual/history candidate(s); no real interoperability established. |
| Wheel | `R5-perseverance-wheel` | Visual/history candidate(s); no real interoperability established. |
| Cabin | `R4-soyuz-tma20-orbital`, `R4-iss-cupola`, `R4-eagle-cabin` | Visual/history candidate(s); no real interoperability established. |
| Generator | `R5-mmrtg` | Visual/history candidate(s); no real interoperability established. |
| Parachute | `R4-orion-eft1-main` | Visual/history candidate(s); no real interoperability established. |
| SideChute | `R4-dragon-demo1-canopy` | Generic canopy appearance only; true historical side attachment unsupported. |
| Impactor | — | Gameplay-only effect; no real analogue researched. |
| Radiant | — | Gameplay-only effect; no real analogue researched. |
| Burst | — | Gameplay-only effect; no real analogue researched. |
| Fuselage | `R3-stargazer-fuselage` | Visual/history candidate(s); no real interoperability established. |
| Turbofan | `R6-jt8d`, `R6-pw1500g`, `R6-hf120` | Visual/history candidate(s); no real interoperability established. |
| SurveyWing | `R6-skyhawk-wing` | Visual/history candidate(s); no real interoperability established. |
| ScoutWing | `R6-737-wing` | Visual/history candidate(s); no real interoperability established. |
| SwiftWing | `R6-787-wing` | Visual/history candidate(s); no real interoperability established. |
| Fin | `R6-starship-wingtip-fin`, `R6-a350-tip` | Upright/wingtip visual analogue, not a flight-control specification. |
| Keel | `R6-starship-wingtip-fin` | Upright fin art analogue only; real ventral keel reference missing. |
| SteeringFin | `R6-cub-tail` | Visual/history candidate(s); no real interoperability established. |
| Canard | `R6-starship-canard` | Visual/history candidate(s); no real interoperability established. |
| Elevon | `R6-av36-trailing-edge` | Tailless trailing-edge visual analogy only; exact identity and mechanism missing. |
| Stabilator | `R6-archer-tail` | Horizontal tail art analogue only; moving mechanism not verified. |
| RunwayWheel | `R6-247-gear`, `R6-caravan-gear` | Visual/history candidate(s); no real interoperability established. |

Mapped stock entries: 29 of 35. Unmapped stock entries: Split, Radial, SpringRail, Impactor, Radiant, Burst. Struts are a visual concept rather than a separate stock name: R5-s1-truss is an equipped station section, not an empty structural member. Additional concepts with no stock role occur in packet reports.

## Shortlists

### R1 — Civil launch-engine exterior history

- `R1-f1`: Rocketdyne F-1 (Apollo Saturn V)
- `R1-j2`: Rocketdyne J-2 (Apollo era)
- `R1-rs25`: RS-25 Space Shuttle heritage flight engine (processing stock)
- `R1-vulcain21`: Vulcain 2.1 (Ariane 6 M1 demonstration flight model reference)
- `R1-ce20`: CE20 (original LVM3 generation, preflight reference)
- `R1-rutherford`: Rutherford family (generic Electron product image; photographed subvariant unconfirmed)

### R2 — Civil spacecraft-propulsion exterior history

- `R2-shuttle-srb`: Space Shuttle Atlantis STS-125 external booster (one assembled booster)
- `R2-pslv-xl-chandrayaan`: PSOM-XL booster from PSLV-C11 (one external booster)
- `R2-magellan-thrusters`: Magellan rocket engine module (one pod exterior)
- `R2-lisa-pathfinder`: LISA Pathfinder cold-gas thruster cluster exterior (one photographed assembly)
- `R2-apollo-lm-descent`: Apollo LM descent engine (historical engine exterior, Apollo-era family)
- `R2-perseverance-descent`: Mars 2020 descent-stage engine exterior (nozzle covers of flown family)

### R3 — Tank and stage skin history

- `R3-apollo11-s-ic`: SA-506 S-IC first-stage exterior, Apollo 11
- `R3-apollo11-s-ivb`: SA-506 S-IVB third-stage exterior, Apollo 11
- `R3-shuttle-sts3-external`: STS-3 Columbia external tank (ET-4) exterior
- `R3-artemis1-lvsa`: Artemis I launch vehicle stage adapter exterior
- `R3-ariane6-first-upper`: VA262 Ariane 6 inaugural upper-stage exterior
- `R3-stargazer-fuselage`: L-1011 Stargazer airframe exterior, NuSTAR mission

### R4 — Crew, lander and recovery appearance

- `R4-mercury-friendship7`: Friendship 7, MA-6, returned capsule as exhibited
- `R4-apollo-columbia`: Apollo 11 Columbia command module no. 107, returned exhibit
- `R4-iss-cupola`: ISS Cupola, European-built observation room
- `R4-eagle-cabin`: Apollo 11 Eagle, upper cabin/ascent-stage visible skin
- `R4-eagle-landing-feet`: Apollo 11 Eagle, visible landing-foot artwork only
- `R4-orion-eft1-main`: Orion EFT-1 main parachute visual set, 2014

### R5 — Science spacecraft hardware and robotics

- `R5-vanguard1`: Vanguard I (1958), spherical satellite body with surface cells
- `R5-rosetta-wing`: Rosetta LILT silicon, two solar wings, 2004
- `R5-hubble-bmu`: Hubble SM4 nickel-hydrogen battery module (three batteries), 2009
- `R5-mmrtg`: Perseverance Multi-Mission Radioisotope Thermoelectric Generator, one external unit
- `R5-perseverance-wheel`: Perseverance wheel, Mars 2020 flight type

### R6 — Civil aviation exterior parts

- `R6-jt8d`: JT8D family, visible side nacelle on Boeing 727-100
- `R6-pw1500g`: PW1500G family, visible nacelle of Air Austral A220-300
- `R6-skyhawk-wing`: Cessna Skyhawk, visible main-wing exterior
- `R6-737-wing`: Boeing 737-130, visible main-wing exterior
- `R6-starship-canard`: Beech Starship 1 Model 2000A, forward surface exterior
- `R6-caravan-gear`: Cessna Grand Caravan EX, visible main wheel

## Duplicate and assembly-boundary ledger

- Cross-packet Apollo and Shuttle stage/engine references concern named components of the same historical program, not independent whole-stage mass. R1/R2 propulsion art, R3 stage exteriors, R4 cabin/recovery art, R5 electrical and science hardware are separate descriptive boundaries. Neither a stage nor an entire capsule is a sum of fields in these packets.
- P120C is one canonical record across launcher programs; do not duplicate it for each program. A grouped pod is one exterior subject, not an asserted count of standalone jets.
- Mercury, Apollo, lunar descent cabin/gear and later landers have distinct descriptive boundaries. R4 cabin/gear visual references do not include an implied engine or electrical subsystem. R2 and R5 own those separate appearance references.
- Vanguard solar cells already appear on the body; Voyager electronics housing excludes dish; Hubble and Rosetta power subsystem records are separate from the host. R5 installed/equipped system figures must not be counted as empty frames or added to whole spacecraft totals. The R5 Perseverance generator, batteries, wheels and scientific cameras are components of the installed rover, not extra rover totals. ISS truss, docking ring, arm and manipulator are separate appearance boundaries; do not add equipped-section or station totals twice.
- R6 JT8D nacelle and 727 intake art are overlapping visible regions of the same illustrative nacelle, not separate engines. Starship canard and wingtip references are two visible surfaces of one aircraft; Caravan cowling and fixed wheel are distinct visible regions; the cowling is not a separately catalogued nose component. No complete aircraft mass is assigned to a component.
- No mass aggregation, socket match, operational fit, flow, sizing, calibration or real integrated spacecraft/aircraft model is established by this index.

## Unresolved evidence and owners

| Owner | Outstanding scope gap |
|---|---|
| R1 | Real engine dimensions, recipes, operating values, installed boundaries, and Russian/Chinese civil sources unavailable in scope. |
| R2 | No real propulsion sizing, curves, propellants or mechanism details; early era/more regional coverage missing. |
| R3 | No actual storage chemistry/conditions, capacities or tank dimensions. Abstract LF/OX/Solid labels only. |
| R4 | SideChute exact radial historical match missing; overall exhibit dimensions only where scoped, no recovery operations or functional lunar stack. |
| R5 | No Split/Radial/SpringRail analogues, actuator/control specifications, fuel cell, reaction wheel, or independently identified telescoping section. Hubble battery-module source mass and height discrepancies remain unresolved; retained as conflicting published values, not a settled dry mass. |
| R6 | True elevon and stabilator mechanism, ventral keel, specific installed suffix and clear reference imagery remain incomplete; no engine curves, control geometry, or sizing. |
| All | Source rights remain uncleared; no images copied. Some sites were available only by indexed captions; exact photo serials and exterior visual inspection remain incomplete. Every shortlisted item is a lead for original non-branded artwork, not a rights-cleared asset. |

### Review findings retained

- R1: Smithsonian direct-page access and photographed Rutherford suffix are unresolved; see [R2 check](checks/R1-by-R2.md).
- R2: the initially cited 2008 rollout image lacked flight-specimen provenance for the later Hubble servicing mission; preserve the revised historical photo boundary and ground-development-vs-flight distinction from [R3 check](checks/R2-by-R3.md).
- R3: [R4 check](checks/R3-by-R4.md) prompted clarification that the NASA educational text uses dry/wet terms colloquially in one passage; the author distinguished formal and colloquial definitions and corrected archive locators.
- R4: the Demo-1 canopy source is a generic exterior example, not proof of side mounting; see [R5 check](checks/R4-by-R5.md).
- R5: [R6 check](checks/R5-by-R6.md) identified wheel photo engineering-model versus flight-hardware provenance, corrected by the author. NASA archive and replacement-battery workshop disagree on module mass and envelope; both remain visibly unresolved, with no settled mass or height.
- R6: [R1 check](checks/R6-by-R1.md) corrected Model 2000A era and documented JT8D-1 separately from hidden installed engine, plus source credits and the 247D civil-design/service-history distinction. A220 direct-image verification remains missing.

## Paper-only visual concepts

These are separate moodboards, not hardware combinations, assemblies or recommended configuration. No placement, sockets, matching, sizing, mass ledger, propulsion or control guidance is intended. The purpose is to compare visual vocabularies in a fictional game.

- **Probe mission gallery:** R5-vanguard1 (bright spherical satellite), R5-rosetta-wing (dark folding-panel appearance), R3-shuttle-sts3-external (historical exterior finish contrast). Compare textures and recognizability only.
- **Lunar exploration gallery:** R4-eagle-cabin and R4-eagle-landing-feet (human exploration silhouette), R4-apollo-columbia (capsule appearance) and R5-perseverance-wheel (distinct rover wheel art). These are historical images from different kinds of missions, not a build sequence or physical stack.
- **Civil aviation gallery:** R6-jt8d and R6-pw1500g (early slender vs later rounded nacelle appearance); R6-skyhawk-wing, R6-737-wing and R6-starship-canard (diverse civil aircraft silhouettes); R6-caravan-gear (wheel art). Keep each image subject a separate visual card rather than a mapped physical combination.

## Handoff gate

Run the packet checker and six ring reviews. A pass confirms required files and structural consistency only. Review the reports for amended evidence disputes, retain missing fields and clearly separate historical evidence from fictional art proposals. This survey does not authorize or support physical implementation or flight simulations, and no runtime or stock manifest changes have been made. The next art-only review can inspect linked photographs, clear licenses if any images are desired, create original stylized designs, and check that every stock slot and gap remains clearly labelled.

# R4 — Civilian crew and return hardware: history and exterior-art references

**Scope and status (25 December 2026).** Fourteen distinct historical boundaries, six proposed appearance candidates. The purpose is recognition in an assembly-bay art catalogue, not reconstruction of functional spacecraft. Sources are public mission photographs, museum entries and agency captions; a catalogue entry or caption is not an independent engineering measurement. No original photograph is copied into this packet. No flight-ready dimensions, attachments, fitment, executable simulation, performance, loads, recovery sequences, or real-system sizing are provided. The only dimensions retained are explicitly labelled overall cabin/exhibit exterior scale.

## Shortlist — six original-art candidates

| Record | Stock role | Differentiating visual choice |
|---|---|---|
| R4-mercury-friendship7 | Capsule | Dark, compact one-occupant bell; a visually modest early-era capsule. |
| R4-apollo-columbia | Capsule | Wide metallic cone, three-person historical cabin; readily distinguished from Mercury. |
| R4-iss-cupola | Cabin | Windowed observation dome, contrasting with return bodies. Two-person workspace, not seats. |
| R4-eagle-cabin | Cabin | Faceted Moon cabin, visibly different from rounded orbital rooms. Historical occupancy two. |
| R4-eagle-landing-feet | Gear | Circular padded appearance, visibly distinct from conventional wheels. |
| R4-orion-eft1-main | Parachute | Bright fabric color breaks and recognizably rounded canopy art; an iconic ocean-return image. |

These choices differentiate the artwork, not the operational merits of hardware. Use fictional branding and original silhouettes/textures rather than tracing the photographs. No part here supplies physical parameters for the runtime.

## Coverage and boundaries

| ID | Date / region | Status | Role disposition | Crew evidence |
|---|---|---|---|---|
| R4-mercury-friendship7 | 1962 / US | Flown | Capsule | One flown occupant |
| R4-gemini-iv | 1965 / US | Flown | Capsule alternative | Two flown occupants |
| R4-apollo-columbia | 1969 / US | Flown | Capsule | Three-person command module |
| R4-soyuz-tma19m | 2015–16 / Russia | Flown | Capsule alternative | Three flown occupants |
| R4-soyuz-tma20-orbital | 2010–11 / Russia | Flown | Cabin alternative | No individual cabin seat capacity established |
| R4-iss-cupola | 2010 / Europe and ISS partners | Flown | Cabin | Two-person workspace |
| R4-eagle-cabin | 1969 / US | Flown | Cabin | Two flown occupants (not a fixed seat layout) |
| R4-eagle-landing-feet | 1969 / US | Flown | Gear artwork | Not applicable |
| R4-surveyor-3 | 1967 / US | Flown | Gear alternate aesthetic; whole lander exterior only | Uncrewed |
| R4-vikram-chandrayaan3 | 2023 / India | Flown | Gear alternate aesthetic; whole lander exterior only | Uncrewed |
| R4-hayabusa2-return | 2020 / Japan | Flown | Additional research sample-return exterior; no stock role | Uncrewed |
| R4-orion-eft1-main | 2014 / US | Flown | Parachute | Not applicable; recovery artwork |
| R4-dragon-demo1-canopy | 2019 / US | Flown | SideChute appearance reference only | Not applicable; recovery artwork |
| R4-dream-chaser-alt2 | 2017 / US | Tested | Addition: lifting research vehicle exterior; no stock role | Test article, no passenger seating established |

All five assigned stock roles have a disposition. **SideChute remains an explicit gap for historical radial attachment.** The Dragon photograph is a generic second fabric appearance source; it does not establish real side mounting, packing arrangements, an operating envelope, or a side-recovery architecture. The fictional stock role can use a generic original canopy appearance. No real side-mounted system is specified. Likewise Dream Chaser is explicitly a 2017 research test article, not a statement about any subsequent flight configuration.

## Historical scale and uncertainties

Only these direction-labelled exterior dimensions are retained in JSON:

- **Columbia (NASM A19700102000)**: 271.8 cm × 391.2 cm overall displayed capsule = 2.718 m high × 3.912 m maximum width. Museum independently labels width at base; separate height on stand is not included. This is the recovered command module exhibit scale, not an assembled lunar spacecraft, and not an internal cabin or functional interface measurement. Conversion is centimetres divided by 100. The source is the exhibit catalogue, with the Smithsonian snapshot providing historical corroboration but not an independent dimension measurement.
- **Cupola**: ESA fact sheet specifies overall height 1500 mm and maximum width 2955 mm, or 1.500 m × 2.955 m (divide by 1000). The latter includes the exterior covers (closed) and a fixture. ESA's artist-caption shorthand of roughly 2 m width is a separately stated approximate figure, but its scope is not precisely defined. It cannot be assigned to a measured dome-only envelope or used as the specified maximum outer width. Do not average the figures. Neither number is mating geometry.
- Other museum objects may have overall exhibit rectangles without labelled axes or with mixed assemblies. The museum identifies Mercury's container as separately removed from the display; as-exhibited geometry can therefore be incomplete. Gemini's overall museum measurement includes other sections rather than isolating the cabin; the Soyuz record does not label its axis ordering. All such numeric body dimensions remain null in JSON. No scale is inferred from a visitor or astronaut in the photographs.
- Every dry mass stays null. Display weights, on-orbit weights, and incomplete or integrated spacecraft weights are not interchangeable with a cabin-only mass. No arithmetic is made on larger assemblies, so double counting cannot be concealed by a nominal dry value. All occupant counts explicitly distinguish flown occupants, working-room occupancy, and unclear or inapplicable quantities. A zero in the crew column means a documented uncrewed mission, not zero physical mass or capacity.

## Historical module identities, not an engineered stack

The Smithsonian account identifies Columbia as the three-person command module, the service module as a distinct section outside this survey, and Eagle as the two-person lunar module. For Eagle, upper cabin appearance and lower-stage feet are separately illustrated by the photographs; neither record is a complete stage or a quantitative component. They must not be added as a mass ledger or interpreted as an operational assembly. Soyuz TMA similarly has a living/orbital module, return module and distinct service section; the survey does not substitute a simulator image for flown hardware. The Hayabusa2 science capsule is likewise distinct from its parent probe; its recovered exterior and an exhibited sample container are not the same object.

R2 and R5 ownership remains separate for propulsion and electrical or docking hardware respectively; R4 contains no subsystem values to import. R3 peer check is pending the review handoff; the requested reconstruction of real stage capacity and mass is outside this art-only scope.

## Source index and rights

Access date for all references: 25 December 2026. The records use agency/museum page titles, specific object or photo IDs when available, creator credits and date when published. Image-page URLs (including the image on the named page) serve as the locator where an asset ID is unavailable. The descriptions rely on agency captions, museum object records and publicly indexed images; this is not a scaled visual inspection or photogrammetric reconstruction. Rights are indicative and separate from factual provenance: even public access is not commercial clearance.

NASA-authored image sources normally follow [NASA's Media Usage Guidelines](https://www.nasa.gov/nasa-brand-center/images-and-media/). Those guidelines distinguish NASA-produced material from third-party rights, identifiable persons and protected insignia; no NASA badge or named person's likeness is licensed here. Smithsonian CC0 applies to expressly designated items; where usage conditions apply, retain the link as reference only. Science Museum Group's CC0 metadata and descriptive-text license do not authorize use of every gallery photograph. ESA, JAXA and ISRO photographs are reference-only unless the specific media terms and commercial use are independently confirmed. For JAXA the recovery page expressly credits JAXA and lists copyright; the original Japanese page corroborates the recovery context. The ISRO image is the Government of India Department of Space publication's rover photograph, also available in the Hindi annual report. It is not the artist illustration on the brochure cover. No rights are assumed for derived meshes; production should create original artwork.

### R4-mercury-friendship7 — Friendship 7, MA-6, returned capsule as exhibited

Dark bell-like capsule, small forward face and broad base; exhibit photographs include a front opening and diagonal side views. Treat the post-flight finish and missing sections as exhibition-specific.

- [museum](https://collections.si.edu/search/detail/edanmdm%3Anasm_A19670176000) — NASM A19670176000, collection summary and dimensions; actual flown capsule, not an assembled spacecraft.
- [photo](https://postalmuseum.si.edu/exhibition/one-giant-leap-for-mankind-national-air-and-space-museum/capsule-mercury-ma-6-friendship) — Exhibit image; Eric Long/NASM; rights not cleared.
- [pair](https://www.si.edu/object/nasm_A19670209000) — Comparison image of Mercury and Gemini exhibits; usage conditions apply.

### R4-gemini-iv — Gemini IV, returned capsule as exhibited

Bell-like dark gray body; paired windows and paired egress hatches. Gallery side views show an open hatch and the two-capsule comparison.

- [museum](https://www.si.edu/object/nasm_A19670209000) — NASM A19670209000, object details and gallery side/open-hatch and paired-capsule views; usage conditions apply.

### R4-apollo-columbia — Apollo 11 Columbia command module no. 107, returned exhibit

Broad conical metallic body, small forward windows and a large central hatch opening; dull and reflective patches in returned finish. Command module only, not service or lunar module.

- [museum](https://www.si.edu/object/command-module-apollo-11%3Anasm_A19700102000) — NASM A19700102000, gallery image of open hatch, dimensions, summary and rights CC0.
- [photo](https://www.si.edu/collections/snapshot/apollo-11-command-module) — Museum historic account and snapshot; rights per item.

### R4-soyuz-tma19m — Soyuz TMA-19M descent module, 2015–16 returned exhibit

Rounded bell-like return module with charred dark surface; exhibition gallery provides multiple views. Do not transfer the orbital living-module appearance to this return body.

- [museum](https://collection.sciencemuseumgroup.org.uk/objects/co8593265) — Science Museum Group 2016-558/1, returned artifact and gallery; collection data CC0 and photographs credited © Board of Trustees of the Science Museum.
- [role](https://www.esa.int/articles/facts-about-the-soyuz) — ESA Soyuz family account, descent versus orbital living module; TMA-20 family context, not identical serial.

### R4-soyuz-tma20-orbital — Soyuz TMA-20 orbital living module, exterior only

Rounded, roughly spherical forward living space distinct from the return body and service section. The ESA docked-vehicle image gives contextual appearance, while a simulator photograph is a second reference, not flown hardware.

- [flight](https://www.esa.int/articles/facts-about-the-soyuz) — ESA TMA-20 article, docked spacecraft photo and orbital module description; image rights not cleared.
- [trainer](https://www.esa.int/media/orbital-module-of-a-soyuz-tma-simulator) — ESA Star City simulator image; non-flight mockup, reference only.

### R4-iss-cupola — ISS Cupola, European-built observation room

Shallow dome with central circular viewport and surrounding trapezoidal windows; exterior is pale/metallic with dark glazing and protective covers. The room is an observation/workspace, not an entry vehicle.

- [fact](https://wsn.spaceflight.esa.int/docs/Factsheets/4%20Cupola%20HR%20web.pdf#page=3) — ESA-HSO-COU-004 rev 2.0, Cupola fact sheet p. 3, Specifications, exterior photograph and overall dimensions; ESA media rights.
- [photo](https://www.esa.int/ESA_Multimedia/Images/2010/02/Cupola_with_shutter_of_window_no._5_opened) — Actual in-orbit exterior photograph, one window cover open; ESA archive rights, reference only.
- [context](https://www.esa.int/media/artist-s-view-of-the-cupola-mounted-on-node-3-en-67224) — 12 Feb 2010 D. Ducros artist view; ESA Standard Licence; caption identifies two-person workspace.

### R4-eagle-cabin — Apollo 11 Eagle, upper cabin/ascent-stage visible skin

Faceted asymmetric cabin appearance, contrasting light and dark surface panels, small forward windows and an exterior hatch area. Upper cabin is distinct from the gold-colored lower landing-stage body.

- [upper](https://science.nasa.gov/earth/earth-observatory/an-eagle-takes-off-for-home-145332/) — NASA/Michael Collins AS11-44-6642, 21 July 1969, upper stage in lunar orbit.
- [pair](https://science.nasa.gov/resource/the-eagle-prepares-to-land/) — NASA photo 20 July 1969, full lunar module exterior.
- [history](https://www.si.edu/object/command-module-apollo-11%3Anasm_A19700102000) — NASM mission summary identifies two lunar module crew.

### R4-eagle-landing-feet — Apollo 11 Eagle, visible landing-foot artwork only

Disk-like feet and foil-bright coverings; historic surface photo shows an astronaut next to a foot. The full lunar lander image shows the deployed visual state with lower body distinct from cabin.

- [surface](https://science.nasa.gov/resource/apollo-11-buzz-aldrin/) — NASA Apollo 11 historical surface photo, astronaut adjacent to a landing leg.
- [context](https://science.nasa.gov/resource/the-eagle-prepares-to-land/) — NASA in-orbit image of Eagle, visible feet; use for appearance only.

### R4-surveyor-3 — Surveyor 3, uncrewed lunar research lander, external silhouette

Open, skeletal-looking science lander rather than a sealed cabin; lunar image includes a suited visitor and a second vehicle. Visible foot and body silhouette only.

- [mission](https://science.nasa.gov/mission/surveyor-3/) — NASA mission history, first image with Apollo astronaut and Surveyor; dates and uncrewed research context.
- [photo](https://science.nasa.gov/resource/apollo-12-and-surveyor-3/) — NASA historic Apollo 12 surface photograph showing Surveyor 3 and astronaut.

### R4-vikram-chandrayaan3 — Chandrayaan-3 Vikram, landed exterior

Boxlike lander silhouette, visible landing feet and contrasting dark exterior panels in the Pragyan photograph. Rover-eye image is monochrome; do not infer paint directly.

- [brochure](https://www.isro.gov.in/NSPD2025/assets/pdf/CH3_Landing_Brochure.pdf#page=4) — ISRO Department of Space National Space Day brochure p.4, Vikram as seen by Pragyan on 30 Aug 2023; photograph, not cover illustration.
- [annual](https://new1.isro.gov.in/media_isro/pdf/AnnualReport/Annual_Report_2023_24_Hindi.pdf#page=1) — Government of India Department of Space Hindi annual report 2023–24, cover image credited to Pragyan rover; rights not cleared.

### R4-hayabusa2-return — Hayabusa2 sample-return capsule, recovered exterior

Small rounded, dark return object seen on desert ground in JAXA recovery photographs; separate from the parent spacecraft and the laboratory sample container. Ground and recovery photographs are appearance cues, not dimensional survey.

- [photos](https://www.hayabusa2.jaxa.jp/en/topics/20201209_capsulephotos/) — JAXA 9 Dec 2020, four discovery photos; credited JAXA, all rights reserved.
- [jp](https://www.hayabusa2.jaxa.jp/topics/20201208_capsulephotos/) — Original Japanese recovery gallery 8 Dec 2020; JAXA.
- [exhibit](https://www.isas.jaxa.jp/gallery/feature/isas/isas_20230609.html) — ISAS 9 Jun 2023, returned article exhibit announcement and photos; rights not cleared.

### R4-orion-eft1-main — Orion EFT-1 main parachute visual set, 2014

Large rounded red-and-white canopies photographed above the return capsule; bright alternating fabric bands and separated canopy silhouettes stand out against sky and sea. Generic water-recovery story only.

- [photo](https://www.nasa.gov/image-article/orion-under-parachutes/) — NASA photo, 5 Dec 2014, view of Orion under main parachutes; NASA credit.
- [water](https://science.nasa.gov/resource/orion-splashed-down/) — NASA Television splashdown image, 5 Dec 2014.

### R4-dragon-demo1-canopy — Crew Dragon Demo-1 main canopy visual set, 2019

Rounded canopy silhouettes above a small capsule in the photographed water-recovery scene. An additional source of fabric appearance only; it is not evidence of a separate side-mounted recovery unit.

- [photo](https://www.nasa.gov/image-article/spacex-demo-1-splashdown-recovery-i/) — NASA/Cory Huston, photograph 8 Mar 2019; published 31 May 2022; uncrewed demonstration.

### R4-dream-chaser-alt2 — Dream Chaser 2017 engineering test article, external body

Winged aircraft-like research body with bright upper exterior and dark lower accents. Runway and free-flight photos show its broad silhouette; no aerodynamic measurements or geometry adopted.

- [ground](https://www.nasa.gov/image-article/dream-chaser/) — NASA/Ken Ulbrich, 20 May 2017 runway photo; article June 2017.
- [flight](https://www.nasa.gov/image-article/dream-chaser-alt-2-free-flight-28/) — NASA ALT-2 successful approach/landing free flight 11 Nov 2017; historical test image.

## Unresolved gaps and exclusions

- International coverage includes US, Russia, Europe/ISS, Japan and India; China and early Soviet Vostok are not yet separately represented, nor is the Shuttle. A museum Vostok model is a future history lead, but a scale model is not flight hardware.
- Most records have no adopted outer dimensions and none has dry mass. Stowed foot appearance and packed fabric/container appearance are not established within this bounded packet; deployed imagery is not evidence for them. No exact parachute-side architecture is inferred.
- The only retained dimensions are scope-labelled historical exterior figures. No independent scale survey was made.
- No technical drawing, cutaway, operational recovery figure, real propulsion or escape data, mount dimensions, internal structure or performance model is included.
- Sources may contain other information not reproduced here. Their linked visual references are for contextual observation only.
- The checker validates common JSON structure, not evidence authenticity, permissions, or historical correctness. No runtime data, source images, or shared tracker files are modified.

## Handoff

`parts.json` records explicit historical and evidence boundaries. R5's [peer review](../checks/R4-by-R5.md) independently rechecked the two exterior conversions and the historical occupancy claims. Its qualification concerning the approximate Cupola caption is incorporated above; the formal maximum is unchanged. Preserve the nulls, candidate-only status and SideChute gap. Future artwork may use these references for original color and shape cues only.

# R3 — civilian spaceflight exterior references

**Result:** 12 distinct historical exterior subjects; six visual shortlist entries. Four geographic groupings (United States, Europe, Japan, India). Three fiction-only resource-label rows in storage.csv. All subjects are actual flown civilian mission hardware, not proposed vehicles, exhibits, or flight-performance ratings. Reviewed public agency page descriptions and caption metadata on 25 December 2026; full-resolution pixel/marking audit remains outstanding. See [parts.json](parts.json) for canonical IDs, exact mission boundaries, URLs, locators, evidence and limitations.

## Scope and decision gate

This packet is an art/history reference, not a tank or stage engineering catalogue. The `tank-visual` role is intentional: `tank` schema requires a physical dimensioned record that is out of scope. All common physical fields are null and explicitly marked unknown / not supplied within visual-only scope. Exterior photos identify forms but do not establish internal containment geometry. The stock names below designate appearance families, not compatible, equivalent, interoperable or functional parts. No physical parameter, conversion, resource recipe, inferred measurements, exact mechanical geometry or calculations are furnished.

Use original fictional art, not a faithful reproduction of historical hardware geometry. Recognizability can come from simple abstract silhouettes, visual texture and broad color contrast. No engineering drawing, section, numerical profile or real design extrapolation is used. We intentionally do not use scale anchors or estimate values from pixels. Ground support and neighboring hardware visible in source images are contextual, not part of a record.

## First visual shortlist (6)

| ID | Visual idea | Why this adds a distinct look | Limit |
|---|---|---|---|
| R3-apollo11-s-ic | Broad historical cylinder, monochrome graphic family | A classic lunar-era core look | Do not reproduce exact visual markings or use source image as model dimensions. |
| R3-apollo11-s-ivb | Visually narrower upper-stage body | Clear distinction from the broader body in a toy-like silhouette language | Two perspectives are archival, not orthographic. |
| R3-shuttle-sts3-external | Rounded rust-orange external shell | The color change in Shuttle history is unusually distinctive | Catalogued as an exterior, not the vessels within. |
| R3-artemis1-lvsa | Tapered cone-like transition | Distinct from straight cylindrical silhouettes | Nonfunctional adapter motif only. |
| R3-ariane6-first-upper | Modern European cylindrical visual language | Modern-era upper stage contrast | Preflight image shows the assembled core, not an isolated orthogonal view. |
| R3-stargazer-fuselage | Rounded civil airliner-derived shell | Aircraft cabin/fuselage visual family separate from rocket stages | Only the aircraft exterior; no real tank or cargo attachment design. |

## Coverage and stock mapping

| Stock role | Primary visual choice | Alternatives or status |
|---|---|---|
| Tank | STS-3 external shell | Apollo S-IC, S-II and S-IVB; Ariane 5 and 6 upper exterior visual motifs. No internal tank, volume, storage or contents data. |
| Core | Apollo S-IC | Apollo S-II/S-IVB, Artemis I, Ariane 6 upper, H-IIA F26 and PSLV-C57 central exterior. Whole vehicle imagery is not isolated-stage evidence. |
| Fuselage | Stargazer | Deliberate exterior mapping only; actual aircraft fuel tank unresolved. |
| Adapter | Artemis I LVSA | Artemis I OSA ring motif, a visibly distinct appearance. |
| Interstage shell | Artemis I LVSA | Map to a fictional nonfunctional transition appearance in Adapter family; no structural or separation fitting claim. |

No new operational part type proposed. See records for the context-only stage identities. Do not aggregate the shared Apollo or Artemis whole-stack photo as a second physical assembly record, and do not import surrounding aircraft or launcher components into the selected exterior.

## Source register: photo and context

All URLs in parts.json are public agency pages (not downloaded assets). Access date is 25 December 2026. References are for observation only, regardless of agency usage terms. NASA-owned images may be generally reusable subject to their usage rules, but record-specific rights beyond attribution are unverified; do not reproduce logos, artwork, third-party imagery or emblems. ESA provides its Standard Licence on the cited media pages; use only as linked reference here (commercial use clearance not assumed). JAXA and ISRO captions establish program attribution, not license for game art. No content copied.

| IDs | Historic visual reference and credits | View and uncertainty |
|---|---|---|
| R3-apollo11-s-ic, -s-ii, -s-ivb | [Preparing A Moonship](https://www.nasa.gov/wp-content/uploads/static/history/ap11ann/kippsphotos/saturn5.html), Kipp Teague, supplemental scanning John Duncan, photographs courtesy NASA History Office and KSC. S-IC 69-H-365 / 69-HC-307; S-II 69-HC-340; S-IVB 69-HC-341 / 342 / 339. Shared exterior rollout 69-HC-617. | Preflight assembly and full-stack historical photo; contours qualitative only. Individual photographer not listed. Monochrome palette is art inspiration, with no verified paint sampling. |
| R3-shuttle-sts3-external | [Preparations for STS-3](https://www.nasa.gov/history/40-years-ago-preparations-for-sts-3-columbias-third-trip-to-space/), John Uri, NASA JSC, 22 Dec 2021. Paired photo, left, captioned the first rust-colored ET arriving at KSC in October 1981. [STS-3 mission](https://www.nasa.gov/mission/sts-3/) confirms flight context. | Arrival photograph of flight hardware, not a restoration. Distinctive rust color is caption-confirmed. Photographer not separately indicated. |
| R3-artemis1-core | [NASA Curious Universe](https://www.nasa.gov/podcasts/curious-universe/artemis-ii-what-we-learned-from-launching-artemis-i/), lead full-Moon pad photo dated 14 June 2022; [Artemis I Launch](https://www.nasa.gov/image-article/artemis-i-launch-4/), NASA/Joel Kowsky 16 Nov 2022. | Pad and flight whole-vehicle exterior; color and prominent central shell reference only. |
| R3-artemis1-lvsa | [Next Element for NASA’s Moon Rocket Gets Stacked](https://www.nasa.gov/blogs/artemis/2021/06/22/next-element-for-nasas-moon-rocket-gets-stacked-for-artemis-i/), Jason Costa, 22 June 2021, NASA/Frank Michaux. | Assembly exterior with cone form caption-confirmed. Whole-stack launch reference as above. |
| R3-artemis1-osa | [Orion Stage Adapter Readied](https://www.nasa.gov/image-article/orion-stage-adapter-readied-ride-artemis-i/), 11 Aug 2021, NASA/Cory Huston. | Ring silhouette named in caption; use only outer silhouette and ignore contents. |
| R3-ariane5-juice-upper | [Ariane 5 takes shape ahead of Juice launch](https://www.esa.int/ESA_Multimedia/Images/2023/03/Ariane_5_takes_shape_ahead_of_Juice_launch), 9 March 2023, ESA ID 476633, ESA/CNES/Arianespace/Optique video du CSG - S Martin. [VA260](https://www.esa.int/media/ariane-5-va260), ESA/CNES/Arianespace, 14 April 2023. | Stacked assembly and whole flight view. Stage-specific finish and unseen surface detail unresolved. |
| R3-ariane6-first-upper | [Connecting Ariane 6 upper and core stage](https://www.esa.int/ESA_Multimedia/Images/2024/03/Connecting_Ariane_6_upper_and_core_stage), ESA archive ID 495643, 21 March 2024, ESA-M. Pédoussat. Alternate [media page](https://www.esa.int/media/connecting-ariane-6-upper-and-core-stage). [First liftoff](https://www.esa.int/media/ariane-6-first-liftoff-2), 9 July 2024, ESA-M. Pédoussaut (source spelling). | First civilian demonstration VA262; horizontal assembly and flight context, not later vehicles. Exact appearance not sampled. |
| R3-hiia-hayabusa2 | [JAXA H-IIA topics](https://global.jaxa.jp/projects/rockets/h2a/topics.html), 3 Dec 2014 entry for Hayabusa2 launch with captioned photo. | Civilian asteroid sample-return mission. JAXA attribution; photographer and image ID not separately indicated. Whole vehicle view; isolated stage detail unresolved. |
| R3-pslv-aditya | [PSLV-C57 Lift off video](https://www.isro.gov.in/ISRO_EN/PSLV_C57_Lift_off_video.html), linked by [Aditya-L1 Gallery](https://www.isro.gov.in/ISRO_EN/AdityaL1_gallery.html). | Agency flight-video locator for Indian solar observatory. Video frames not directly sampled, and no specific paint detail claimed. Photographer and image ID unresolved. |
| R3-stargazer-fuselage | [NuSTAR Hitches a Ride on the Stargazer](https://science.nasa.gov/photojournal/nustar-hitches-a-ride-on-the-stargazer/), PIA15633, image addition date 4 June 2012 (shutter date unconfirmed), NASA. [Airborne Stargazer](https://science.nasa.gov/blogs/cygnss/2016/12/15/airborne-stargazer-takes-off-with-pegasus-xl-cygnss/), 15 Dec 2016, Earth Science Division editorial team. | Ground and airborne views of the named aircraft; different civilian missions, no claim of identical exterior markings. |

## Historical tradeoffs: what wet and dry mass actually describe

For this discussion, use dry mass to mean the declared hardware excluding carried propellant, and wet mass to mean that same hardware together with its carried propellant at the stated mission state. This is an explicit accounting convention, not universal terminology. On a crewed spacecraft the reported wet mass may also cover other consumables, and accounting conventions vary. Therefore a dry *shell* is not a dry *stage*, a complete spacecraft is not an enclosed vessel, and a loaded launch assembly is not an in-space stage. The same outer shape can represent very different assembly boundaries. A meaningful historical comparison must first identify the assembly, mission, and state of the quoted mass. NASA’s [technical report TP-2020-220152, Appendix B, Terms and Definitions](https://ntrs.nasa.gov/api/citations/20200013062/downloads/TP-2020-220152.pdf#page=73) offers a formal accounting convention broadly consistent with this usage; only the mass-accounting definitions are used here. Its educational [Basics of Space Flight, chapter 14](https://science.nasa.gov/learn/basics-of-space-flight/chapter14-1/) also discusses the distinction, but at one point uses wet mass colloquially for fuel alone in a car analogy; it is cited for educational context, not as the formal definition. No physical masses or illustrative figures are extracted.

Several broad choices recur in civilian spaceflight history:

| Historical category | Qualitative tradeoff and limitation |
|---|---|
| Compact liquid fuel families | A more compact stored liquid is distinct from a lower total stage mass. Hardware and equipment contribute to the latter, so compactness alone does not tell us which stage is lighter. NASA's [historical Centaur overview](https://www.nasa.gov/missions/centaur-americas-workhorse-in-space/) contrasts hydrocarbon-era fuels with hydrogen-era spaceflight research. |
| Bulkier low-density cryogenic fuel families | Hydrogen illustrates the historical tension between carrying a useful fuel and the volume occupied; a favorable propulsion property does not itself imply a favorable dry mass. The history volume [Ideas Into Hardware](https://www.nasa.gov/wp-content/uploads/2024/01/ideasintohardware.pdf), p. 34 (PDF page, historical discussion), describes the volume burden; no design figures are used. |
| Cryogenic versus long-storable liquids | Cryogenic liquids introduce thermal-management difficulties and resource losses over long periods; easier storage is a separate consideration from compactness or other performance characteristics. NASA's [public overview of cryogenic fluid management](https://www.nasa.gov/missions/artemis/brr-its-cold-in-here-nasas-cryo-efforts-beyond-the-atmosphere/) describes this continuing exploration challenge. These are historical limitations, not storage instructions. |
| Solid versus liquid | The broad categories are materially different, so the mass boundary of a solid-containing assembly is not equivalent to a liquid storage vessel. The exterior alone does not justify any claim about the mass makeup of either. NASA's [Basics of Space Flight](https://science.nasa.gov/learn/basics-of-space-flight/chapter14-1/) identifies these distinct categories in civilian launches. |
| Evolution of stage and external tank technology | Historical revisions can change total mass while remaining recognizably within the same visual family. NASA's [external tank history](https://www.nasa.gov/history/50-years-ago-nasa-selects-contractor-for-space-shuttle-external-tank/) documents successive Shuttle external-tank generations; the 1980s appearance and later versions should not be treated as one physical mass entry. |

The key takeaway is that there is no universal dry-to-wet ratio implied by an exterior style, propellant category, or vehicle era. The shell is one accounting boundary, other installed hardware another, and all carried resources another. The report does not establish numerical relative advantages, geometry-derived capacity, chemistry, operational storage limits or a technology selection for a real vehicle. This discussion provides interpretive historical context only; the fictional game-resource labels below are not linked to actual families or quantitative data.

## Fictional resource labels

[storage.csv](storage.csv) uses the prescribed header with only broad fictional resource labels LF, OX and Solid, rather than actual materials. NASA's [What Was the Space Shuttle?](https://www.nasa.gov/learning-resources/for-kids-and-students/what-was-the-space-shuttle/) is cited solely as a broad public educational overview of the exterior program; it does not establish these game labels or a recipe. The blank cells are deliberate and each row notes that real physical storage information is not supplied, visual-only scope. No actual chemical names, conditions, formulations or relationships are supplied. Resource names are abstract design placeholders only.

## Gaps and verification

- This meets the numerical art-record target; the original engineering data requirements are intentionally not met. The adapter is mapped only to an exterior motif. No compact service or landing tank, pre-orbital artifact, Russian or Chinese artwork or isolated aircraft tank is independently supported here.
- Several links establish the whole-vehicle or assembly context rather than a precisely isolated part. A follow-up may locate a public exterior-only side view for the JAXA and ISRO entries, verify image rights and inspect palette/markings, without measurements or internal reconstruction.
- No dimensions, mass, capacity, material, contents, interface parameters, real storage fields, physical conversions, performance, engineering values or physical integration calculations are included; all omissions are intentional, not zero-valued results.
- Structural checker validates the record format and storage header only. Caption and identity context checked against agency pages; pixel inspection, image rights, and peer review remain separate. No runtime changes.

Peer review reconciliation: R4’s caption checks support the visual-history scope. Clarified the wet/dry accounting convention and its formal vs colloquial sources; added the ESA archive ID and clarified the NASA Photojournal date. Whole-vehicle context and lack of pixel/rights verification remain explicit.

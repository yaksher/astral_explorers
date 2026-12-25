# Integrated hardware-history index audit — R1, 25 December 2026

**Disposition:** Structural coverage and aggregate counts independently verified; appropriate as the scoped civilian historical/exterior-art reference, not physical engineering data. One required synchronization repair in the shortlist after R1 reconciliation is described below. Several clarifications recommended.

## Independent manifest, record and table checks

Reparsed `content/parts.toml` using Python 3 `tomllib` and compared only the `parts` list's name field. Parsed each of the six JSON arrays and compared the index tables' literal labels and ID sets. The separate `test_parts` list was explicitly excluded: TestFinnedEngine, ReferenceTank, SpinTank, TestTank and TestRail. No stock tuning or physical values were used in comparisons or copied into this review.

| Check | Expected | Independently observed | Disposition |
|---|---:|---:|---|
| Main stock names | 35 | 35, exact set equal to index rows | Supported |
| Test fixtures absent from index | 5 excluded | All 5 excluded | Supported |
| Total historical reference objects | 94 | 94 | Supported |
| Unique IDs | 94 | 94 | Supported |
| Shortlist | 35 | 35, exact ID set equal to index shortlist | Supported |
| Per-packet counts | 16 / 16 / 12 / 14 / 18 / 18 | Same | Supported |
| Era, region, role and status label counts | Exact authored labels, each sums to 94 | Every individual indexed count matches | Supported |
| Stock rows with one or more mapped record IDs | 29 | 29; every indexed set exactly matches the aggregate JSON stock tags | Supported |
| Stock rows with no record ID | 6 | 6, named below | Supported |
| `python3 research/hardware/check.py --all` | Required six reports, checks, storage CSV and index | All six packets passed, 94 records total | Supported |

Unmapped names exactly Split, Radial, SpringRail, Impactor, Radiant and Burst. The first three are unsupported historical mechanisms, and last three gameplay-only effects. None receives a real analogue. The explicitly limited SideChute, Keel, Elevon and Stabilator rows are mapped to art analogues and are not endorsed as real mechanisms. As intended, shared stock tags and overlapping reference records are distinct from an assembly bill of materials.

## Required index synchronization and recommended refinements

1. **Required:** `R1-rutherford` shortlist caption was stale at the audit snapshot. R1 author amended the variant after R2's evidence review to **Rutherford family (generic Electron product image; photographed subvariant unconfirmed)**. The index still says “Rutherford Electron standard launch-engine variant.” Update the shortlist label to the exact reconciled JSON variant. The record ID, shortlist flag and stock tags did not change; no counts need adjustment.
2. **Recommended:** Engine coverage row lists `R1-goddard-1926` but that March 1926 NASA image is a whole-apparatus contextual photograph, not an isolated engine reference. Mark it context-only, not an independently identified or verified asset. The 94 count remains record count, not independent hardware count.
3. **Recommended:** In the duplicate ledger, clarify that the “Caravan nose” is the installed engine/cowling visual context (`R6-pt6a140`), not a separate nose-art record; the separate wheel reference is `R6-caravan-gear`. This is a terminology refinement, not a counted duplication.
4. **Recommended:** Name the unsettled R5 Hubble battery module outreach-versus-workshop mass statements and ambiguous height as a particular source conflict retained in its peer check, rather than treating all numerical public facts as settled. R4's approximate Cupola diameter caption is not an independently defined alternative to its reported overall exhibit envelope. Neither should be averaged or used for assembly fitting.

## Reconciliations and scope sanity check

- R1 has incorporated J-2's explicit non-commercial image licence and separate commercial clearance requirement, Rutherford family-only label, ESA original multimedia locators, and distinction between published historical identity and unknown non-pixel-verified appearance. Those do not alter aggregate IDs, eras, roles or statuses. The index's eligibility language correctly treats every shortlist as an art lead, not an asset licence.
- R2's Shuttle STS-125 source now distinguishes actual 2009 flight photograph from earlier preparation-stack context, correctly addressing the cross-mission provenance dispute in R2-by-R3. A historical flight status is not proof of the identity of every referenced photograph. R6's two Starship 2000A records now say 1990s, agreeing with index era counts after chronology correction.
- R3's storage CSV inspected: exactly three fictional game-resource labels; all actual temperature, pressure, density and other material-condition values blank, sources described as contextual rather than evidence for real chemistry. The index correctly acknowledges that the original engineering storage table is missing.
- Empty pressure, burn and air arrays across all applicable records; every propellant field is the explicit unrecorded sentinel. R4 and R5 retain some historical exhibit/body dimensions, occupancy and civil science-equipment public measurements (e.g., battery, solar-array and robotics historical values), which are not flight sizing, control, propulsion, interoperability or integration specifications. The index claims no mass aggregation or real fit and distinguishes whole-vehicle from component references. The original engineering brief's requested size, performance and real operational validation are not supported by this survey and must not be inferred from the index.
- Paper-only visual galleries remain unrelated appearance subjects, not recommended hardware combinations or a stack/build sequence. The index explicitly prohibits using them as a physical arrangement. No rights clearance, asset eligibility, exact visual comparison of every photo, operational values or runtime modifications were asserted by this check.

Structural pass does not independently establish every historic assertion or source right, and this index review is not a new source-by-source verification. Read the six packet peer checks for the selective source replays and disputes. Preserve the above distinction between mapped appearance, missing true analogue, and unverified rights. No changes made to the index itself.

## Second-edition integrated audit (25 December 2026)

**Disposition:** Aggregate and stock-map checks pass exactly after second-edition author reconciliations. All first-edition IDs retained; the expanded total is 181 named historical records, not 181 independently commissioned art assets or verified flight serials. Three editorial corrections are recommended below; none changes the machine-readable counts.

### Reproducible independent count check

I reparsed the original published packet arrays at commit `bda094d` via `git show`, all six current JSON arrays, literal table row labels/counts from the index, and only the stock `parts` list names from the manifest. I compared sets of IDs, shortlist IDs and captions, and each stock row's exact set of record IDs; none of the underlying physical catalogue values were extracted into the check. The final source-count check was rerun after R6 added the Saga Prefecture fallback citation.

| Packet | Original | New | Final | Shortlisted | Unique authored source URLs |
|---|---:|---:|---:|---:|---:|
| R1 | 16 | 13 | 29 | 9 | 60 |
| R2 | 16 | 14 | 30 | 6 | 61 |
| R3 | 12 | 14 | 26 | 6 | 47 |
| R4 | 14 | 13 | 27 | 6 | 70 |
| R5 | 18 | 19 | 37 | 5 | 96 |
| R6 | 18 | 14 | 32 | 6 | 67 |
| Total | 94 | 87 | 181 | 38 | — |

No missing original IDs and no duplicate current ID. Every per-packet count, era, region/program attribution, role, status, exact authored URL count, shortlist ID and variant caption matches the final index. URL counts are per-packet deduplication; repeated redirects/common publishers are not independent evidentiary confirmations. Rutherford's prior label synchronization is now repaired. `python3 research/hardware/check.py --all` passes all six packets again (29, 30, 26, 27, 37, 32).

Exact comparison against stock manifest still yields 35 stock rows, all 5 fixtures excluded, 29 stock slots with one or more appearance associations and 6 explicit gaps (Split, Radial, SpringRail and three gameplay effects Impactor/Radiant/Burst). The expanded records do not invent an electric propulsion or dock stock name. Analog-only tags remain explicitly qualified: SideChute, Keel, Elevon, Stabilator. The exact ID sets for every stock row match JSON, with no cross-role omission.

### New electrical and docking histories: coverage and boundaries

- Exactly five `electric-propulsion` records (Deep Space 1 NSTAR, Hayabusa, SMART-1, BepiColombo, Psyche) all have empty stock lists. They represent distinct historical mission families with no functional implementation or real performance inferred. The index explicitly names the missing stock role.
- Exactly seven `civil-docking-exterior` records (Apollo, Soyuz/Progress, APAS-75, APAS-95, CBM, IDA-2, Crew Dragon IDSS-compatible) all have empty stock lists. None is assigned to Split, Radial or SpringRail. The dedicated historical table distinguishes observed civil pairings from universal interoperability; CBM berthing is not conflated with IDSS docking, ordinary Soyuz/Progress is not conflated with ASTP's dedicated mission interface, and APAS-95 heritage is not treated as compatibility with APAS-75. No operational control, mating instructions, tolerances or recommended actual vehicle arrangement in the index. The first-edition IDA-2 record does include overall exterior scale facts; those are not mating dimensions and are not missing-record proof of fit. Phrase the index's negative dimensions statement specifically as “mating/interface dimensions” if needed to distinguish that harmless historical exhibit context from engineering.
- R4-iss-columbus is present once and **R5-columbus-module is absent** from all machine arrays. R5 report explicitly cross-references the canonical R4 entry, including its source context. This matches the duplicate ledger and the 181-record count. No original-edition ID was deleted in reconciling this second-edition draft duplicate.
- All applicable pressure, burn and air series are empty and all propellant sentinels unchanged. For every R1, R2 and R3 record dry mass, height and width remain null. R3 storage table retains only fictional resource placeholders; no actual temperature/pressure/density/compatibility values. Existing and expanded R4/R5 benign civil/science history and R6 public whole-airliner/passenger-context fields remain boundary-explicit, not component sizing or operational parameters. R6 peer audit independently verified the added passenger-context values and rounded whole-A380 facts and its author reconciled photo credits, uncertain serials and civil type versus historical specimen origin. No calculation or design input inferred.

### Recommended final editorial corrections

1. **R1 outdated geographic gap:** index says Russian/Chinese civil sources are unavailable, but edition two expressly adds YF-77 and the LandSpace private commercial TQ-15A context in China and the USSR/Russia original lunar NK-33 historical design. Replace the region wording with “early standalone civilian and broader regional coverage still incomplete; exact exhibit and flight serials unresolved.” This is a material descriptive update, not a count change.
2. **Caravan duplicate ledger:** “Caravan nose” should be “Caravan installed engine/cowling context” (`R6-pt6a140`); the wheel reference is a separate subject. There is no additional Caravan nose-art record.
3. **Contextual art references:** explicitly distinguish R1-goddard-1926 and R1-teprelb whole-apparatus/mission-gallery leads from isolated engine photos if the stock coverage summary is read alone. R1-le7 and R1-le7a are also distinct type records sharing the same labelled JAXA comparison image, so they are not two independent photographs. The index already correctly says counts are records, not independent physical assets, and all shortlist leads remain observation only.

The new historical docking comparison, electrical gaps, and science appearance records are supported as historical/art metadata. They do not fulfill the original brief's engineering, sizing, operating, calibration, multidisciplinary reconstruction or runtime integration requests. No implementation authorization or compatibility assertion follows from this audit, and no protected photograph was downloaded or reproduced. No other files edited.

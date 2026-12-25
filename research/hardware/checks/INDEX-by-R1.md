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

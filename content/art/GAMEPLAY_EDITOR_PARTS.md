# Generic civilian passenger and passive payload game variants

Nine deliberately benign, selectable fictional game variants, in independent stock/visual fragments for integration. The historical names identify original exterior art only. The generic stock balance is intentionally identical within each group and is **not** a claim about the corresponding real object. No engineering dimensions, weights, ratings, actual crew capacity, mission capability or performance values from the historical catalogue are used.

| Code | Name | Art ID | Gameplay role |
|---:|---|---|---|
| 600 | MarcoPassivePayload | 26-marco | Cosmetic passive utility module; no probe/relay, electrical or command role |
| 601 | VoyagerPassivePayload | 27-voyager-bus | Same passive utility module with different exterior |
| 602 | MercuryPassengerCabin | 28-friendship7 | Generic passenger cabin; no command role |
| 603 | ColumbiaPassengerCabin | 29-columbia | Generic passenger cabin; no command role |
| 604 | EaglePassengerCabin | 30-eagle-cabin | Generic passenger cabin; no command role |
| 605 | DoveFrontCabin | 40-dove-cockpit | Cockpit-looking exterior on generic passenger cabin; no command role |
| 606 | DovePassengerCabin | 40-dove-cabin | Generic passenger cabin; no command role |
| 607 | AtrFrontCabin | 40-atr-cockpit | Cockpit-looking exterior on generic passenger cabin; no command role |
| 608 | AtrPassengerCabin | 40-atr-cabin | Generic passenger cabin; no command role |

The two passive variants use only the current generic Battery module's fictional envelope, dry and impact fields; electrical capacity/charge and all functional fields are omitted. The seven passenger variants use exactly the generic Vista Cabin module's fictional envelope, dry and impact fields and unchanged cabin/passenger-seat defaults. They are **not** actual historical seat counts, piloting/command modules, recoverable capsules, aircraft controls or landers. All use existing generic module behavior and Utility category; no new attachment, propulsion, flight, reentry, aerodynamic or control mechanism. The visual sidecar uses only the independent original artwork path, never `Spec.model`.

Integration: append the nine `[[parts]]` rows of `gameplay-editor-parts.toml` to `content/parts.toml`, and the paired `[[parts]]` rows of `gameplay-editor-map.toml` to the renderer's `content/art/visuals.toml` (relative art paths). Keep all existing rows and codes unchanged. These fragments do not themselves change runtime loading or packaging.

Offline structural checks (before integration, or use `--integrated` after inserting the identical stock entries):

```sh
python3 -B content/art/check_gameplay_editor_parts.py
# If original art is present in Git but another checkout:
python3 -B content/art/check_gameplay_editor_parts.py --art-tree <art-git-tree>
```

The check validates exact template balance copying, nine unique codes/names against stock and test entries, field allowlists, absence of command capability under the current generic predicate, exact expected art mapping and source mesh/RGBA presence. No simulation/vehicle tests or Rust builds run in this source-fragment batch. Actual integrated editor selection and native artwork loading are separate integration acceptance checks.

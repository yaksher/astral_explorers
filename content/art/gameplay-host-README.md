# Benign gameplay payload fragment (codes 620–626)

`gameplay-host-parts.toml` is a candidate stock append fragment, and `gameplay-host-visuals.toml` is the corresponding separate desktop art-sidecar fragment. They are **not** loaded directly by the current runtime. Root integration should append the stock rows and merge the repeated visual `[[parts]]` rows into `content/art/visuals.toml` without assigning `Spec.model` or changing existing stock entries. The renderer frames normalized catalogue artwork separately; it is not a physical part shape.

Four variants reuse exact existing fictional generic stock roles and values (no real hardware specifications):

- 620 RoverCellPair — ordinary generic Battery.
- 621 SojournerSolarDeck and 622 HubbleSolarWing — ordinary fixed generic Solar; no deployment, pointing, or new control logic.
- 623 RoverPowerModule — ordinary generic continuous Generator; intentionally no nuclear or energetic mechanism or rating.

Three separately labeled passive display modules use the existing generic Battery shell properties but no active electric, flight, or control fields: 624 MercuryPackedShell, 625 ApolloPackedShell, 626 HubbleWheelShell. The packs do not deploy and the wheel housing does not control attitude. Other payload/crew/science art belongs to the separate editor assignment; fitting and reserve art is not promoted here. In particular all eight reserve records remain optional/nonpicker.

Reproduce source-only checks from the repository root:

```sh
python3 tools/validate_host_parts.py
```

Checks candidate TOML parsing, stable code and name uniqueness against stock including test parts, strict allowed role-field sets, exact stock-copy generic values, distinct passive labels, one-to-one visual sidecars, contained relative art paths, AEM1 structural lengths and texture byte counts. This can also validate a fully appended stock manifest; a partial or modified copy fails. Source-only validation passed on the original stock manifest matching main `47cccade`; full Rust catalogue/load and native UI integration are root-side follow-up, not claimed here.

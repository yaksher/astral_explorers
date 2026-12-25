# Passive decorative catalogue structures: integration fragment

This is a source-only fragment for review, not an active stock manifest. It
proposes 12 inert placeable game modules in the Structural category and 13
appearance-only mappings. New entries are distinct decorative names; the
existing stock SII receives an appearance mapping only. No real hardware
parameters, internal components, functional coupling, storage capacity,
propulsion, deployment, separation, control or other active capability is
represented. The existing stock functional records are unchanged.

The game requires positive `dry`, `impact`, `width` and `height` on a `Spec`.
Every new record deliberately uses the identical fictional placeholders
`1, 1000, 1, 1` from the existing generic module loader fixture in
`src/craft/catalog/load.rs::manifest_edits_are_isolated_to_the_next_load`, not
numbers taken from artwork, hardware research or engineering. All use the
same ordinary `profile = { shape = "module" }`, not tank, adapter geometry,
mechanical fitting or specialized functionality. Unspecified values retain
existing defaults. In particular no `Spec.model` entry is present.

| Code | Decorative editor title | Renderer-only art |
|---:|---|---|
| 640 | Charcoal column housing | 18-electron |
| 641 | Ivory column housing | 18-falcon |
| 642 | Small ivory housing | 18-game-small |
| 643 | Broad ivory housing | 18-game-medium |
| 644 | Satin drum housing | 19-centaur |
| 645 | Rounded silver housing | 20-gr1 |
| 646 | Bronze pod housing | 20-mars |
| 647 | Shallow bronze cover | 20-lm-descent |
| 648 | Ivory transition cover | 21-lvsa |
| 649 | Ivory ring cover | 22-sic |
| 650 | Ivory dome cover | 24-atlas-lpf |
| 651 | Charcoal dome cover | 24-electron |
| 403 | Existing stock SII (title unchanged) | 19-sii |

`gameplay-terrain-parts.toml` is the proposed stock `[[parts]]` append;
`gameplay-terrain-map.toml` is the separate appearance sidecar fragment,
with paths relative to `content/art`. Do not replace physical geometry
with the decorative model or route it through `Spec.model`. Keep the
existing civilian preview gate unchanged. Codes 401,405,410,420 belong
to the initial renderer art map, and are absent here; 409 has no approved
art and 413 is outside the existing preview eligibility gate. The remaining
catalogue art stays artwork-only (no claim of additional functional records).

## Source-only acceptance

Run from the pre-integration tree, before appending the proposed stock rows:

```
python3 content/art/check_gameplay_terrain.py
python3 -O content/art/check_gameplay_terrain.py
```

The validator checks exact allowlisted inert rows and placeholder values,
unique names/save codes against existing stock/test rows, valid path and
AEM/texture framing, existing SII preview eligibility, and a combined TOML
parse preserving all prior records. Four mutated inputs are rejected. Both
commands passed on the unchanged upstream 47cccade stock manifest; its
Git blob matches the combined art branch. All 13 appearance assets also
match their Git blobs on art branch 6a0b5b0. No native build, editor
placement, live assembly display or simulation test was performed here;
actual loader/picker/renderer integration remains a parent task.

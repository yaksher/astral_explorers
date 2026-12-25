# Civilian airframe, nacelle and exterior-art catalogue

Original decorative artwork for the assigned civilian catalogue names. The model silhouettes use invented normalized artwork proportions and general exterior motifs only, not measured hardware, performance, construction drawings, functional airfoils, controls, interfaces or engineering details. No protected source art, real dimensions or runtime/manifest data are used. Ivory, graphite and muted ochre are shared across the group. Each folder contains exactly one native AEM1 model and an opaque 512×512 original RGBA8 texture. Generic end metadata, where supplied, affects visual presentation only.

Regenerate / check with `python3 -B content/art/catalogue/generate_airframes.py [ids...]` and `--check`; render neutral contact sheets with `python3 -B content/art/catalogue/preview_airframes.py output.png ids...` (NumPy and Pillow). The generator checks exact byte regeneration, AEM layout, index bounds, outward triangle orientation, normalized normals and opaque texture size. Contact sheets render actual asset bytes. No in-game integration or functional behavior is supplied.

## Coverage

| Catalogue ID | Artwork | Vertices | Triangles | Proof |
|---|---|---:|---:|---|
| `39-sic-fin` | Decorative upright beveled plate | 26 | 32 | [batch 1](airframes-batch-1.png) |
| `40-dove-cockpit` | Rounded classic civil nose, invented glazing | 369 | 560 | [batch 1](airframes-batch-1.png) |
| `40-dove-cabin` | Classic exterior cabin window motif | 246 | 320 | [batch 1](airframes-batch-1.png) |
| `40-dove-lf` | Classic blank decorative body skin | 246 | 320 | [batch 1](airframes-batch-1.png) |
| `40-atr-cockpit` | Broader modern civil nose, fractional graphic glazing | 369 | 560 | [batch 1](airframes-batch-1.png) |

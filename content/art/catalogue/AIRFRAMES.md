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
| `40-atr-cabin` | Modern windowed body skin, circular visual-end metadata | 246 | 320 | [batch 2](airframes-batch-2.png) |
| `40-atr-lf` | Modern blank body skin, circular visual-end metadata | 246 | 320 | [batch 2](airframes-batch-2.png) |
| `43-skyhawk-wing` | Straight decorative beveled plate | 26 | 32 | [batch 2](airframes-batch-2.png) |
| `44-737-wing` | Swept-style decorative plate | 32 | 40 | [batch 2](airframes-batch-2.png) |
| `45-cub-rudder` | Upright decorative tail plate | 38 | 48 | [batch 2](airframes-batch-2.png) |
| `46-archer-stabilator` | Wide low decorative tail plate | 26 | 32 | [batch 2](airframes-batch-2.png) |
| `47-shuttle-elevon` | Angular decorative panel | 26 | 32 | [batch 3](airframes-batch-3.png) |
| `48-caravan-gear` | Single-wheel exterior art | 300 | 384 | [batch 3](airframes-batch-3.png) |
| `48-dash8-gear` | Twin-wheel exterior art with graphic connector | 600 | 768 | [batch 3](airframes-batch-3.png) |
| `41-hf120` | Compact opaque nacelle exterior with graphic face | 328 | 480 | [batch 3](airframes-batch-3.png) |
| `42-pw1524g` | Broad opaque nacelle exterior with graphic face | 328 | 480 | [batch 3](airframes-batch-3.png) |
| `later-pt6a-140` | Classical nose with flat decorative petal silhouette | 406 | 576 | [batch 3](airframes-batch-3.png) |

ATR circular skin metadata passed the shared transient art seam tool for disabled, lower, upper and both-end flags. Noncircular and plate art deliberately has no seam metadata. No duplicate alternate models are saved.

All 17 assigned catalogue IDs (14 airframes, two jets, one reserve) are present exactly once in the generator and table. All three contact sheets were visually inspected; `--check` passes the entire group. Nacelle face motifs are opaque textures; none depicts engine internals. Wing/tail panels and propeller petals are deliberately flat cosmetic bevelled slabs, not flight surfaces or operational blades. Wheel art contains only blunt exterior shapes, no mechanism. No real part dimensions, performance numbers, engineering parameters or compatible mechanical interfaces were authored.

# S-IVB & instrument-unit exterior art

Original mildly stylized, closed exterior shell for the existing game stock part. Ivory painted body, graphite trim and belt, a restrained ochre accent, panel seams and softly blended raised rings. No internal machinery, engineering data, or gameplay properties are represented.

The normalized ring profile is authored in `generate.py`; export fits the game's existing stock visual envelope only, in centered Y-up AEM1 coordinates. The asset uses **1,274 vertices, 2,304 triangles, one opaque 512 × 512 RGBA8 page**. The side seam duplicates matching position and normal attributes for wrapped UVs; the rounded bands use smooth unit normals and the flat decorative closures have separate cap normals. The texture ID is 1 (`1.rgba`).

Reproduce from repository root with Python 3.11+ and Pillow/NumPy:

```sh
python3 content/art/SIVB/generate.py
```

The generator checks the written AEM1 header, byte counts, indices, material, unit normals, winding, wrapped seam and unchanged export bounds. It creates the neutral two-angle `preview.png` by rasterizing the actual exported mesh and texture with interpolated normals, depth and antialiasing. Two consecutive generations matched file hashes on the authoring environment. Native in-game asset binding/capture remains to be verified during integration; this directory does not modify the shared manifest, renderer or simulation.

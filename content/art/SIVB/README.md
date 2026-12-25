# S-IVB & instrument-unit exterior art

Original mildly stylized, closed exterior shell for the existing game stock part. Ivory painted body, graphite trim and belt, a restrained ochre accent, panel seams and softly blended raised rings. No internal machinery, engineering data, or gameplay properties are represented.

The normalized ring profile is authored in `generate.py`; export fits the game's existing stock visual envelope only, in centered Y-up AEM1 coordinates. The asset uses **1,274 vertices, 2,304 triangles, one opaque 512 × 512 RGBA8 page**. The side seam duplicates matching position and normal attributes for wrapped UVs; the rounded bands use smooth unit normals and the flat decorative closures have separate cap normals. The texture ID is 1 (`1.rgba`).

Reproduce from repository root with Python 3.11+ and Pillow/NumPy:

```sh
python3 content/art/SIVB/generate.py
```

The generator checks the written AEM1 header, byte counts, indices, material, unit normals, winding, wrapped seam and unchanged export bounds. It creates the neutral two-angle `preview.png` by rasterizing the actual exported mesh and texture with interpolated normals, depth and antialiasing. Two consecutive generations matched file hashes on the authoring environment. Native in-game asset binding/capture remains to be verified during integration; this directory does not modify the shared manifest, renderer or simulation.

## Single mesh, decorative end morph

`seams.json` declares only the lower and upper decorative bevel runs of this same AEM1 mesh. Each full-weight side run targets a cylindrical radial normal and the corresponding cap-rim run targets its existing axial normal. Centers, UVs, Y coordinates and unrelated panel vertices remain untouched. Radius is taken from the existing authored full-radius collar in exported visual coordinates. No mechanical pairing or other gameplay decision is inferred; the renderer supplies independent visual-only lower/upper flags.

After integrating the shared visual helper, reproduce metadata and the neutral two-copy comparison with:

```sh
python3 content/art/SIVB/generate_seams.py
```

Or pass `--helper PATH/to/tools/art_seam.py` while using the shared helper checkout separately. `seam_preview.png` compares the original and flush-flag exterior surfaces with the same framing, using transient copies of the one stored AEM1 file. The script calls the shared implementation for none, lower, upper and both flags; checks byte-exact no-flag output, unchanged source AEM, unchanged unaddressed vertices/UV/material/index/Y values, coincident cap/side rims, expected radial normals, finite unit normals and nondegenerate triangle winding. All four modes passed using the actual shared Rust-backed Python helper; two independent generates gave identical metadata and preview SHA256. The original model, texture and standalone preview remained byte-identical. In-game runtime flag selection is separate and not tested here.

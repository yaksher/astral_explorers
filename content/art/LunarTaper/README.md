# LunarTaper — decorative ivory transition shell

Original, mildly stylized exterior artwork for the existing fictional stock
adapter. A quiet ivory shell is framed by satin gray collars, graphite
pinstripes and restrained warm ochre accents, with subtle painted panel
boundaries. The plain closed ends contain no interior details or mechanical
features. The model is artistic only, not a physical or engineering model.

## Files and reproduction

- `generate.py`: authored normalized visual profile, smooth normals, UVs,
  original procedural color texture, visual-envelope transform, binary
  validation, and an optional neutral orthographic preview rasterizer.
- `model.aem`: AEM1 little-endian mesh (980 vertices, 1,728 triangles,
  5,184 indices; one texture layer and material).
- `1.rgba`: 512 × 512 opaque RGBA8 original texture; row zero maps to
  texture v=0. The texture is periodic at its duplicated UV seam.
- `seams.json`: optional art-only end morph metadata with independently
  authored lower and upper nominal visual circles.
- `preview.png`: 768 × 768 static neutral preview of the exact exported
  mesh and texture, supersampled. It is an independent CPU art preview,
  not an in-game render or performance benchmark.

From the repository root, regenerate the model and raw texture with Python
3.11+ (standard library only):

```sh
python3 content/art/LunarTaper/generate.py
```

For the PNG preview, NumPy and Pillow are required:

```sh
python3 content/art/LunarTaper/generate.py --preview
```

The normalized artistic surface uses a unit-height shell and no actual
hardware dimensions. Export reads only the existing fictional catalogue's
visual width/height envelope for LunarTaper, scales the normalized decorative
mesh to those render units, and renormalizes normals after the inverse-transpose
scale. It does not modify the catalogue, physics, renderer, or gameplay.

The generator validates framing and counts, finite vertices in the visual
envelope, unit normals, bounded UVs and indices, triangle winding/nondegeneracy,
the duplicated UV seam's equal position and normal, matching texture seam,
and one fully opaque material layer. The independent preview uses those
validated exported bytes. Artwork is staged only: no manifest or runtime
activation is included, and actual in-game integration remains separate.


## Optional visual flush joins

The original AEM, texture and standalone preview are deliberately unchanged.
The optional version-1 metadata supplies two independent visual match
radii rather than assuming the two ends of this decorative taper are the
same circle. Only the outer rounded collar rows and the duplicate cap
perimeters are listed, with the contact row and its cap perimeter at full
weight and fading weights into the unchanged authored body. Cap centers,
all other vertices, UVs and materials are untouched.

The shared renderer decides whether an end has a matching visual circle
and applies its generic optional morph to the one stored asset. A mismatched
or unattached visual end must remain exactly the original. These are
art-only metadata values in the existing fictional render envelope, not
physical attachment geometry, construction measurements, or gameplay
changes. No second mesh or runtime/manifest change is included here.

After the shared `tools/art_seam.py` helper is available, verify and render
all four explicit visual end-match modes:

```sh
python3 content/art/LunarTaper/verify_seams.py --preview
```

For separate worktrees, pass `--helper /path/to/tools/art_seam.py` to use the
same shared implementation. The local verification checks unchanged AEM
framing/indices/map IDs, y coordinates, UVs and material; no changes outside
the selected end runs; unit normals; coincident duplicate contact perimeters
at each selected art circle; and independence of the opposite end. The
mismatched/unattached flags leave every byte unchanged. It does not decide
whether two scene objects match or reproduce the shared transform.

`seam-preview.png` is the compact neutral comparison of one asset with the
four explicit flag combinations (no neighboring model or actual in-game
attachment is depicted). Verified using the shared Rust transform via its
Python helper: no-match 0 changed vertices, lower-only 244, upper-only 244,
both 488. Original `model.aem`, `1.rgba`, and `preview.png` are byte-identical
to the approved standalone artwork. No duplicated AEM or runtime activation.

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

# S-IC exterior art study

An original, mildly stylized decorative shell for Astral Explorers: warm ivory, broad graphite markings, restrained panel accents, and a small invented AE mark. There are no copied images, logos, engineering drawings, internal mechanisms, or functional hardware. The simple solid closures and rounded cosmetic silhouette are not real assembly interfaces.

- `model.aem`: native AEM1 game-renderer geometry, 392 vertices and 576 triangles, smooth blended side/bevel vertex normals and separate flat decorative end-plate normals.
- `1.rgba`: opaque 512×512 original procedural diffuse artwork (RGBA8, one native texture layer).
- `generate.py`: normalized art-only authoring mesh, exported by scaling to the existing fictional game's visual envelope; the stock manifest is read-only. Normal transformation is adjusted for that display scale.
- `preview.png`: neutral two-angle software art proof rendered from the actual exported AEM1 and RGBA, not an in-game capture. `preview.py` uses NumPy and Pillow.

Regenerate from the repository checkout:

```sh
python3 content/art/SIC/generate.py
python3 content/art/SIC/generate.py --check
python3 content/art/SIC/preview.py
```

The check confirms deterministic asset bytes, format length, texture opacity, index bounds, unit normals, visual envelope bounds and outward triangle orientation. The art preview has been visually inspected. The native runtime/manifest integration is deliberately separate; no gameplay values, vehicle behavior, shared renderer code, or engineering data are changed here.

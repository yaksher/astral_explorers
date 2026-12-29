# S-IC exterior art study

An original, mildly stylized decorative shell for Astral Explorers: warm ivory, broad graphite markings, restrained panel accents, and a small invented AE mark. There are no copied images, logos, engineering drawings, internal mechanisms, or functional hardware. The simple solid closures and rounded cosmetic silhouette are not real assembly interfaces.

- `model.aem`: native AEM1 game-renderer geometry, 392 vertices and 576 triangles, smooth blended side/bevel vertex normals and separate flat decorative end-plate normals.
- `1.rgba`: opaque 512×512 original procedural diffuse artwork (RGBA8, one native texture layer).
- `generate.py`: normalized art-only authoring mesh, exported in the original visual envelope. The renderer fits the shell and its two seam circles to the installed dimensions. Normal transformation is adjusted for that display scale.
- `preview.png`: neutral two-angle software art proof rendered from the actual exported AEM1 and RGBA, not an in-game capture. `preview.py` uses NumPy and Pillow.

Regenerate from the repository checkout:

```sh
python3 content/art/SIC/generate.py
python3 content/art/SIC/generate.py --check
python3 content/art/SIC/preview.py
```

The check confirms deterministic asset bytes, format length, texture opacity, index bounds, unit normals, visual envelope bounds and outward triangle orientation. The art preview has been visually inspected. The native runtime/manifest integration is deliberately separate; no gameplay values, vehicle behavior, shared renderer code, or engineering data are changed here.

## Decorative end treatment proof

`seams.toml` marks only the exterior side-bevel and corresponding cap-rim vertex runs for each end, including the adjacent blend normals. The ordinary model is unchanged. Each visually flush state uses the shared `tools/art_seam.py` transient morph helper to move those decorative rim vertices to the art-only circular radius and adjust their display normals. The artwork texture, UVs, original vertex/index count and axial coordinates are unchanged; cap centres and the remaining vertices are left as authored. Exposed boundary and deliberately different visual circular size leave the morph disabled.

`seam-preview.png` shows the three states and close views; `seam-detail.png` compares rounded versus flush visual states at the same scale. Both are neutral software art proofs using the same single original input AEM file. The demonstrations intentionally use explicit visual flags and aligned copies of the same circular tessellation: they are not physical placement, collision, attachment or compatibility logic. Different mesh resolutions or angular orientations are not certified as seamless. No alternate AEM meshes are saved.

After the shared art seam tool is available and built, regenerate:

```sh
python3 -B content/art/SIC/generate.py --check
python3 -B content/art/SIC/seam_preview.py
```

For a separately checked-out tool use `--seam-tool /path/to/tools/art_seam.py`. The proof checks the disabled morph is byte-identical, other-end/unaffected vertices remain exact, topology and UVs are unchanged, enabled end runs reach the expected visual radius with their intended radial/flat-cap unit normals, and the aligned example's visible circular rim coordinates coincide. The binary helper returns transient AEM bytes through memory only. There is no runtime wiring, physics, selection, attachment logic or vehicle-behavior change in this art-evidence commit.

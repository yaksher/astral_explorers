# Orbital Ring — exterior appearance concept

Original, modest-poly decorative artwork for a fictional civilian orbital
ring. The continuous silhouette, ivory rim, graphite band and restrained
ochre paint are invented; there are no operative docking components,
internal mechanisms, engineering specifications or copied reference assets.

![Three neutral art views](preview.png)

## Files

- `generate.py`: normalized authoring geometry, painted albedo, AEM1 export
  and independent art preview. At export it reads the existing fictional
  game's visual envelope without modifying any stock part metadata.
- `model.aem`: 1,105 vertices / 2,048 triangles, smooth unit normals,
  one UV material; little-endian game-native AEM1.
- `1.rgba`: 512 × 512 × 4 opaque RGBA8 original albedo bytes.
- `preview.png`: three orthographic views from the exported mesh and
  albedo (illustrative software lighting).
- `game-thumbnail.png`: the real existing AEM1 thumbnail fallback's
  128 × 128 image, generated through the narrow check below.

The model is Y-up, with source artwork normalized to unit height and
bounded by radius 0.5. The exporter scales position to the existing
fictional game's visual envelope and inverse-transposes/renormalizes
normals. This matches the AEM1 loader's current Y-centering convention.
The authoring geometry and texture do not represent actual dimensions
or functional construction.

## Reproduce and verify

From the repository root, with Python 3.11+, NumPy and Pillow:

```sh
python content/art/DockingRing/generate.py
```

The generator verifies AEM1 magic/length/layer/index records, emitted
bounds, nondegenerate correctly wound triangles, texture size, UV
seams and unit normals, then renders the exported bytes. A second
generation matched all three generated files byte-for-byte on Python
3 with NumPy 2.3.5 and Pillow 13.0.0.

The actual generic `src/imported_mesh.rs` and `src/thumbnail_mesh.rs`
are also exercised directly, without building or executing the
simulation or GPU host:

```sh
mkdir -p target/art-check
rustc --edition 2024 -O content/art/DockingRing/check_loader.rs \
  -o target/art-check/check-loader
python - <<'PY'
from pathlib import Path
import subprocess, tomllib
from PIL import Image
asset = Path("content/art/DockingRing")
with open("content/parts.toml", "rb") as f:
    spec = next(p for p in tomllib.load(f)["parts"] if p["name"] == "DockingRing")
subprocess.run(["target/art-check/check-loader", str(asset / "model.aem"),
                str(spec["height"]), "target/art-check/icon.rgba"], check=True)
raw = Path("target/art-check/icon.rgba").read_bytes()
Image.frombytes("RGBA", (128, 128), raw).save(asset / "game-thumbnail.png", optimize=True)
PY
```

Observed on Rust 1.95: real decoder accepted the exact mesh and page;
model append retained the expected counts, texture flags, unit normals,
valid indices and visual Y center. Reused asset preparation kept the
same revision. Existing CPU thumbnail fallback returned covered and
transparent pixels with clear corners. This is not a native GPU test.

## Staged art, not enabled in gameplay

No manifest, simulation, catalog behavior or rendering code changed.
The stock `model` field is already used by nonvisual stock semantics;
do not set it simply to enable decorative stock art. Any later stock
art route must isolate appearance-only paths and preserve all existing
stock behavior, including the civilian preview guard. Package the
runtime assets with the stock content when the neutral art route is
approved and tested. The separate source and previews remain usable
without modifying any game state.

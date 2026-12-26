# Isolated desktop catalogue artwork route

![Actual neutral editor catalogue captures, cropped and enlarged for legibility](visual-preview-evidence/catalogue-crops.png)

The optional `visuals.toml` sidecar maps permanent stock codes to
relative AEM1 artwork:

```toml
[[parts]]
code = 420
model = "DockingRing/model.aem"
```

The path is relative to the art directory beside the selected stock parts
manifest (including application Resources). The desktop-only reader
rejects malformed, oversize, duplicate or escaping mappings, keeps
existing imported artwork behavior and leaves the original stock
`Spec.model` property alone. Missing or invalid art falls back to the
previous procedural preview/icon. The loader validates bounded AEM1
counts and all referenced regular sibling RGBA8 pages. Artwork uses its
own separately owned preview vertex/index/texture buffers and fits the
tile using its own visible bounds. The existing civilian eligibility
guard, thumbnail cache/history and preview memory budget remain in
effect. Static stage/drag icons share the isolated thumbnail stream;
unmapped stage vector icons retain their original cache.

The application bundle recipe copies runtime artwork files only
(`model.aem`, numeric `.rgba` pages, `visuals.toml`), not artwork
authoring scripts, concept previews or research metadata. The recipe
was inspected with `make -n app` on Linux; actual macOS packaging remains
untested here.

The combined catalogue at `f743669` contains 28 new neutral entries:
12 utility, four electrical and 12 structural, with 33 optional artwork
mappings total (including five eligible existing stock entries).
The stock and test records from before the integration were preserved;
the new sidecar is not part of stock catalogue identity. All 33 mapped
entries have empty functional `model` paths and pass the existing
preview eligibility checks.

The current [sidecar](visuals.toml) contains 87 mappings. Eagle's command
cabin (754) and descent deck (693) use the [native Eagle mesh](../../src/eagle_mesh.rs)
for their catalogue previews, assembly, picking and flight. The earlier
catalogue meshes remain in the art library.

**S-IVB J-2**
code 406 and the bare **J-2** code 453 both use
`catalogue/08-j2/model.aem`. Their installed and bare dimensions remain
separate in the stock manifest. **Ruth. Vac** code 429 and **MVac**
code 432 retain their respective Rutherford Vacuum and Merlin Vacuum
art routes with the smaller bare-engine envelopes. The historical counts
and captures above describe the earlier integration.

## Verification

The focused release-profile tests at `99df903` use the actual desktop
source. The later integration `f743669` changes catalogue and art data,
not Rust source, and the same test executable was rerun against that
integrated stock file/sidecar.

- [Four focused sidecar tests](visual-preview-evidence/integrated-sidecar.log):
  path/duplicate/size rejection, real source-linked complete texture
  validation, distinct mapped preview and exact missing-art stock
  fallback, unchanged eligibility check, independent static/hover
  thumbnail stream.
- [All eligible stock preview quarter turns](visual-preview-evidence/integrated-yaw.log),
  [tile framing](visual-preview-evidence/integrated-icons.log),
  [unchanged stage icon cache](visual-preview-evidence/integrated-stage.log),
  [thumbnail cache](visual-preview-evidence/integrated-thumbnails.log)
  passed with integrated data. The optional externally installed
  imported-catalogue test is ignored because such a catalogue is not
  present.
- [All 33 source-linked mapped artwork loads and static thumbnail checks](visual-preview-evidence/integrated-mapped-loader.log)
  passed independently. The audit checked the three new categories,
  no functional model path and the unchanged civilian guard.

For the generic visual-loader check (run from repository root):

```sh
mkdir -p target/visual-art
rustc --edition 2024 -O -A dead_code tools/check_visual_art.rs \
  -o target/visual-art/check-all
python - <<'PY'
from pathlib import Path
import subprocess,tomllib
m=tomllib.loads(Path("content/art/visuals.toml").read_text())["parts"]
subprocess.run(["target/visual-art/check-all",
    *(str(Path("content/art") / p["model"]) for p in m)],check=True)
PY
```

## Actual neutral desktop captures

Built the integrated desktop executable at `f743669` in a fresh release
profile configuration with LTO disabled, eight codegen units and one
build job (reused existing Cargo dependency target). CLI SHA-256:
`7e29b773706e3652a99296f3ec8e93e3a62f10e658bd2c2317708864688c1852`.

Linux x86-64 software Vulkan, **llvmpipe** and isolated verified SDL
3.4.22, Khronos validation enabled, requested 1× MSAA. No physical GPU
or display qualification.

The historical neutral VAB `--capture ... bay --find MarCO` (then code 600)
was run in independent processes with no sidecar, malformed sidecar,
valid integrated art, and a hovered art tile. The [reproduction
runner](../../tools/test_visual_art_route.py) makes fresh temporary
stock-content folders with identical stock parts bytes for the no-art
and malformed-art controls. The current MarCO core uses code 750. Run the
updated example under the available software Vulkan/SDL environment:

```sh
RUSTC_WRAPPER= cargo build --frozen --bin astral-explorers
python3 -B tools/test_visual_art_route.py target/debug/astral-explorers \
  --out target/visual-art/marco --query MarCO --code 750
```

Historical result for code 600 ([gate log](visual-preview-evidence/marco-gate.log),
[native messages](visual-preview-evidence/native-messages.log),
[hashes](visual-preview-evidence/native-capture-hashes.log)):

- Absent and malformed artwork produce **byte-identical complete KFR
  and PNG** captures.
- Valid new part art and hovered art have different actual thumbnail
  pixels and PNGs from their control; all KFR hull, index, subdraw,
  member pose, terrain, tree, sprite, effect, hull-albedo and portrait
  geometry batches equal the absent-art capture. No assembly mesh
  replacement occurred.
- Actual native replays of valid art and hovered capture PNGs reproduce
  the original bytes. The capture and replay requests verify three
  raw iterations. No validation diagnostics.
- Actual neutral editor search captures for cabin, decorative housing
  and solar entries and explicit **Utility**, **Electrical** and
  **Structural** category captures all succeed with three readbacks,
  no validation diagnostics. The montage above consists only of
  enlarged crops of those actual UI screenshots; no synthetic
  catalogue image.

The full unmodified screenshots and KFRs are local test outputs, not
repository artwork or gameplay data. The small montage and exact
hashes preserve the neutral visual evidence.

## Playable catalogue and rigid hull art

The stock picker has 113 playable parts. Find hardware by name or
category. Scenario and test fixtures stay outside the picker. The 89 stock
artwork routes resolve to 87 distinct AEM meshes. The strut fitting tool
loads one additional mesh through its own icon. Multi-nozzle parts show
their installed bell pattern.

The playable presets cover propulsion, tanks, adapters, stage releases,
docking port variants, command modules, power and recovery hardware,
landing gear and aircraft parts. Wing spans, chords and sweep use the
same editable panel geometry and flight model as the original stock
wings. The PT6A-140 style turboprop uses a low-speed thrust approximation
with ambient oxygen and the existing liquid fuel supply. It has no blade
animation or pitch control.

A visual row with code, model and assembly = true can provide the fitted
exterior of an axial module, separation collar, tank, tapered adapter or
solar array. Driven wheel artwork fits the installed tread diameter and
axial width, with a separate fork between the hub and carrier. The renderer fits the selected skin to the installed
dimensions. Tapered tanks and adapters follow their fitted faces, including
reversed tapers. The tank art uses the same position and normal transform
as the fallback shell. Crewed Mercury, Columbia and Eagle
modules use the same exterior in assembly and flight. Radial solar arrays
map the cell face to the broad side of the deployed plate. Their span,
chord and thickness each have their own scale. Recovery canopies
and EVA draw independently. Picking and strut attachments keep the
procedural triangles. The picker retains its independent art and memory limits.

Whole tanks keep their fitted artwork when they buckle or dent. The
[renderer](../../src/folded_art.rs) divides long panels at the creases and
interpolates both texture coordinates. If the shared mesh budget cannot
fit the extra triangles, the original textured mesh still shortens and
dents at its existing vertices. Painted markings on procedural tanks
follow the same folds. A torn half uses its own open shell. The choice is
local to each part, so a neighbouring tank can keep its artwork. Missing
or malformed art, wear without a fold, damaged non-tanks, working nozzles,
gear, ports, the open cockpit and controls use procedural geometry.

Atlas and Electron fairings use shaped contact hulls. The artwork supplies
the exterior appearance while the installed part definition determines its
behavior. [Matching circular ends](SEAM_MORPH.md#fitted-reversible-joins-in-the-editor-and-flight)
use optional bevel metadata. Ratings are game approximations where the
hardware survey does not establish directly usable parameters.

The earlier capture results above apply to the preview-only route
before the live hull option was added. See [task 13](../../tracker/13.md)
for gameplay checks and [task 30](../../tracker/30.md) for renderer checks.

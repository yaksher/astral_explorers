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

The editor has 153 stock parts. Find the new civilian hardware by name
or category. The 106 stock artwork routes resolve to 87 different AEM
meshes. The strut fitting tool loads the remaining mesh through its own
icon. The six engine pack reference cards use existing playable
multi-nozzle parts whose visible bells follow the installed socket
pattern.

The playable presets cover propulsion, tanks, adapters, stage releases,
docking port variants, command modules, power and recovery hardware,
landing gear and aircraft parts. Wing spans, chords and sweep use the
same editable panel geometry and flight model as the original stock
wings. The PT6A-140 style turboprop uses a low-speed thrust approximation
with ambient oxygen and the existing liquid fuel supply. It has no blade
animation or pitch control.

A visual row with code, model and assembly = true can provide the fitted
exterior of an axial module, separation collar, tank or solar array. The renderer
fits the height and radial envelope of the selected skin to the installed
dimensions. Tapered tanks deform the scaled art with the same position and
normal transform as the fallback shell. Crewed Mercury, Columbia and Eagle
modules use the same exterior in assembly and flight. Radial solar arrays
map the cell face to the broad side of the deployed plate. Their span,
chord and thickness each have their own scale. Recovery canopies
and EVA draw independently. Picking and strut attachments keep the
procedural triangles. Missing or malformed art, damage, working
nozzles, gear, ports, the open cockpit and controls use procedural geometry.
The picker retains its independent art and memory limits.

Atlas and Electron fairings are closed nose cones with shaped contact hulls. The rover wheels roll and brake.
The camera, antenna, folded arm and NSTAR housing are fixed payloads.
The Hubble solar wing produces power in its fixed pose. Fairing
jettison, driven rover wheels, antenna or arm articulation, and
power-limited ion thrust remain separate features. [Matching circular ends](SEAM_MORPH.md#fitted-reversible-joins-in-the-editor-and-flight) use optional bevel metadata.
The new ratings reuse the existing game systems and are approximations
where the hardware survey does not establish directly usable parameters.

The earlier capture results above apply to the preview-only route
before the live hull option was added. See [task 13](../../tracker/13.md)
for gameplay checks and [task 30](../../tracker/30.md) for renderer checks.

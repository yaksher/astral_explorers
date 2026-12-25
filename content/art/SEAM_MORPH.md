# Render-only decorative circular seam morph

![Neutral visual comparison](seam-preview.png)

Each art asset retains **one authored AEM1 mesh** and, optionally, a small
`seams.json` file. The generic morph is a standalone Rust implementation
(`tools/art_seam.rs`) with a thin Python authoring/preview bridge. It changes
a fresh temporary **art-owned** draw buffer; it never changes the source
asset, the triangle topology or texture page.

## Sparse per-end metadata

The art's own local axis is +Y. Radii refer to the exported fictional
visual mesh, not a physical part or an actual object. A lower and upper
end may have different radii. Example (illustrative unit art):

```json
{
  "version": 1,
  "lower": {
    "radius": 0.5,
    "runs": [
      {"first": 0, "count": 65, "weight": 1.0, "normal": "radial"}
    ]
  },
  "upper": {
    "radius": 0.5,
    "runs": [
      {"first": 325, "count": 65, "weight": 1.0, "normal": "radial"}
    ]
  }
}
```

Each run names a contiguous span of vertex indices in the original AEM:
move its X/Z radius toward the matching end radius by the weight in
[0,1], keep Y unchanged, and blend/re-normalize its normal toward
`radial` (outward side), `cap` (end-plane normal) or preserve its
authored normal exactly (`keep`). Use weight 1 on the contact
perimeter and round-over rows that should become a straight side;
partial weights can blend the neighboring decorative profile.
Coincident duplicated side/cap perimeter vertices must receive the
same position weights, with their appropriate normal targets.
Do not include unrelated body geometry, inner detail, or center-axis
vertices. Runs are sorted within each end, mutually disjoint across
both ends, and validated before any mutation. The original geometry
is the reversible rest state; never cumulatively morph an already
morphed buffer. Free/free is byte-identical.

The caller supplies independent lower/upper **visual** flush flags.
Only facing, touching, matching-diameter circular art silhouettes
should set both corresponding flags. The example preview uses aligned
art axes and an explicit visual radius/gap comparison. A mismatched or
separated visual pair supplies false and keeps the authored round-over.
No simulation, structural connection or contact behavior is inferred
or modified. Exact coincident polygon rims additionally require aligned,
compatible rim sampling; merely matching abstract circle radii is not
an exact topology-alignment guarantee.

## Reproduce the neutral fixture

From the repository root (Rust 1.95; Python/NumPy/Pillow for images):

```sh
mkdir -p target/art-seam
rustc --edition 2024 -O tools/art_seam.rs -o target/art-seam/morph
rustc --edition 2024 --test tools/art_seam.rs -o target/art-seam/tests
target/art-seam/tests
python tools/test_art_seam.py --preview content/art/seam-preview.png
```

The Python callable is `tools/art_seam.py::morph_aem(original_bytes,
metadata, lower_flush=False, upper_flush=False)`. It marshals JSON
metadata to the same Rust transform via stdin/stdout. No alternate
mesh file is written: returned bytes are temporary draw data.
The caller can optionally specify the Rust executable path with
`binary=` or `ASTRAL_ART_SEAM_BIN`. The compact metadata is validated
before processing and errors leave original bytes intact.

Observed: four Rust tests passed (independent reversible states,
weights/normal preservation, malformed transactional failures,
adapter and all truncated requests). The neutral synthetic-cylinder
fixture checks all four end states, exact unchanged bytes, preserved
Y, UV, index/material layout, unit normals, expected visual radii,
outward winding and coincident facing rims at matching aligned
contact. Mismatched and separated art flags preserve the rounded bytes.
The image is rendered from the same Rust-produced transient geometry.

The original DockingRing artwork also has [sparse metadata](DockingRing/seams.json).
Its four state outputs passed the same byte/geometry checks, and
each transient variant passed the real source-linked AEM1 loader
and existing CPU thumbnail fallback (`DockingRing/check_loader.rs`):
correct visual centering, material flags, exact page, valid indices
and unit normals. Temporary test files were removed. No alternate
AEM1 variants are stored in the asset tree.

## Integration boundary and remaining work

The original standalone prototype described here is now shared by the
isolated [neutral in-game visual seam activation](SEAM_ACTIVATION.md).
The prototype itself remains a reusable **art-only transform and visual
fixture**; see that report for the retained renderer route and tests. The existing assembled
stock mesh is shared with selection and attachment geometry; directly
morphing that buffer or setting the nonvisual stock `Spec.model`
property would not be isolated. See [routing plan](ROUTING_PLAN.md)
for a separate artwork route. A future renderer-only owned draw mesh
can apply the transform at visual-state changes, restoring from the
authored source when either flag changes, retaining the original
logical geometry. A separate visible adjacency decision must supply
the flags; do not derive them from or alter any functional hardware
state. Retain compatibility with missing/malformed metadata and
free artwork by using the unmodified source on failure. No production
app, model property, attachment, selection, simulation, wall or
control code is modified by this feature. Native live-renderer
qualification remains open.

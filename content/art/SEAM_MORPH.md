# Render-only decorative circular seam morph

![Neutral visual comparison](seam-preview.png)

Each art asset retains **one authored AEM1 mesh** and, optionally, a small
`seams.toml` file. The [profile transform](../../src/art_profile.rs) is shared by the desktop renderer
and the standalone Rust tool (`tools/art_seam.rs`). It changes
a fresh temporary **art-owned** draw buffer; it never changes the source
asset, the triangle topology or texture page.

## Sparse per-end metadata

The art's own local axis is +Y. Radii refer to the exported fictional
visual mesh, not a physical part or an actual object. A lower and upper
end may have different radii. This example uses unit art.

```toml
version = 1

[lower]
radius = 0.5
runs = [
  { first = 0, count = 65, weight = 1.0, normal = "radial" },
]

[upper]
radius = 0.5
runs = [
  { first = 325, count = 65, weight = 1.0, normal = "radial" },
]
```

Keep both tables even when one end has no matching surface. Use
`runs = []` for that end. Authoring scripts share
[`encode_seams`](../../tools/art_seam.py) for deterministic UTF-8 output
with round-trip numeric precision. Run `python3 -B tools/test_visual_seam_checks.py`
to verify every sidecar. The runtime reads an ordinary file of at most
64 KiB next to the model. Unknown fields, duplicate keys, malformed
runs or invalid geometry disable the optional morph for the whole mesh.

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

From the repository root (Rust 1.95, Python 3.11+, NumPy and Pillow for images):

```sh
mkdir -p target/art-seam
rustc --edition 2024 -O tools/art_seam.rs -o target/art-seam/morph
rustc --edition 2024 --test tools/art_seam.rs -o target/art-seam/tests
target/art-seam/tests
python tools/test_art_seam.py --preview content/art/seam-preview.png
```

The Python callable is `tools/art_seam.py::morph_aem(original_bytes,
metadata, lower_flush=False, upper_flush=False)`. Pass a parsed table or
a path to the TOML file. The helper sends a binary request to the same
Rust transform via stdin/stdout. The returned mesh bytes stay in memory.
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

The original DockingRing artwork also has [sparse metadata](DockingRing/seams.toml).
Its four state outputs passed the same byte/geometry checks, and
each transient variant passed the real source-linked AEM1 loader
and existing CPU thumbnail fallback (`DockingRing/check_loader.rs`):
correct visual centering, material flags, exact page, valid indices
and unit normals. Temporary test files were removed. No alternate
AEM1 variants are stored in the asset tree.

## Fitted, reversible joins in the editor and flight

Run the [native capture and replay check](SEAM_ACTIVATION.md) to compare matched and exposed rims with the same camera.

The [exterior pass](../../src/assembly_art.rs) reads bounded, optional metadata
beside the stock AEM. It checks the version, radii, sorted disjoint runs,
face locations and transformed vertex data when loading each mesh. Straight barrels keep the authored bevel when a sidecar is missing or
malformed. An editable adapter needs both radii to fit the skin. It uses
the procedural shell if either end is unavailable.

The catalogue declares the eligible ends of each stock skin in
[`flush_ends`](../parts.toml). Use `top`, `bottom`, or `both` for a
circular rim that can join flush. Omit it for other shapes. This lets the
editor size a new tank consistently even when a mesh fails to load or
exceeds the draw budget. After changing a rim, run
`cargo test --frozen --bin astral-explorers stock_flush_faces` to check
the declarations against the actual artwork. Motor and booster ends use
the installed geometry.

The renderer checks consecutive axial neighbours within one column.
It reserves both artwork meshes and requires a valid run at each facing
rim. A procedural member can instead supply a full-radius socket, such
as the wide end of a cone or an installed motor sleeve. An empty run
list leaves an end unavailable. The fitted upper diameter on a capsule
is checked against its smaller recovery socket.

The [visual fit](../../src/flush_fit.rs) compares the actual transformed
socket centres, including the separate offsets at each end of a skewed
barrel. Let D be the smaller diameter at the joint. Allow up to 0.3% of D
in diameter difference (8 mm maximum), 0.1% of D in centre distance
(3 mm maximum) and 0.0003 in the length of the difference between the
two unit stack axes (about 0.017°). Parking a part or exceeding any
limit restores the bevels. The opposite join remains independent.

Starting from the immutable source, fit the lower skin to the upper
circle, or the artwork skin to a fixed procedural face. Correct the
vertices and normals after tapering. The correction fades over the
shorter of 12 cm and a quarter of the part's length. This preserves the
original UVs and leaves placement, picking, struts and collision shapes
unchanged. Damage or a full draw budget can still force a fallback.

To compare a tapered join, save this line to `target/fit.craft`.

```text
KSP15 0 ~0191a[2.5:3.7:2:M]~0195a[3.7:2.4:2:M]~0191a[2.4:4:2:M]
```

```sh
cargo test --locked --bin astral-explorers bevel
cargo run --locked -- --capture target/fit.png bay --craft target/fit.craft
cargo run --locked -- --capture target/fit-orbit.png orbit Earth --craft target/fit.craft 1 --camera free 1.7
```

Change the middle tank's top diameter to 3.65 m and repeat. The upper
pair regains its bevels and the lower pair stays flush.

### Adjustable adapters and stage hardware

Run `python3 -B tools/catalogue_seams.py` to check the thirteen cylindrical
stage skins and two adapter skins exported with 48 sectors. The S-IC
interstage fits both tanks and the covered J-2 cluster. Each edge rolls
back to its original shape when the neighboring stage separates. Add `--write`
to regenerate their profiles. The SLA uses the separate, hand-authored
[LunarTaper metadata](LunarTaper/seams.toml).

A conical source uses different radii at its two ends. The innermost row
of each end's runs maps to the corresponding 12 cm collar plane. The wall
between the planes interpolates the two installed radii and takes its
normal from the fitted slope. A joined band uses full weights throughout
so the wall starts at the outside diameter. A free band retains the
original rolled profile, scaled to the collar. Reversing the taper changes
the slope while the lettering and cap normals keep their orientation.

For an orbital view of a reversed SLA between two fitted stages use

```text
KSP15 0 ~02F0a~02AAa[1.905:3.7:1.8:M]~019Aa[3.7:1.905:2:M]~0193a[1.905:1.905:2:M]
```

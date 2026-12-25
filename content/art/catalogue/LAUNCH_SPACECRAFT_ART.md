# Launch and spacecraft catalogue: decorative exterior concepts

**Coverage: 23/23 assigned record IDs** in the civilian game art roster at
combined base `a384447c`: ten launch catalogue part entries, six pack
entries, seven spacecraft catalogue entries.

These are original abstract **nonfunctional exterior sculptures** in
invented normalized visual proportions. The historic catalogue identifiers
serve only as display keys, not physical or technical reference geometry.
All surfaces are closed, with uninterrupted decorative end caps; there
are no operative assemblies, internal passages, technical construction,
mounting configurations or performance information. The shared colour
style is ivory and silver, graphite, and restrained ochre paint. The
artwork is staged independently of live game geometry and behavior.

| Batch | Records | Contact sheet |
|---|---:|---|
| Launch props 01–05 | 5 | [Preview](launch_spacecraft_launch-1.png) |
| Launch props 06–10 | 5 | [Preview](launch_spacecraft_launch-2.png) |
| Pack display references | 6 | [Preview](launch_spacecraft_packs.png) |
| Spacecraft props 11–14 | 4 | [Preview](launch_spacecraft_spacecraft-1.png) |
| Spacecraft props 15–17 | 3 | [Preview](launch_spacecraft_spacecraft-2.png) |

Seventeen independent original AEM1 meshes (590 vertices and 960
triangles each), seventeen unique opaque 512 × 512 RGBA8 albedos, and a
neutral two-view preview per part are produced. Each asset has an
`art.json` description. The two symmetrical decorative column motifs
also carry optional sparse `seams.json` artwork metadata for the
[standalone visual morph](../SEAM_MORPH.md). No alternate mesh is stored.

The six pack records have an art-only reference to one original motif and
a preview of two separate views; they contain no copied mesh/texture or
installed arrangement. The motif choice is an artistic reference, not
a factual association, actual cluster count or placement.

## Reproduce

From the repository root (Python, NumPy and Pillow; game binaries not
required):

```sh
python -B content/art/catalogue/generate_launch_spacecraft_art.py all
```

The group generator supports the five batch names in the table
(`launch-1`, `launch-2`, `packs`, `spacecraft-1`, `spacecraft-2`).
Only the record identifier is used for grouping/naming; geometry and
paint choices are invented inside the generator, not drawn from
catalogue engineering fields. Preview images are independently generated
from the emitted AEM bytes and original albedo in software; a preview
does not constitute native GPU qualification.

[Coverage index and exact SHA-256 hashes](launch_spacecraft_coverage.json)
lists every record and every asset file needed for the art route.
The final audit matched the 23 distinct IDs from the source roster
exactly, verified every listed SHA, and confirmed seventeen unique
meshes, seventeen unique texture pages, and no mesh/page duplication
in the six reference-only records. The complete five-batch rerun
left the tracked outputs byte-identical.

## Neutral format and loader verification

The generator decodes each AEM1 and checks exact binary shape,
finite smooth unit normals, bounded normalized artwork, positive
winding/nondegenerate triangles, index ranges, UV and opaque page
format. The actual existing AEM1 load and CPU thumbnail code is
also tested directly, without starting an application/session or
changing stock metadata:

```sh
mkdir -p target/catalogue-art
rustc --edition 2024 -O content/art/catalogue/check_launch_spacecraft_art.rs \
  -o target/catalogue-art/check-loader
target/catalogue-art/check-loader content/art/catalogue/0[1-9]-*/model.aem \
  content/art/catalogue/1[0-7]-*/model.aem
```

All 17 passed on Rust 1.95: exact page, visual center, normal and
material flags, index validity, unchanged cache revision, and a
nonempty transparent-background CPU thumbnail with clean corners.
See the [loader receipt](launch_spacecraft_loader.log).
The six pack references resolve to their declared art JSON and do
not duplicate AEM1/RGBA8. For the optional column seam metadata,
all four flag combinations through the shared Rust morph preserved
the source bytes for free/free, inactive vertex records, Y,
UV/layer and index bytes.

No native app or live craft view was changed or claimed. Runtime
art routing must remain isolated from stock functional geometry as
documented in the [routing plan](../ROUTING_PLAN.md). No manifest,
physics, attachment, selection or control changes in these commits.

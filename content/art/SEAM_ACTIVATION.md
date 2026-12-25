# Decorative seam activation (30-P1)

![Cropped actual neutral editor captures; matching joins straighten, mismatch and gap stay rounded](seam-activation-evidence/neutral-editor-crops.png)

The first-batch [standalone art morph](SEAM_MORPH.md) now has an
in-game decorative draw route. One authored AEM1 source and its small
`seams.json` metadata remain immutable. The Rust utility and desktop
share the same position/normal math. An optional visual sidecar row
selects the feature; it is **off by default**, independent of
`Spec.model`:

```toml
[[parts]]
code = 640
assembly = true
seams = true
model = "catalogue/18-electron/model.aem"
```

Three neutral civilian art entries opt in: two decorative column
housings and an existing passenger-cabin exterior. These are appearance
decisions only; no physical or functional stock property has been edited.
The single art source of each column has newly authored sparse runs at
its two exterior bevel rings, including matching cap-perimeter
duplicates. The cabin reuses its existing metadata. Other assets retain
their original artwork even when they have metadata for detached art
experiments. The bundle recipe includes the optional metadata file.

## Retained rendering boundary

The existing rigid-art renderer retains its procedural primary model
and exact original selection triangles. Strut geometry is generated
before cosmetic substitutions. The seam matcher only registers
**actually appended** decorative draw spans, after the existing art
availability/budget and rigid neutral eligibility gates; it never
sees the functional graph, mount connectivity or contact state.
Its end descriptors are the visual plane centers, outward axes and
radii from the same fitted cosmetic transform used to produce those
draw vertices. A mutually unique, facing, coincident visual circle
with matching radius sets its two facing flags; ambiguous, offset,
mismatched or separated endpoints leave their rounded source
appearance. The two ends are independent, including a middle piece
with both flags. For mathematically exact polygon rims, the aligned
compatible tessellation condition in the [prototype](SEAM_MORPH.md)
still applies.

Metadata is loaded and checked along with the cached artwork, not per
callback. It must be a bounded regular sibling JSON file with valid
version, disjoint sparse ranges, finite weights, centered circular
authoring, an actual full-weight outer rim on each plane and no
expansion beyond the cosmetic fit envelope. Optional desktop
`serde_json` 1.0.157 is locked in Cargo; the frozen offline
[headless dependency tree](seam-activation-evidence/headless-deps.log)
excludes it. Missing/invalid metadata uses the normal fitted art;
missing/invalid art retains the previous procedural renderer.

After all draw spans are appended, the matcher sorts visual endpoints
by quantized spatial cell; only cells intersecting the small visual
tolerance are examined, at most eight lookups per endpoint. Candidate
checks per cell are bounded; over-crowded/ambiguous cells conservatively
remain rounded. A match is mutual, not based on insertion order.
Reusable endpoint/span scratch retains capacity across dirty builds.
Only the flagged sparse runs in the art-owned **appended draw vertices**
are updated from the authored rest values, with appropriate fit and
normal transform. No indices, Y, UV/material, procedural vertices,
selection triangle list, attachment geometry, or simulation values are
mutated. The unchanged retained-model fast path performs no added
seam work. A separation restores the authored round-over by rebuilding
the visual span; there is no second saved mesh or cumulative morph.

This is integrated into the existing shared neutral rigid active-hull
render path. The detached/damaged/moving hardware and cockpit fallback
is unchanged. The actual editor route is validated below; live flight
runtime, physical hardware/display and Windows/MSVC were **not** tested.
No vehicle simulation, flight, propulsion, control, trajectory or
functional attachment tests were run.

## Reproduce and verification

Exact base `4e660edc`. Rust 1.95 release profile, LTO disabled,
eight codegen units, one build job, reused Cargo target. The following
focused desktop tests passed (not the full gameplay suite):

```sh
cargo test --release --frozen --bin astral-explorers visual_seams -- --test-threads=1
cargo test --release --frozen --bin astral-explorers assembly_stock_art_shares_and_reuses_texture_array
cargo test --release --frozen --bin astral-explorers sidecar
```

See [three seam tests](seam-activation-evidence/desktop-tests.log),
[texture array test](seam-activation-evidence/array-test.log) and
[four sidecar tests](seam-activation-evidence/sidecar-tests.log).
The real retained neutral model test uses decorative columns and the
passenger cabin, checks both independent flags and restoration, exact
original procedural vertex prefix and hardware triangle indices, exact
texture array bytes/revision on separation, no retained-model revision
change on repeat, and a no-opt-in art fallback. The two neutral matcher
tests also check mismatching radius, gap, offset, ambiguous endpoint
sets and bounded comparisons for a long/crowded artificial column.
All four previously existing standalone raw AEM morph tests pass after
sharing the math; no additional stored mesh.

### Neutral matcher cost and allocations

```sh
rustc --edition 2024 -O tools/bench_visual_seams.rs -o target/art-seam/bench-matcher
target/art-seam/bench-matcher
```

Three pinned CPU6 runs in the available Linux environment, with warmed
scratch, alternating neutral matching/gapped visual rebuilds, included
registration, comparison and flag result checks. The benchmark's global
allocator counter measures **zero allocations and zero allocated bytes**
in every warmed measured block. Initialization/growth is not timed as
steady-state. [Raw receipt](seam-activation-evidence/matcher-bench.log):

| Decorative spans | Rebuilds per round | p50 range | p95 range |
|---:|---:|---:|---:|
| 2 | 300 | 0.39–0.76 µs | 0.40–0.78 µs |
| 16 | 300 | 5.00–9.34 µs | 6.62–11.44 µs |
| 128 | 300 | 61.5–70.8 µs | 100.9–190.6 µs |
| 1024 | 60 | 879–967 µs | 1072–3459 µs |

The large tails are variable; these are matching scratch CPU
measurements, **not** end-to-end FPS or a performance improvement claim.
The actual ordinary renderer only recomputes this on visual model
changes, not on a fixed retained view.

### Real neutral editor

Build the desktop binary and in a clean Linux Vulkan/SDL environment:

```sh
python tools/test_visual_seam_route.py target/release/astral-explorers \
  --out target/art-seam/native
```

Actual integrated CLI SHA-256
`9e9f87f6673e4d631a3178a00b68d4f7e77b3a5f005b34acd66198f5ae24249a`.
Software Vulkan llvmpipe, verified SDL 3.4.22, offscreen, 1× MSAA,
Khronos validation enabled. The runner uses real
`--capture ... bay --craft ...` with neutral decorative stock codes
only and temporary stock-content roots with byte-identical part
manifests and linked authored art. On/off only changes the visual
sidecar opt-in and optional metadata. Actual results
([gate](seam-activation-evidence/native-gate.log),
[native messages](seam-activation-evidence/native-messages.log),
[exact hashes](seam-activation-evidence/native-hashes.log)):

- Three-color chain: only the cosmetic vertex positions/normals of the
  three decorative slots change when their two matching joins flatten;
  every other KFR batch is byte-identical and the rendered PNG changes.
  The [above montage](seam-activation-evidence/neutral-editor-crops.png)
  is enlarged/cropped from the actual editor, with the two matched
  controls at identical crop scale.
- Different visual diameter (neutral cabin), visible gap (editor-only
  placed pose) and single exposed piece: complete on/off KFR and PNG
  are byte-identical.
- Missing/invalid metadata: complete rounded-art KFR and PNG byte-exact.
  Absent/missing art: complete original procedural fallback KFR and PNG
  byte-exact.
- Actual native replay of the matched cosmetic KFR returns its exact
  captured PNG. Each capture/replay reports three exact repeated raw
  frames and no Vulkan validation messages. An initial replay runner
  mistakenly retained the capture-repeat environment variable;
  removing it in the runner resolved that CLI repetition guard,
  without a runtime change.

All full raw captures are local ignored outputs; duplicate byte-exact
paths were retained as hardlinks to conserve disk. No physical GPU,
physical window or live flight qualification is claimed.

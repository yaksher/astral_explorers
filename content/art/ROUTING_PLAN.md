# Stock decorative art: visibility-only routing decision

The first art batch is staged, not activated. The AEM1 export and original
RGBA8 pages use the existing neutral asset format and artwork is fitted
to the fictional game render envelope. Do not add these paths to the
existing stock `model` property.

## Why the existing model property is not an art-only route

- `src/craft/catalog/load.rs::resolve_models` can resolve existing stock
  `model` paths, but that field is also consumed by nonvisual stock
  policy. For example, `src/craft/catalog/wall.rs::prepare_wall` only
  supplies a procedural stock wall when `model` is empty;
  `src/craft/catalog.rs::can_tear` also distinguishes an existing
  stock representation from an external model. Keep those semantics
  unchanged. The stock manifest's textual CRC is also part of
  catalogue identity.
- On the display side `src/spatial.rs` currently shares the built
  assembly vertex/index arrays between rendering, mesh selection
  (`surface_hit`) and strut attachment (the `append_strut` input
  range). Merely substituting an imported decorative model in
  `vehicle::build` would change this shared geometry.
- The civilian preview gate in `src/part_preview.rs::civilian` is
  intentional. Do not bypass it to make any excluded part animate.

Therefore a simple stock TOML `model = "art/…/model.aem"` patch is
not certified appearance-only, even if the artwork fits the envelope
and no physical property is explicitly edited.

## Small initial integration (proposal, not applied)

Introduce an optional renderer-only art path, empty by default. A
separate stock-art manifest (e.g. `content/art/visuals.toml`, mapping
stock names to relative art paths) is preferable to changing the
serialized stock specification: only the desktop artwork loader reads
it and headless/catalogue identity stays unchanged. Resolve paths
relative to the selected stock content root, including app resources,
never relative to the launch working directory. Check file type,
relative path traversal and symlink containment; use the existing
bounded AEM1/RGBA8 decoder and fail back to stock art when missing or
malformed. Keep existing local imported models unchanged.

First, keep the route confined to detached artwork:

- `thumbnails.rs::load`: prefer a valid stock art path for an eligible
  part; use the existing AEM1 thumbnail renderer and premultiplication,
  otherwise retain the previous static/fallback behavior.
- `part_preview.rs::Preview::new`: after the **unchanged** civilian
  eligibility guard, prepare and append that optional model into the
  separately owned preview mesh; if it fails return to the old
  procedural neutral mesh. Reuse the existing index/texture bounds,
  framing, phase history and preview memory budget. Do not change
  the assembled-vehicle builder.
- `model.rs::icon` and the purely visual icon sizing/cache gates in
  `editor/catalogue.rs` and `editor/stages.rs`: permit the artwork
  thumbnail stream without changing any selection, placement,
  settings or stage semantics. Ensure the stage-vector cache does
  not reuse a stale vector icon when artwork is selected.
- `Makefile app`: copy runtime manifest, AEM1 and RGBA8 files into
  `Contents/Resources/art` alongside `parts.toml`. Copy only the
  selected runtime files, not author scripts or concept previews;
  retain normal stock resources. For non-bundle distribution keep
  `content/art` beside `content/parts.toml`. No new dependency,
  archive download or shader changes.

An alternate implementation may add a default-empty
`visual_model` field and a dedicated appearance-only resolver, but
must not feed that field into the existing `model` checks or
catalogue identity accidentally. The sidecar keeps the separation
explicit.

## Live assembled-body artwork (separate subsequent decision)

Do not replace the shared stock geometry with the art by globally
changing `spec.model` or the existing mesh-build predicate. If the
user wants artwork in the assembled view, introduce a separately
owned visual draw range/mesh while retaining the exact current
stock selection and attachment geometry. Validate resource
invalidation, slot identity, old procedural fallback, preview cache
budget and retained draw ownership before enabling anything. This
requires a broader neutral editor/renderer verification than the
current asset-only batch, so no live body route is included here.

## Acceptance checks before any route is enabled

1. The current first-batch AEM1 files decode with the real existing
   generic decoder, correct texture flags, visual center and
   thumbnail readback. See each asset's generation and validation
   receipt; [DockingRing's receipt](DockingRing/README.md) includes
   an actual source-linked loader test. No live game test is claimed.
2. For an eligible neutral decorative asset, verify real catalogue
   capture and distinct yaw preview phases, same viewport scale,
   stable nonclipped silhouette and expected texture bytes; exercise
   cache re-entry and bounded memory. Verify a noneligible preview
   stays excluded and the guard is bit-identical.
3. Missing/malformed/oversize art, escaping paths and unnamed assets
   fall back to the same procedural artwork. With no manifest
   installed, neutral stock editor KFR/PNG output is byte-identical.
   Existing imported-model thumbnail behavior remains unchanged.
4. Neutral stock catalog identity, metadata and mounting/selection
   results must be unchanged with or without the staged artwork.
   Do not change functional fields or perform flight/control tests
   for this artwork gate. For any future assembled-body route,
   neutral editor selection and attachment probes must still use
   unchanged stock geometry.
5. Check packaged app content paths and a neutral editor launch,
   plus equivalent available Linux/Windows builds. Record platform
   gaps rather than asserting unavailable native qualification.

This is a routing recommendation, not a tested implementation diff.
Full renderer/preview integration is deferred until the shared
asset review and a suitable neutral verification lane. The current
asset patch remains standalone and safe to review independently.

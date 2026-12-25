# Neutral empty map sky qualification (not enabled)

Base `4e660edcfc1531e5226d099940eec57502ec855e`. Source-only scenic camera
sampling and actual Vulkan shader qualification; no Game, physical trajectory
advance, navigation, dynamics, terrain authority or host modification. Keep
`scenes.rs` and `guard.py` as diagnostic source, not production API. The
raw scene blobs and generated shader binaries are recorded by SHA-256 in
`sha256.txt` and retained in the qualification evidence, not duplicated in
this source-only directory.

## Reproducible qualification

From a disposable directory stage original `src/landscape.rs` and `src/trees.rs`
from the base in `src/`, then append this diagnostic-only wrapper to the copy:

```rust
pub fn neutral_sky_probe(eyes: [Vec3; BODIES], view: &View) -> Sky { Sky::new(&eyes, view) }
```

Compile the retained `scenes.rs` against the same exact baseline-source
library rlib with `rustc --edition 2024 -Copt-level=3 -Ccodegen-units=1
-Clto=off --extern astral_explorers=PATH_TO_RLIB -L dependency=RELEASE_DEPS`
plus native link-search paths if using the desktop library. `./scenes >
scenes.bin`, then `python3 -B guard.py` and `python3 -B boundary_checks.py`.
Scene records are 4 bytes (focus ID, nonzero visual atmosphere flag, zoom,
pad) followed by the original 92 little-endian f32 scene words. Positive
and control fixture records are a u32 eligibility flag followed by the
same Scene words. The actual body-position snapshot is taken once at epoch
zero solely for the static celestial display, never advanced. Sample set:
26 focus bodies, 12 yaws, four pitches, three zooms, two pivots. The guard
hit rate is a proxy for scenic camera coverage, not a measured user event
frequency. Every successive synthetic scene also differs in the current
broad sky-cache key excluding word 7.

Run `python3 -B build_shaders.py PATH_TO_BASE_REPO` (normal production
shader translator), then compile `empty_probe.c` with `cc -O2 -std=c11
-Wall -Wextra -I$ASTRAL_DEPS_ROOT/include empty_probe.c
-L$ASTRAL_DEPS_LIBDIR -Wl,-rpath,$ASTRAL_DEPS_LIBDIR -lSDL3 -o empty-probe`.
Use SDL offscreen Vulkan, available llvmpipe ICD, Vulkan validation layer
and `LP_NUM_THREADS=1`; select writable `XDG_CACHE_HOME`. Run `./empty-probe`
in the staged directory. The two optional compiler warnings in the actual
C prototype concern cleanup-line indentation only, not shader logic. Exact
source of the actual run preserved. There was no renderer/input event or
performance timing; shader readback is an independent qualification.

The four input textures are tiny zero-initialized sampler placeholders; guard
positive shader returns happen before any input sample. Actual Earth control
produces nondefault output even with those placeholders. Positive scenes
all dispatched the production `skyView` at 720×450 and 1×1 with RGBA32F
outputs (matching current Vulkan field format), all readback default bits.
The test-only `emptySamples` entry reuses production `sampleSky`,
`sampleSurface`, `sampleHaze` and `skyFilter` to compare full/1×1 textures
at 256 inside/outside normalized UVs. All sample vectors are bit-identical.

## Guard proof and numerical scope

Chart only; all screen/lens/center/radius/depth words finite; screen dims
64..8192, pivot within page, focal 32..32768, center abs component <=1e18
m, radius 1000..1e12 m, visual depth 0..1e12 m, nonnegative integer key
<=32767 with recognized low-seven-bit style <=19. Use actual shader depth
70,000 m when low-seven-bit style == Earth, otherwise Scene word 29. Set
`R=radius+depth`, `C=(s35,s36,s37)` in metres and `M=|Cx|+|Cy|+|Cz|`.
These limits keep the shader's kilometre-scale squared intermediates finite;
any unsupported or ambiguous data falls back, not a claim of general culling.

Actual chart ray is `normalize(q)` for `q=(px-cx,cy-py,focal)`. Form five
unit half-space normals for `z >= 0` plus the four chart sides; enlarge
screen bounds by 4 whole logical pixels in each direction before constructing
side planes. Within the stated bounds the actual f32 texel-center arithmetic
is enclosed by the padded rectangle; all ideal unit directions `u=q/|q|`
lie inside these half-spaces, so `n·u >= 0` for each plane normal `n`.

If one plane has `n·C < -D` for `D > 16R + 0.01M`, decompose
`C=t*u+p`, `t=u·C`, `p` perpendicular to `u`. For `t >= 0`,
`n·p = n·C - t(n·u) < -D`, hence `|p| > D`. If `t < 0`,
`D < |t| + |p|` so either positive origin `-t > D/2`, or `|p| > D/2`.
Thus every ideal ray has either origin or perpendicular impact distance
exceeding `8R + 0.005M`. This does **not** require ray-trajectory integration
or the physics model.

The shader works in km; dividing by 1000 keeps the strict margins. For
ordinary bounded f32 operations, the following conservative error budget
suffices: `||normalize(q)-u|| <= 0.001` and center-scale / cross / dot roundoff
well within `0.001M` in corresponding units. The bilinear cross expression
`r×(eye×r)` has error from normalization at most
`(2*0.001 + 0.001²)*M`, and the origin dot at most `0.001*M`; including
rounding gives total <`0.004*M` as a conservative working envelope. (The
normalization error limit is deliberately much weaker than usual float
precision but is still a backend assumption, not experimentally certified
for every GPU/compiler. The test passed on software Vulkan only.) After
this error budget the shader's positive origin or impact distance is still
well above the slightly rounded outer radius. If positive origin exceeds
outer radius, `start=max(origin,-extent)` exceeds `end<=extent<=R`;
when perpendicular impact exceeds outer radius, `extent=0`, `start>=0`,
`end<=0`, so both branches take `path.start>=path.end` and write the three
exact constants. The same proof applies at 1×1 and normal map field sizes.
Large slack also separates from horizon interpolation; even a mixed horizon
fraction does not change the early return. Guard equality and invalid input
fall back. `boundary_checks.py` rejects 23 invalid inputs and tests strict
equality, inside/visible sphere, Earth depth override and lateral positive.

This is a geometric proof plus an explicit numerical assumption and one
backend's exact oracle, not a universal guarantee about every relaxed-math
shader backend. Any integration should retain conservative fallback for
unqualified backends or prove their normalization/roundoff envelope and run
identical actual shader/oracle checks before enabling. No host integration.

## Bounded implementation plan (not applied)

1. Keep `Scene` and artistic selection unchanged. Add one pure C shared
   guard over the existing validated scene words, computing in double,
   inclusive normal-input bounds and strict separation. Default false for
   non-chart, unknown, nonfinite, invalid, boundary, or uncertified-backend
   scenes. Disable when the existing force-sky/replay or dynamic shader
   development override is active. No new simulation/packet fields.
2. Renderer-local, immutable three texture set at 1×1, same formats as
   current full sky/surface/cloud fields. Create and populate from the
   original shader's inside-sphere constant path or exact known format
   bytes during an existing successful startup initialization command.
   No per-frame payload allocation, no asynchronous initialization race:
   mark usable only after successful known-completed init. Partial failure
   releases new textures and uses unchanged full sky rather than failing
   an otherwise usable renderer. Metal resource format/lifetime and hot
   shader reload require separate validation; initially keep fallback
   active there unless independently qualified. Do not re-use an unfinished
   or destroyed field; never expose writable fields across different renderers.
3. Per-frame selected field references are local (neutral immutable or
   original full), **not** overwritten persistent full-texture/cache state.
   Do not update `last_sky_scene`, `_skyWriter`, dimensions or sky-valid
   stamps on neutral frames. Preserve original cache on return to ordinary
   sky. A resize while neutral must not allocate an unused full field; on
   next nonempty frame the original size-change invalidation runs. Always
   bind the selected set to terrain, trees, sprite and background consumers.
   Explicitly free the neutral resources in renderer cleanup; if shader
   reload invalidates visual assumptions, disable until requalified and
   preserve existing renderer resource ownership rules.
4. Independent native acceptance before activation: exact full/constant
   field and sample oracle for matching formats on every enabled backend;
   full current CLI neutral static globe captures with guard-positive and
   guard-negative scenes (same KFR/PNG bytes); repeated empty/nonempty
   alternation, warm pause, off-center camera, resize, cancellation/error
   fallback, 1×/4×, forced-sky/replay and dev-shader behavior; validation
   layers plus real Metal/hardware checks where available. Measure actual
   repeated changing neutral map scene dispatch/submit CPU and wall/driver
   overhead with equal packets; no physical simulation. Record how many
   full fields/dispatches skipped versus fallback. Do not equate bytes
   avoided with end-to-end GPU/FPS or power improvements. The structural
   field payload at 1440×900 is 15,552,000 B (Vulkan RGBA32F×3) or
   4,212,000 B (Metal's 8+4+1-byte formats), compared to 48 or 13 B for
   three 1×1 texels; actual object overhead/driver reuse and timing require
   measurement. No lifetime/cache integration or timing verified here.

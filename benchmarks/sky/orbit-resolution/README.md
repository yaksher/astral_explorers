# Orbital sky reconstruction

`51-orbit-resolution` on the published `0d54a4b1` game. All isolated checks use
its cloud and scenery shaders. The final joint check substitutes the
`51-orbit-cloud` round shader (SHA-256 prefix `77efe1fe`) separately.

## What changed

Both hosts still use the smaller of half scale and a 1,152-texel long edge.
At 1440 × 900 the three fields are 720 × 450. At 3456 × 2234 they are
1152 × 745. Linear reconstruction placed the strongest changes on
alternating pixels or every third pixel, respectively.

For Balanced and High Earth views, the compute shader concentrates rays
near the flight camera's projected local down or the map's optical center.
It maps the four view boundaries to themselves. On each axis the monotone
mapping is proportional to the tangent of half the angle, with a bounded
focal length. The inverse gives the logical pixel to march for each sky
texel. The nominal ray cone stays fixed to avoid sharpening away the volume
filter. The fragment pass takes two bilinear samples at opposite offsets of
0.24 texel on both axes. Column mass, radiance and transmission share the
same offsets and projection. Reflections use the projected center. Stars,
terrain geometry and the analytic limb still use the original camera rays.

The effect fades in from 70 to 150 km and out from two to five Earth
radii of camera height. Flight requires Earth as the primary and active
atmosphere. Off, Fast, ground, proving ground and other worlds retain
the original sample counts. The cache already requires the exact scene
for active Earth clouds. No new history, bindings, sizes, setting changes,
adaptive retry, host code or simulation input.

## Matched evidence

[Observed replay checks](observed.txt) give the original, increased-resolution
trial and selected projection errors against a full-resolution Metal march
with the original cone width. Values are RMS differences in 8-bit luma
using Pillow L. This reference isolates sampling density from the shader's
volume filtering. The analytic background limb still reads the actual
height of the sky texture. This is a diagnostic reference, not ground truth.

| Balanced view | Native crop RMS, original → selected | Edge RMS | Tracked RMS, original → selected | Tracked RMS, MoltenVK selected |
|---|---:|---:|---:|---:|
| 180 km | 12.17 → 10.75 | 16.33 → 17.37 | 7.90 → 5.52 | 5.50 |
| 180 km panel | 9.58 → 8.70 | 11.21 → 10.73 | 5.50 → 3.92 | 3.89 |
| Globe | 3.30 → 2.79 | 7.60 → 7.81 | 1.34 → 1.05 | 1.03 |
| Globe panel | 8.08 → 6.90 | 8.17 → 7.90 | 5.97 → 3.24 | 3.24 |

The [grid study](../orbit-grid/) measures 64 × 64 Hann-windowed patches,
including oblique lines. On the 180 km panel, normalized horizontal and
vertical curvature peaks fell from .921/.607 to .258/.267 on Metal and
.258/.266 on MoltenVK. The fixed-cone reference gave .256/.243. Globe panel
peaks fell from .877/.500 to .231/.208 on both backends. Ordinary globe
curvature peaks rose from .156/.164 to .211/.219, near the reference
.237/.228. The regular rows are much less visible on panel. The lens alone
leaves horizontal filaments on grazing views. With the separate round shader
the strong horizontal bars recede, while small isolated clouds soften.
Joint tracked RMS in table order was 2.20, 2.04, 1.22 and 2.05 on Metal.

The mapping trades peripheral acuity for central detail. Across the outer
8.75% on each side the 180 km panel error rises 3.23 → 3.97, raising whole
frame RMS 5.27 → 5.42. Whole-frame RMS also rises slightly on ordinary globe,
623 km and High panel. The level horizon whole-frame error falls 10.36 → 9.30.
A diagonal pair has directional smoothing. Static grid scores alone miss
motion, angle dependence and the reduced sampling near the edges.

**Disabled paths.** Fourteen unchanged-path controls showed no systematic
shift. Across them the largest absolute per-channel mean difference was
0.000203 on a 0–255 scale. Off, pad and below-cloud differences peaked
at 1 level. Glide and Fast globe panel peaked at 3. Fast orbit had 25 of
1,296,000 pixels above 3, peak 7. Fast orbit panel had 178 of 7,720,704
above 3, peak 15. RGB RMS stayed below .088 across these fixtures. In
five ablations (orbit Off and Fast, pad, glide, globe panel Off), replacing
only the compute shader reproduced the drift. With stock compute, the new
fragment reads matched stock exactly. This is consistent with floating-point
rounding in generated compute code. The GPU projection check verifies exact
bypass coordinates within 1e-6 normalized units when disabled. The local
RGB limits in check.py describe these observations, not a performance or
image-quality qualification.

## Cost and rejected alternatives

* No extra field texels or allocations. Metal uses 13 logical bytes per
  texel across the three fields, Vulkan 48, excluding padding and cycling.
  The two-tap filter adds one bilinear read per field used by an affected
  backdrop or surface fragment, two extra reads per such fragment.
  Projection arithmetic and the number of rays actually hitting cloud
  banks can change. No timing, throughput or power claim.
* The offline host trial increased Balanced dimensions 12.5% (810 × 507,
  1296 × 838) or High 25% (900 × 563, 1440 × 931) for a footprint interval
  in low Earth orbit. Balanced cost about 27% more texels and moved the
  visible frequency. The dominant periods were 2.286 and 2.667 pixels.
  It did not help the globe because the trial excluded distant maps.
* Full resolution costs 4× and about 9× the sky texels. Using the narrower
  full-resolution ray cone introduced aliasing on distant weather. Globe
  panel edge RMS was 41.27 versus 13.64 with the stock cone.
* A tilted single read reduced axis-aligned lines while leaving strong
  slanted energy. On the intermediate v16 cloud field the tilted read gave
  .554/.612 at 180 km panel, the two reads gave .273/.226, and a five-read
  cubic approximation gave .318/.267. The cubic retained sharper isolated
  edges, with tracked globe RMS 1.52 versus 1.22 for the pair. The selected
  projection has no tilt. Fast keeps its original cost and residual grid.

## Reproduction

Use the [shared Cargo target](../../../AGENTS.md#share-cargo-build-artifacts)
and pin each executable under a separate task folder before unlocking.
Record the stock packets using the grid study's `frames.py` with the original
binary. In a separate disposable source checkout of `0d54a4b1`, copy this
benchmark directory, then run `git apply benchmarks/sky/orbit-resolution/host.patch`.
Build and pin the ordinary Metal `--profile play` executable there as
`$probe`. The host patch and [probe header](probe.h) are diagnostics only.
The patch also covers the Vulkan extent trial. Fixed footprint substitution
is specific to the Metal replay entry point.

From the candidate checkout set `base` to the absolute stock packet
directory, `out` to a fresh absolute evidence directory, and `metal` and
`vk` to the pinned candidate Metal and MoltenVK executables. Use the
original cloud and scenery files for this isolated comparison. The
recorded Metal run used the native replay loader with the candidate's
concatenated source (SHA-256 prefix `34863ecd`). The Vulkan pin used
`--profile play --features vulkan` (`e9ddb323`). Python 3.13, NumPy and
Pillow were used for comparisons.

```sh
set -eu
b=benchmarks/sky/orbit-resolution
g=benchmarks/sky/orbit-grid
mkdir -p "$out/home" "$out/tmp" "$out/controls"
export HOME="$out/home" XDG_DATA_HOME="$out/home" TMPDIR="$out/tmp"
for k in orbit orbit-panel globe globe-panel free high-orbit orbit-turn orbit-high orbit-panel-high; do
    case "$k" in *-panel*) rows=745 ;; *) rows=450 ;; esac
    for mode in stock trial full; do
        ASTRAL_SKY_PROBE=$mode "$probe" --replay-frame "$base/$k.kfr" "$out/controls/$k-$mode.png"
    done
    ASTRAL_SKY_PROBE=full ASTRAL_SKY_FOOTPRINT_ROWS=$rows "$probe" \
        --replay-frame "$base/$k.kfr" "$out/controls/$k-fixed.png"
done
python3.13 -B "$g/frames.py" "$metal" "$out/metal" --replay "$base"
python3.13 -B "$b/check.py" "$base" "$out/metal" "$out/controls"
python3.13 -B "$g/judge.py" "$base" "$out/metal" "$out/stats-metal"
export SDL_VIDEODRIVER=offscreen VK_DRIVER_FILES=/usr/local/share/vulkan/icd.d/MoltenVK_icd.json
mkdir "$out/vk"
for packet in "$base"/*.kfr; do
    name=$(basename "$packet" .kfr)
    "$vk" --replay-frame "$packet" "$out/vk/$name.png"
done
for name in orbit globe orbit-panel globe-panel; do
    "$vk" --replay-frame "$base/$name.kfr" "$out/vk/$name-repeat.png"
done
python3.13 -B "$g/judge.py" "$base" "$out/vk" "$out/stats-vk"
cc -Wall -Wextra -Werror -fobjc-arc -framework Foundation -framework Metal \
    "$b/projection.m" -o "$out/projection"
"$out/projection"
cc -std=c11 -O2 -Wall -Wextra -Werror -pedantic \
    benchmarks/sky/qualification/weather-cache/key_probe.c -o "$out/key-probe"
"$out/key-probe"
```

On M3 Max the 40 standard KFRs passed both adapters and four fresh-process
repeats per adapter matched byte for byte. The Metal test covered 403,520
coordinates in 64 scenes, including focus transitions, empty sky and remote
atmospheres. Worst round-trip error was 0.000824 panel pixels. The weather
cache check passed 131,072 key/preset pairs both ways. All 36 default
SPIR-V modules from `tools/vulkan_shaders.py` passed `spirv-val --target-env
vulkan1.1`. Independent Linux, Windows, iOS, sustained motion, presentation,
performance budgets and full T08 remain unverified.

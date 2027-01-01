# Earth cloud banks from orbit

`51-orbit-cloud` · Offscreen Metal, M3 Max, game source `0d54a4b1`.
The comparison uses **stock**, **this cloud shader alone**, then **the
same shader with the sky reconstruction from 51-orbit-resolution**.
Each row keeps the original pixels. From top to bottom the cameras show
the level horizon at 180 km, the diagonal view at 1440 × 900 and
3456 × 2234, a map looking straight down and a distant globe.

![Native crops of the level horizon, two orbital resolutions, the overhead map and the southern storm](banks.png)

## What changed

The stock low layer left short white steps along the limb. With just
the ice layer those steps disappeared. With just the low layer they
returned. A grazing ray projects a much longer footprint onto the
shell and travels further through it. The march now lets this long
axis influence mip selection and compensates for path length as gaps
become unresolved. The short cone stays in use close to the camera.

The 96³ noise texture is shared with other effects. Only the low deck
changes scale, from 124 to 231 km for the bank volume and from 15.5 to
26.4 km for its fine structure. Its broad coordinates bend around
the globe. Bending the fine coordinates the same way pulled the
overhead view into parallel diagonal streaks. With the same experimental
sky lens, removing that second bend took the twofold orientation
measure on the left ocean crop from 0.443 to 0.146. The smaller folds
still follow the bank shape and wind.

A narrower crown leaves a lit edge around a denser core. Balanced and
High now evaluate wind and weather at the actual sunward points, with
the same erosion as the view ray. A probe above or below the shell
returns before texture reads. In the worst case each in-shell probe
adds two or three weather cube samples and one erosion lookup. Fast
also resolves the fine texture on the view ray, with a local lighting
estimate. The march step limits, light probe counts (0, 1, 3), texture
dimensions, cache keys and quality settings are unchanged. No new
render pass, random per-pixel offset or history buffer was added.
No timings were collected.

## Metal checks

From the repository root on macOS, use a fresh output directory.

```sh
out="$PWD/dist/51-orbit-cloud/recheck"
mkdir -p "$out"
clang -O3 -Wall -Wextra -fobjc-arc -framework Foundation -framework Metal \
  benchmarks/sky/check.m -o "$out/check-sky"
"$out/check-sky" > "$out/first.log" && "$out/check-sky" > "$out/second.log"
cmp "$out/first.log" "$out/second.log"
```

The probe calls the production march before reconstruction. It holds
weather fixed at 6,144 equal-area directions. At 180 km the new nadir
check reverses the Sun at 30° elevation and compares direct light per
unit opacity on columns at least 85% opaque. The grazing check aims
at a fivefold projected footprint at 2 km altitude. It compares centre
transmission to the mean at ±0.00125 radians, half of a sky texel in
this fixture. The new limits require RMS below 0.10 and transmission
deviation above 0.30. The stock measurements were taken before
tightening this new RMS assertion. All previous limits remain intact.

| Low layer | Stock | Cloud shader |
|---|---:|---:|
| Mean dense span at 30% / 70% of local height, km | 7.36 / 6.24 | 14.63 / 9.76 |
| Occupied fraction at the two heights | .262 / .094 | .237 / .095 |
| Mean vertical opacity, resolved / far | .227 / .222 | .214 / .246 |
| Thick columns, direct light mean / deviation | .350 / .126 | .418 / .120 |
| Direct light RMS change under Sun reversal | .0646 | .0598 |
| Slant transmission mean / deviation | .701 / .441 | .765 / .394 |
| Slant half-texel RMS | .2125 | .0485 |

Individual banks and clearings move between the two weather fields.
The mean span is estimated from occupied distance and edge counts.
The Sun reversal RMS fell slightly, so the brighter crowns retain
directional variation without a measured increase in this statistic.

The final probe logs matched byte for byte. Maximum weather/ice edge
jump was .00294. Low-layer density changed by .00005 RMS in a frame
and .06715 after five minutes, with wrap error below .00001. The
2,304 ascent rays per preset gave transmission RMS .02935 / .01534 /
.01539 on Fast / Balanced / High against 50 m midpoints. RMS change
error was .00660 / .00338 / .00274. The 196 clear-air controls passed
at .0069 stops p95 and .0019 maximum transmission error.

## Separating shape from the reconstruction grid

The `51-orbit-grid` field probe compared six planet and formation
axes at levels 0 and 3. Relative to chords 16% shorter and longer,
the density mean-square difference ratios were .998–1.025 at 26.4 km,
.934–1.021 at 231 km and .984–1.060 at the former 124 km period.
The raw volume repeats. These chords did not find an equally strong
periodic trough in the displaced field.

The table gives the stronger first or second difference line per axis
in the 2–5 pixel band on each full crop. Tracked RMS uses an independent
reprojection onto a shell 2.2 km above Earth. The motion pairs advance
orbit by 1/30 s or rotate the map east by 0.04°. Values are in 8-bit
luminance codes. The last column uses the combined Metal source
`c19b8015`, with cloud file `77efe1fe`.

| Balanced | Stock | Clouds | Combined |
|---|---:|---:|---:|
| Orbit line x / y | .311 / .301 | .235 / .242 | .077 / .078 |
| Panel orbit line x / y | .971 / .644 | .938 / .576 | .090 / .054 |
| Globe line x / y | .153 / .154 | .249 / .247 | .064 / .093 |
| Panel globe line x / y | .929 / .533 | .955 / .562 | .058 / .048 |
| Orbit tracked RMS, ordinary / panel | 7.90 / 5.50 | 3.25 / 3.29 | 2.20 / 2.04 |
| Globe tracked RMS, ordinary / panel | 1.34 / 5.97 | 1.77 / 4.73 | 1.22 / 2.05 |
| Orbit contrast, ordinary / panel | 54.98 / 58.98 | 50.81 / 50.90 | 51.06 / 50.89 |
| Globe contrast, ordinary / panel | 43.90 / 45.08 | 44.37 / 45.59 | 44.50 / 45.60 |

The cloud shader alone retains the panel grid and worsens ordinary
globe tracking. Use the reconstruction change alongside it. Local
structure remains even in the combined result. Allowing tilted lines
in 64 × 64 patches, panel orbit peaks changed from .921 / .607 to
.260 / .234 and panel globe from .877 / .500 to .215 / .211.
The combined panel orbit edge RMS fell from 11.21 to 7.39 as banks
merged. Globe edge RMS rose from 8.17 to 8.98.

## Reproduction and limits

Use the `51-orbit-grid` capture tools in `benchmarks/sky/orbit-grid`
with three pinned desktop binaries. Set `stock` to the original game,
`cloud` to this change alone and `combined` to this change plus the
matching sky reconstruction. The run here used a private source
loader in the unmodified renderer to compare shaders on identical
KFR v25 packets. The loader is absent from the game change.

```sh
set -eu
grid=benchmarks/sky/orbit-grid
python3.13 -B "$grid/frames.py" "$stock" "$out/base"
python3.13 -B "$grid/frames.py" "$cloud" "$out/cloud" --replay "$out/base"
python3.13 -B "$grid/frames.py" "$combined" "$out/both" --replay "$out/base"
for arm in base cloud both; do
  python3.13 -B "$grid/judge.py" "$out/base" "$out/$arm" "$out/$arm-stats"
done
sh benchmarks/sky/orbit-cloud/sheet.sh "$out/base" "$out/cloud" "$out/both" "$out/banks.png"
for mode in linux macos; do
  CARGO_CFG_TARGET_OS="$mode" python3 -B tools/vulkan_shaders.py "$out/$mode"
  for module in "$out/$mode"/*.spv; do spirv-val "$module"; done
done
```

The 40 camera cases included both resolutions, all four cloud presets,
the pad, ascent, overhead and higher views, rotating across a cube edge,
and the level and diagonal limbs. The four fixed replay repeats matched.
All seven cloud-only Off views matched stock exactly. Additional checks
used `flight 43`, `flight 60`, `flight 76` and `map 0 ANGLE 120 2.25
--focus-body earth` at 114° and 245°. Both 36-module Vulkan layouts
translated and passed SPIR-V validation. Native Vulkan rendering, live
presentation, frame cost and full T08 qualification remain open.

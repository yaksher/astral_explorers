# Orbital cloud grids

`51-orbit-grid` · Independent Metal checks for tasks 04, 23, 30 and 51.
All measurements use the game's replay packets or the production cloud
bakes. No changes to the flight model, renderer or game options are needed
to run the two game binaries through the same cameras.

**The strong square grid tracks the resolution of the sky field.**
At 180 km the stock lines repeat every two screen pixels at 1440 × 900,
and about every three at 3456 × 2234. They survive High, change pitch when
only the sky dimensions change, and largely disappear with full-size
sampling at the *same* ray footprint. At grazing incidence, thin parallel
streaks remain even in that last control. Treat those separately.

![Left is stock and right is the full-resolution control with fixed footprint. Rows show orbital clouds, globe cloudlets and the level horizon.](controls.png)

Each row shows native pixels. The first two rows are 360 × 172 cuts from
`orbit-panel` and `globe-panel` starting at (2174, 686) and (1830, 694).
The last row is 360 × 70 from `free` at (530, 410), under the capsule.

## Run on another revision

Use the project root, Python 3.11 or newer with NumPy and Pillow, and a
fresh output directory. Set `STOCK` and `TRIAL` to pinned game executable
paths. The historical stock executable was the signed arm64 desktop build
from `23-explore-flight` at publication `0d54a4b1`, with SHA-256
`33014138f8b34b2375d29d21f8fb1f7fc45353266cc793e4f6feab37f02c79ed`.
The run used Apple M3 Max, macOS 27.2.1, NumPy 2.4.2 and Pillow 12.1.0.

```sh
s=benchmarks/sky/orbit-grid
d="$PWD/dist/51-orbit-grid/new"
mkdir -p "$d"
python3.13 -B "$s/test_judge.py"
python3.13 -B "$s/frames.py" "$STOCK" "$d/base"
python3.13 -B "$s/frames.py" "$STOCK" "$d/repeat" --replay "$d/base"
python3.13 -B "$s/judge.py" "$d/base" "$d/repeat" "$d/stock" --baseline "$d/base"
python3.13 -B "$s/frames.py" "$TRIAL" "$d/trial" --replay "$d/base"
python3.13 -B "$s/judge.py" "$d/base" "$d/trial" "$d/result" --baseline "$d/base"
```

Reuse an existing `base` with the last two commands. Compare
`inputs.csv` against [the packet and PNG hashes](stock/inputs.csv).
The packet column must agree across arms. For identical stock on this host
all 40 captured PNGs matched the replays byte for byte. Each full sweep
also checks four duplicate replays, the two primary Balanced views at both
resolutions. The recorder uses private temporary home, data and scratch
paths under the output directory. It validates packet v25, CRC, scene
class, dimensions and cloud preset. It doesn't alter terrain quality.

For a quick subset use `--only orbit orbit-panel globe globe-panel free
free-panel orbit-move orbit-move-panel globe-east globe-east-panel
globe-west` on both scripts. The judge permits missing duplicate PNGs
only on subsets. For other researchers' named replays, add e.g.
`--suffix=-fixed` to the judge. `--baseline` produces native pairs with
stock left or above, and `differences.csv` counts pixels by the maximum
absolute difference of the three RGB bytes, including UI. The saved
masks in [judge.py](judge.py) use physical pixels and exclusive right and
bottom edges. The labels include the following views.

| Packet name | What to inspect |
| --- | --- |
| orbit, globe | Earth orbit at 180 km, and map at two Earth radii from centre, azimuth 20°, tilt 70°. Both use Off, Fast, Balanced and High at both sizes. No quality suffix means Balanced. |
| free, orbit-turn | Level horizon at 180 km and another longitude 180 s later. `free-off-limb.png` shows the clear atmospheric rim. `horizon.csv` covers the thin rows at y = 410–479 and the diagonal limb in orbit. |
| nadir, regional | Map centred on the pad craft, looking straight down at the sunlit island and ocean. Camera heights 180,033 m and 900,033 m. The low view also has a panel packet. |
| high-orbit, cruise, far | Pull the flight camera out from the 180 km craft. The first camera is about 623 km above Earth. |
| seam, swirl | Rotate to the cube edge at 45° and to another storm system. Pan both ways across the edge. |
| below, glide, pad | Ascent below and above the lower deck, and the launch site. These are context checks outside orbit. |

[frames.py](frames.py) gives every scene argument. The map pans are
±0.04°. `orbit-move` requests 1/30 s, but the preview advances to 7/60 s
as measured from the packet phase. Use the same packets across all arms.

## Distinguish reconstruction from alignment

Use display luma (Pillow L, scale 0–255). These diagnostics describe
visible structure after compositing. They do not measure radiance error
in stops. Compare the native crops with the numbers.

* `peak_x1` measures the strongest Fourier line of the column means of
  squared first differences along x. Subtract their mean before the FFT
  and divide the line amplitude by total difference energy. `x2` uses
  squared second differences, especially sensitive to interpolation
  knots. Repeat for y. Search 2–5 pixels with an 8192-point transform.
  `period` reports the winning pitch, including aliases. Take the larger
  of 1 and 2 per axis in the table below.
* `local` scans 64-pixel Hann windows every 16 pixels along that profile.
  A varying pitch can hide a grid in the whole-crop average. A tilted
  grid can even hide from these strips. `patch` searches 64 × 64 Hann
  windows every 32 pixels in two dimensions, within 45° of the derivative
  axis from 0.2 cycles/pixel to the square Nyquist boundary. Both divide
  summed peak amplitudes by summed windowed energy. `tilt` is the
  amplitude-weighted absolute angle of those peaks from the axis.
  Patch maxima have a substantial natural floor. Compare like masks and
  derivative orders against the full-resolution reference.
* `m2` and `m4` are the normalized magnitudes of the second and fourth
  angular moments of the tapered image power at 0.08–0.24 cycles/pixel.
  A long ridge affects both. `ridge_deg` is its inferred direction,
  clockwise from horizontal, modulo 180°. A weak moment has no stable
  direction. Perspective, ocean waves and natural bands contribute.
* `contrast` is standard deviation. `edge` is the square root of summed
  x and y mean-square first differences. Loss of either can hide a grid.
  Track both and inspect thin banks at full size.

| Balanced camera | Stock x / y | Fixed footprint x / y | Combined x / y | Edge RMS, stock → combined |
| --- | --- | --- | --- | --- |
| orbit | .311 / .301 | .040 / .046 | .077 / .078 | 16.33 → 12.23 |
| orbit-panel | .971 / .644 | .019 / .017 | .090 / .054 | 11.21 → 7.39 |
| globe | .153 / .154 | .037 / .026 | .064 / .093 | 7.60 → 9.06 |
| globe-panel | .929 / .533 | .018 / .021 | .058 / .048 | 8.17 → 8.98 |

See [stock](stock/screen.csv), [fixed](fixed/screen.csv) and
[combined](combined/screen.csv). The separate `51-orbit-resolution`
experiment in `benchmarks/sky/orbit-resolution/` supplied the matched
Metal controls. It renders one sky sample per output
pixel with the nominal cone still based on 450 or 745 rows. This costs
four or roughly nine times as many sky pixels. It isolates sampling
effects but is not a quality target. Changing the cone as well raised
globe-panel edge RMS from 8.17 to 41.27, versus 13.64 at fixed footprint.
An orbit-only 12.5% dimension increase instead moved the x line from
2 to 2.286 pixels and from 3 to 2.667 on the panel.

The combined measurement used the [pinned shader sources](combined/shader.sha256)
in their game concatenation order from `src/platform.rs`, including
`round` cloud shape and the symmetric ±0.24 texel sampling pair with
orbital projection. The stock host used a development shader loader
(SHA-256 `c499b6081953d837258cf5cadac3af16dc4d18a93945ebe15a2a78e2227d6090`).
Only that loader supports the recorder's optional `--shader PATH` in
replay mode. For a normal release replay use its own embedded shaders.
This comparison excludes independent changes to stars.

The panel curvature patch peaks x/y were .921/.607 → .260/.234 in orbit
and .877/.500 → .215/.211 on the globe. Fixed controls gave .256/.243
and .225/.207. On the ordinary globe the local strip maxima **rose**
from .152/.156 to .179/.229, although the wider patch test on curvature
gave .216/.234 against the fixed .237/.228. Near nadir the clouds are
softer, with contrast 63.15 → 44.97. The [level limb](combined/horizon.csv)
has fewer straight broken bars but a strong horizontal bias remains
(m2 .657 → .953). High benefits like Balanced. **Fast retains the
grid** with panel orbit .925/.558. All seven [Off comparisons](combined/differences.csv)
changed fewer than 0.07% of pixels, each by at most one RGB level.

## Check motion

Reconstruct the two camera frames and Earth spin from the KFR uniforms.
Intersect each source pixel centre with a sphere 2,200 m above Earth and
project the hit into the second image. Measure RMS at the original
location and after bilinear sampling at the projected location. This
uses no image fitting. The residual includes cloud depth, parallax, wind,
surface, changing illumination and interpolation. A blur can also lower
it. Read the [stock](stock/motion.csv) and [combined](combined/motion.csv)
motion values alongside the edge measurements above.

| Movement | Median shift in pixels | Stock tracked RMS | Combined tracked RMS |
| --- | ---: | ---: | ---: |
| orbit | 2.045 | 7.90 | 2.20 |
| orbit-panel | 4.489 | 5.50 | 2.04 |
| globe east / west | .457 | 1.34 / 1.35 | 1.22 / 1.22 |
| globe east panel | 1.184 | 5.97 | 2.05 |
| seam west / east | .517 | 1.52 / 1.54 | 1.08 / 1.08 |

## Isolate the fields on Metal

Run on a Mac with the checkout's native shaders. The optional second
argument to `field` is a replacement `clouds.metal`. Use a new report
path on each run.

```sh
mkdir -p "$d/home" "$d/tmp" "$d/data"
(
  export HOME="$d/home" TMPDIR="$d/tmp" XDG_DATA_HOME="$d/data"
  clang -O2 -Wall -Wextra -fobjc-arc -Inative -framework Foundation -framework Metal \
    "$s/field.m" -o "$d/field"
  "$d/field" "$d/field.f32"
  "$d/field" "$d/repeat.f32"
  cmp "$d/field.f32" "$d/repeat.f32"
)
python3.13 -B "$s/judge.py" "$d/base" "$d/repeat" "$d/fields" --field "$d/field.f32"
```

The standalone [kernel](field.metal) reads the production 96³ noise and
512²-per-face weather and cirrus bakes before marching or reconstruction.
At 1 km above the shell base, wind phase zero, it compares 8,192 chords
per direction, along three native axes and three inverse stock shape
rotation axes at LOD 0 and 3. For each wavelength divide mean squared
differences at that separation by the average at 84% and 116%. Strong
repetition drives this ratio towards zero. The raw wrapping texture
control gives zero. Fixing the climate exposes the stock 124 km repeat on
rotated axes (0–.115), while [actual density](stock/periods.csv) ranges
.914–1.048 at 124 km and .969–1.018 at 15.5 km. [Combined density](combined/periods.csv)
ranges .934–1.021 at 231 km and .998–1.025 at 26.4 km. The probe also
includes the 30.8 km trial pitch. Two full stock buffers were identical,
SHA-256 `9dbd359d587eb4b235660fbf4faed23783a58f1126e16d4587fbe4df2dbdc2a0`.

Across six faces, compare mean absolute second differences at texture
centres and halfway between them, with a step of 1/8 base texel.
[Stock humidity](stock/knots.csv) has 3.3–5.2 times the curvature at
texture knots, but lower-deck density has only .99–1.15 times.
The maximum humidity jump across all face edges at ±10⁻⁵ face coordinates
is .000966, and ice .002941. [Combined](combined/knots.csv) maxima are
.000912 and .002941. The samples support a screen-grid diagnosis. They
cannot exclude a local pattern at another height, direction or weather
phase. No frame timing, Vulkan qualification or live display test is
claimed here.

The original `dist/51-orbit-grid/` in worktree `wt-7ca73d22-3cc` retains
`base/` packets and stills, `replay/`, `final/` with the controls and field
probe, and `round-quarter/` with source snapshot, images and paired report.

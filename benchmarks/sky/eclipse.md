# Eclipses on the orbital map

The map lights its [selected terrain surface](../frame/FORMAT.md) from a finite solar disc. During a
solar eclipse, look for the Moon's shadow on Earth's dayside and the clouds
above it. During a lunar eclipse, sunlight fades across the Moon while
the terrain's soft fill still shows the craters. These effects follow the
displayed positions of the worlds. They do not change solar-panel power,
the flight camera, terrain contacts or the simulation clock.

## Capture the four views

The [example](../../examples/eclipse.rs) finds the next two conjunctions
from the relative orbital rates and phases of Earth and the Moon. By default the eye
stays three radii from the receiving globe, facing away from the Sun.
The two maps of Earth are 5,300 s apart. The lunar pair is 5,800 s apart.
The [frame files](../frame/FORMAT.md) use the real map terrain and sky,
full panel size (3456 × 2234), High clouds and a fixed exposure without the
interface. They do not require a flight lasting a month.

Run from the repository root on a Mac with Metal. Use a fresh output
directory. The example also accepts `--coarse` after the directory to
change the terrain threshold from 0.25° to 1.2°. Use `--distant` to move
the eye out to 24 radii and increase lens magnification to keep the globe
the same size. That view exercises the per-fragment path.

```sh
set -eu
export RUSTC_WRAPPER=
work="$(mktemp -d)"
frames="$work/scenes"
bin="${CARGO_TARGET_DIR:-target}/release/astral-explorers"
cargo run --frozen --release --no-default-features --example eclipse -- "$frames"
cargo build --frozen --release --bin astral-explorers
for input in "$frames"/*.kfr; do
  ASTRAL_EXPLORERS_VERIFY_REPLAY=4 "$bin" --replay-frame "$input" "${input%.kfr}.png"
done
clang -O3 -Wall -Wextra -Werror -fobjc-arc -framework Foundation -framework Metal \
  -framework CoreGraphics -framework ImageIO benchmarks/sky/eclipse.m -o "$work/check"
MTL_DEBUG_LAYER=1 "$work/check" "$frames"
```

`ingress`, `solar`, `partial` and `total` are the four physical alignments.
Each has two lighting controls with the same terrain, atmosphere, viewpoints,
cloud cover and spin. The `-clear` control removes the blockers. The
`-dark` control enlarges the shadow caster in the lighting pass alone to
cover the Sun across the whole disc. The renderer still draws the actual
worlds at their original positions and sizes.

## What the shader computes

The [map](../../src/landscape/eclipse.rs) tests the cone of possible rays
between a globe with its atmosphere and the Sun. It converts the source
and possible blockers to globe-relative coordinates in double precision
before writing the chart uniforms. The [shared shader](../../native/sky.metal)
uses the apparent angular radii and center separation to compute the area of
overlap between two circular discs. It handles full, annular and separated
discs before computing the two circular segments. The dot and cross products
preserve a small separation even when a normalized dot rounds to one.

[Surface lighting](../../native/terrain.metal) applies the fraction in
linear light and preserves the fill, local lights and self-luminous Sun.
A broad penumbra on a nearby globe uses perspective-correct interpolation
of the solar fraction from terrain vertices. This applies only to a single
blocker when both its radius and the projected solar radius at the near
surface exceed 6% of the camera's distance from the globe center. Small,
distant or double shadows use a ray at each fragment. The atmospheric pass
samples illumination at the densest point on each column before the exposure
curve, preserving extinction. It does this only when the atmosphere belongs
to the same globe.

The two largest apparent candidates share the available map uniforms.
When their shadows overlap, the darker one wins. The exact union of
partially overlapping silhouettes, limb darkening, refraction through a
blocker's atmosphere, shadows on secondary globes and a full light integral
along each atmospheric path remain open.

## Independent checks

The [Metal check](eclipse.m) places a ray at the center of each 32 × 32
pixel block. It intersects the nominal sphere and keeps points with
squared incidence cosine at least 0.08 to exclude the silhouette. It
reconstructs the blocker from the chart's independent camera-space Earth
and Moon positions. At each of the 2,589 retained points per view it
casts rays through a 256 × 256 grid clipped to the projected solar disc.
Each ray uses its closest point on the segment to test the blocker in
double precision. The maximum allowed absolute error in the shader's
visible fraction is 0.002. Separate cases check two moon shadows, an
annular eclipse, equal concentric discs and blockers behind either end.

For the resolved PNGs, square each channel in the game's display convention
and interpolate between the two controls using the independently visible
fraction. Use luminance weights 0.2126, 0.7152 and 0.0722. Exclude clear
luminance above 0.96 and control differences below 0.01. The absolute
log₂ error uses a linear dark floor of 0.001. The [T08](../../design/validation.md#t08--native-graphics)
p95 target on this mask is 0.25 stops. A second check limits the p95
largest absolute RGB channel error to 5 levels out of 255. This measures
the eclipse response at fixed exposure, including quantization, cloud
shading and terrain relief. It does not establish the absolute accuracy
of the entire atmosphere.

On an M3 Max using Metal at 4× MSAA, all four views and eight controls
repeated exactly for four draws each. The fine and coarse runs each kept
2,589 points per view. The table shows the worst absolute error in the
visible fraction, p95 absolute luminance error in stops and p95 maximum
channel error out of 255.

| View | Partially lit samples | Solar fraction max | Fine stops | Fine RGB | Coarse stops | Coarse RGB |
|---|---:|---:|---:|---:|---:|---:|
| Ingress on Earth | 508 | 0.0002650 | 0.01475 | 0.919 | 0.01523 | 0.940 |
| Central solar eclipse | 1,447 | 0.0002665 | 0.02273 | 1.173 | 0.02489 | 1.239 |
| Partial lunar eclipse | 2,300 | 0.0003626 | 0.02561 | 0.734 | 0.02669 | 0.732 |
| Total lunar eclipse | 0 | 0 | 0 | 0 | 0 | 0 |

At 24 radii the check retained 2,613 points per view. The narrow-field
camera exercises the same projected disc with a different part of the
surface visible. The more distant eye can see most of a hemisphere.

| View | Partially lit samples | Solar fraction max | Distant stops | Distant RGB |
|---|---:|---:|---:|---:|
| Ingress on Earth | 540 | 0.0003231 | 0.01466 | 0.832 |
| Central solar eclipse | 908 | 0.0002802 | 0.01785 | 0.917 |
| Partial lunar eclipse | 2,178 | 0.0003564 | 0.02455 | 0.748 |
| Total lunar eclipse | 0 | 0 | 0 | 0 |

### Vulkan replay

On the same Mac with SDL 3.4.22 and MoltenVK, all 36 frames repeated
exactly across three draws each at 4× MSAA. The largest p95 errors were
0.02669 stops and 1.033 levels. These are from Vulkan PNGs with the same
independent ray reference. The separate probe of the solar fraction in
`eclipse.m` always dispatches Metal. A native discrete PC and an actual
display remain outside this check.

With the [Vulkan prerequisites](../../native/vulkan/README.md) installed,
keep the Metal PNGs and create a separate directory for the Vulkan images.

```sh
cargo build --frozen --release --features vulkan --bin astral-explorers
mkdir "$work/vulkan"
cp "$frames"/*.kfr "$work/vulkan/"
for input in "$work/vulkan"/*.kfr; do
  SDL_VIDEODRIVER=offscreen SDL_AUDIODRIVER=dummy \
    ASTRAL_EXPLORERS_VULKAN_DEBUG=1 ASTRAL_EXPLORERS_VULKAN_MSAA=4 \
    ASTRAL_EXPLORERS_VERIFY_REPLAY=3 "$bin" --replay-frame "$input" "${input%.kfr}.png"
done
"$work/check" "$work/vulkan"
```

If using multiple Vulkan drivers, set `VK_DRIVER_FILES` to the installed
MoltenVK ICD manifest. Rebuild the Metal executable with the original
build command before profiling.

## Timing procedure

The [collector](eclipse_profile.py) measures the extra cost of rendering
a shadow. Compare two release binaries with the same frame reader. One
uses the original terrain and sky shaders, the other the candidate. For
each of four recordings, run 30 randomized pairs of fresh processes
with equal numbers of each build going first. Each process provides
360 warm frames at 4× MSAA, or 10,800 frames per view per build. Metal
rebuilds the sky every frame during replay. The frame callback returns
recorded draw data. These times exclude flight, scene extraction, PNG
encoding and presentation.

Run `python3 -B benchmarks/sky/test_eclipse_profile.py` to exercise the
collection guards without a GPU. They check the balanced order, reject
an unchanged shadow reference or a different mesh and keep incomplete
trials from appearing in the output file.

Each process must draw the same patch count, keep one frame in flight
and match the expected PNG byte for byte. For the original shaders
this is always the unshadowed control. The new renderer must also
preserve that image on both clear recordings. The [frame analysis](../frame/compare.py)
resamples whole paired processes 10,000 times. It computes paired changes
from each process's percentiles and reports absolute percentiles pooled
across frames. These statistics can differ when one process contributes
many slow frames.

To compare the checked-in renderer to the original shaders on the same
data in a clean checkout, first run the capture recipe above. Keep the
frame version and the rest of the renderer fixed. Use separate targets
for the two builds.

```sh
cargo build --frozen --release --bin astral-explorers
mkdir "$work/before"
git archive HEAD | tar -x -C "$work/before"
git archive 04000d0d5588 native/sky.metal native/terrain.metal | tar -x -C "$work/before"
CARGO_TARGET_DIR="$work/control" cargo build --frozen --release \
  --manifest-path "$work/before/Cargo.toml" --bin astral-explorers
python3 -B benchmarks/sky/eclipse_profile.py "$work/control/release/astral-explorers" \
  "$bin" "$frames" "$work/comparison.csv.gz"
python3 -B benchmarks/frame/compare.py "$work/comparison.csv.gz"
```

## Shader comparison on the M3 Max

The two trials below used revision `04000d0d5588` with the new map
inputs and the example. Each had its own paired control with the original
shaders. The frame reader then used KFR v22. All 12 fine scene payloads
apart from the version byte and checksum, and all 12 resolved PNGs, were
identical when recaptured with KFR v24 and the selected shaders.
The first trial used a [ray at each terrain fragment](eclipse-pixel.csv.gz).
The second [interpolated broad shadows](eclipse-adaptive.csv.gz).
Each entry is the median paired change in offscreen end-to-end time
with a 95% block-bootstrap interval. Positive means slower.

| View | Per-fragment p95 | Per-fragment p99 | Adaptive p95 | Adaptive p99 |
|---|---:|---:|---:|---:|
| Solar | +7.58% [6.86, 8.25] | +7.04% [3.57, 9.80] | +4.41% [3.08, 4.97] | +4.99% [3.31, 8.53] |
| Earth, clear | +1.48% [0.51, 1.80] | +0.86% [−5.55, 3.16] | +1.45% [0.74, 1.93] | +0.64% [−1.01, 2.45] |
| Partial lunar | +13.91% [12.68, 15.17] | +15.24% [10.93, 17.59] | +2.15% [0.32, 3.20] | −0.73% [−3.50, 1.83] |
| Moon, clear | +3.11% [0.94, 4.21] | +2.45% [−1.77, 4.43] | +1.76% [0.14, 4.67] | +1.43% [0.07, 4.21] |

Five intervals exceeded 33.33 ms across these 172,800 frames. The first
trial had one in its solar control (49.04 ms). The second had two in
its original shaders (42.29 ms solar, 35.53 ms clear Earth) and two with
the adaptive shader (45.66 ms solar, 41.31 ms clear Moon). The recordings
retain these outliers. Inspect `end_to_end_ms` alongside `gpu_ms`.

To rebuild the first experiment, apply the [shader difference](eclipse-pixel.patch.gz)
to a separate copy of the current tree before building. Run the capture
recipe there to use its own PNG references.

```sh
gzip -dc benchmarks/sky/eclipse-pixel.patch.gz | git apply -
```

## KFR v24 release check

The [repeat trial](eclipse.csv.gz) used a clean snapshot of `9e6b9f4066a6`
with this change, Rust 1.95.0, macOS 27.2.1 (26B131) and an M3 Max with
36 GiB. Both builds used the v24 reader. All 240 processes matched their
reference PNG and patch count. The 86,400 offscreen intervals included
no interval above 33.33 ms. The slowest was 24.98 ms on clear Earth.
The absolute times below are pooled percentiles in milliseconds.

| View | End-to-end p95 before → after | End-to-end p99 before → after | Paired p95 [95% interval] | Paired p99 [95% interval] |
|---|---:|---:|---:|---:|
| Solar | 2.700 → 2.735 | 3.148 → 2.963 | +3.15% [2.19, 3.80] | +3.79% [1.29, 5.18] |
| Earth, clear | 2.792 → 2.914 | 3.409 → 3.728 | +2.16% [1.19, 3.29] | +1.13% [0.11, 2.59] |
| Partial lunar | 2.515 → 2.389 | 3.349 → 3.483 | +3.15% [1.57, 4.62] | +1.83% [0.07, 2.78] |
| Moon, clear | 3.016 → 2.808 | 4.736 → 4.056 | +1.56% [−0.98, 4.65] | +0.68% [−4.50, 3.75] |

Both adaptive runs kept the p99 point estimates below 5%. Both solar
intervals extend beyond 5%, so these measurements leave the tail budget
open. This comparison measures the extra cost of eclipse lighting on
recorded geometry. It cannot establish the live frame rate or the cost
of rebuilding the mesh while the map moves.

Run `python3 -B benchmarks/frame/compare.py benchmarks/sky/eclipse.csv.gz`
to summarize the release timings. Use the other two CSV archives above
to inspect the first trials.

## Mapped terrain

Repeat the [captures](#capture-the-four-views) and [paired timing procedure](#timing-procedure)
at `0b3e3340` to include the [mapped relief](../../content/terrain/README.md).
The two builds differ only in the terrain and sky shaders. Use
`python3 -B benchmarks/frame/compare.py benchmarks/sky/eclipse-mapped.csv.gz`
for the [recorded comparison](eclipse-mapped.csv.gz).

The same 36 KFR v24 views and controls repeated exactly on each backend
(four draws on Metal, three on MoltenVK). Across the three mesh and camera
settings, the worst p95 absolute luminance error was 0.02707 stops on Metal
and 0.02644 stops on Vulkan. The corresponding worst p95 channel errors
were 1.240 and 1.037 levels. The Metal probe's maximum visible fraction
error was 0.0003626.

On the same M3 Max, all 240 processes produced the expected images and
patch counts. Low Power Mode was off. The OS reported nominal thermal
state for 15 control and 14 candidate starts, fair for the other 211.
The longest of the 86,400 measured intervals was 24.751 ms on clear Earth.

| View | Pooled p95 before → after (ms) | Pooled p99 before → after (ms) | Paired p95 [95% interval] | Paired p99 [95% interval] |
|---|---:|---:|---:|---:|
| Solar | 2.883 → 2.778 | 3.371 → 3.215 | +2.75% [2.16, 3.56] | +2.41% [0.70, 4.21] |
| Earth, clear | 2.863 → 2.797 | 3.805 → 3.543 | +2.09% [0.75, 2.80] | +2.96% [0.97, 4.93] |
| Partial lunar | 2.345 → 2.279 | 2.973 → 2.965 | +2.30% [0.93, 2.89] | +0.72% [0.02, 4.14] |
| Moon, clear | 2.572 → 1.719 | 3.262 → 3.109 | +1.25% [−0.85, 2.92] | +1.70% [−2.90, 4.23] |

The paired changes compare percentiles within each process pair before
taking the median. Pooling all frames gives slow runs more influence on
the reported tails, so the two summaries can differ in sign. All four
paired p99 intervals stayed under 5% on the mapped inputs. The earlier
solar trials still cross 5%. The comparison leaves other geometries,
live presentation and native PC hardware open.

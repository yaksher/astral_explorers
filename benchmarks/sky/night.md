# Earth after dusk

`51-earth-night` adds fictional settlements to the [shared terrain shader](../../native/terrain.metal).
The map and flight use the same rotating material coordinates. The game's
[bed and land mask](../../content/terrain/reflectance.md#earth) must both
indicate dry land. A broader average of that mask favors stretches of coast.
Six regional weights, albedo, height and latitude bias the distribution.
Individual centres and routes are invented, including in regions with
real geography. Lights never affect surface height or collision.

The Sun must be about 2° below the radial horizon. The glow reaches full
strength near −12°. Terrain shadows and eclipses cannot turn it on.
It fades in between 40 and 112 km camera altitude. Individual lights
broaden and dim with the footprint. The smallest pattern needs less than
1.65 km per pixel. The entire effect fades out from 28 to 68 km per pixel.
Only resolved Earth draws with the material bound can show settlements.
The regular air and cloud transmission attenuate the emitted light.

## Reproduce on Metal

Use the [shared build directory](../../AGENTS.md#share-cargo-build-artifacts)
and an empty evidence directory outside the cache. Build the release binary
on `517a4c4c` for `base`, then the changed source for `trial`. Use the
same absolute `OUT` and run each build in its own worktree.

```sh
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
: "${OUT:?set OUT to the absolute evidence directory}" "${ARM:?set ARM to base or trial}"
export OUT ARM
mkdir -p "$OUT/home"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" sh -ec '
    touch -c src/lib.rs src/main.rs build.rs
    cargo build --locked --release --bin astral-explorers
    cp "$CARGO_TARGET_DIR/release/astral-explorers" "$OUT/$ARM"
'
```

The baseline build log records a full 1m 24s compile on `b02000d6`, which
matched `517a4c4c` outside the ticket graph. The pin came from that compile
under lock, before any source edits. Another checkout later encountered
the same binary through stale Cargo reuse. The trial explicitly touched
the three inputs above after acquiring the lock. Both binaries were
checked against the entire embedded shader unit in
[platform.rs](../../src/platform.rs) order. Baseline replays of the day,
night, orbit and ascent captures matched the original PNG bytes.

| Release | SHA-256 prefix | Embedded Metal bytes | Metal SHA-256 prefix |
|---|---|---:|---|
| Base | `568d90c9ef49a918` | 215,611 | `fe52d10b4b4b04fc` |
| Trial | `cb801009d738936b` | 222,492 | `ed75e80e58cd4c81` |

Record one stock frame per scene for both Metal builds to share. Use
Balanced clouds except for the explicit overrides.

```sh
export HOME="$OUT/home"
export ASTRAL_EXPLORERS_CLOUDS=balanced
check_scene() {
    name="$1"
    shift
    ASTRAL_EXPLORERS_RECORD_FRAME="$OUT/$name.kfr" "$OUT/base" --capture "$OUT/$name-before.png" "$@"
    "$OUT/trial" --replay-frame "$OUT/$name.kfr" "$OUT/$name-after.png"
}
check_scene night map 0 245 120 2.25 --focus-body earth
check_scene sunset map 0 292 119 2.25 --focus-body earth
check_scene wide map 0 245 120 1.32 --focus-body earth
check_scene far map 0 245 120 0.44 --focus-body earth
check_scene day map 0 37 90 2.25 --focus-body earth
check_scene pan map 0 245.03 120 2.25 --focus-body earth
check_scene spin map 600 242.5 120 2.25 --focus-body earth
check_scene pole map 0 150 180 2.25 --focus-body earth
check_scene coast terrain Earth 34 94 90 4
check_scene close terrain Earth 35 65 90 4
check_scene ocean terrain Earth 0 -150 90 4
check_scene orbit orbit Earth 1620 --camera free 0.4
check_scene later orbit Earth 1640 --camera free 0.4
check_scene islands orbit Earth 1860 --camera free 0.4
ASTRAL_EXPLORERS_CLOUDS=off check_scene orbit-clear orbit Earth 1620 --camera free 0.4
check_scene pad pad
check_scene ascent flight 90
for body in moon titan mars; do
    check_scene "$body" map 0 220 120 2.25 --focus-body "$body"
done
for mode in off fast high; do
    ASTRAL_EXPLORERS_CLOUDS=$mode check_scene "$mode" map 0 245 120 2.25 --focus-body earth
done
```

### Paired Metal captures

Of 23 pairs at 1440 × 900, eight were byte-identical PNGs. These were
day, ocean, far, pad, ascent (camera at 20 km), Moon, Titan and Mars.
Direct trial captures of night, sunset and wide matched the trial replays
byte for byte. On the night map the brightest clusters traced the plains
and coast of East Asia, separated by dark uplands and open water. From
180 km orbit the longer chains broke up into smaller cores and dimmer
outskirts under the clouds.

Subtract each original 8-bit red plane from the replay. Count differences
above 25 and sum the signed differences across the frame. One pixel in the
clear night map lost one code value. No other red samples decreased.

| View | Pixels above threshold | Sum of red differences |
|---|---:|---:|
| Sunset | 4,056 | 359,898 |
| Night | 8,020 | 660,033 |
| Night, clouds off | 9,117 | 764,605 |
| Wide | 1,785 | 146,355 |
| Orbit | 16,481 | 1,387,760 |
| Orbit, clouds off | 19,716 | 1,623,083 |

Balanced clouds reduced the summed change by 13.68% on the map and
14.50% in flight. Pearson correlation of the signed differences with the
night view was 0.9620 after the 0.03° pan and 0.9958 after 600 s with
2.5° of counterrotation. These checks include air and weather.

## Filtering and exclusions

Run the [Metal sky check](README.md#earth-sky-checks). In each row,
32,768 directions sample the production network on a synthetic lowland.
All use the same substrate and coastal weight to isolate the light field.
Pan compares the display red at each direction with the mean of the
two samples displaced half a pixel east and west. Spin applies a 0.74
radian rotation and its inverse before resampling. This measures numerical
drift in the coordinates. The separate map captures exercise actual motion.

| Pixel span | Red above 0.3 | RMS pan | RMS spin |
|---|---:|---:|---:|
| 200 m | 342 | 0.00517 | 0.0000738 |
| 2 km | 470 | 0.00504 | 0.0000441 |
| 9 km | 354 | 0.01443 | 0.0000153 |
| 24 km | 313 | 0.01416 | 0.0000203 |

The checks require 101 to 1,637 bright samples and mean red below 0.07,
RMS pan below 0.02 and RMS spin below 0.001. RMS linear red difference
at the two longitude endpoints was 0.0000378 against a 0.001 limit.
The two ramps were monotonic. Water in either input, high terrain, polar
latitude, ice, scarring and both footprint extremes all gave zero.
The original 196-ray sky check passed at 0.0069 stops p95 luminance error
and 0.0019 maximum transmission error.

## Portability and work per fragment

```sh
for mode in linux macos; do
    CARGO_CFG_TARGET_OS="$mode" python3 -B tools/vulkan_shaders.py "$OUT/$mode" || exit 1
    for module in "$OUT/$mode"/*.spv; do spirv-val "$module" || exit 1; done
done
```

All 36 modules passed for each layout, including the four terrain
specializations. This checks SPIR-V generation and validation. Native
Vulkan rendering, presentation and full T08 qualification remain open.

After the eligibility checks, the upper bound in the shared source is one
extra land-fraction lookup, five filtered ground-volume lookups and seven
cell hashes. Four hashes locate the neighboring ends of the links. The
last volume and closest pattern retire together. These are shader-level
counts. Hardware filtering and MoltenVK's array sampling can convert a
lookup into multiple reads. There are no additional passes, bindings,
persistent allocations or changes to the frame packet.

### Prepared timing comparison

The repeat at 3456 × 2234 used `ASTRAL_EXPLORERS_PANEL=1` for night,
orbit, day and coast. The day PNG again matched exactly. The recorded
frames have SHA-256 prefixes `1bc05f4a`, `24a1e566`, `dd6169cd` and
`e88968c4` respectively. Local pins, logs, comparisons and recordings
are under `wt-01eefe4f-c1d/dist/51-earth-night`.

GPU times remain unmeasured pending a quiet host. The planned offscreen
comparison runs each full-panel frame in base, trial, trial, base order
with `ASTRAL_EXPLORERS_PROFILE=96` and `--replay-frame`. Each process
discards 30 warmup frames. Report median and p95 GPU command time and
p95 and maximum serial frame time for each scene and launch separately.

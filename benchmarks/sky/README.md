# Earth sky checks

From the project root on a Mac with Metal, run

```sh
mkdir -p target
clang -O3 -Wall -Wextra -fobjc-arc -framework Foundation -framework Metal benchmarks/sky/check.m -o target/check-sky
target/check-sky
```

The probe dispatches the production optical table and tests 196 rays. The mask covers 10 m to 300 km, seven elevations relative to the geometric horizon and four solar elevations. The reference integrates each view segment and its sunlight in double precision with 512 midpoint samples each. The check repeats at 256 to estimate convergence. It compares linear single scattering before exposure, sky filtering, stars or clouds. The luminance floor is 0.0001 per unit solar irradiance. Limits are 0.25 stops at p95, 0.02 stops for reference refinement and 0.02 maximum absolute RGB transmittance error.

White noise and weather textures force a solid cloud layer for the same rays. Check that rays ending below the layer and those missing it from space see no cloud. Rays through the full layer should transmit under 2%. This tests shell clipping and extinction independently of the noise pattern.

Surface checks dispatch the production sky kernel into one-pixel RGBA16Float, RGBA8Unorm and R8Unorm targets. A green swatch viewed from 90 km at noon must retain at least 0.08 more green than red or blue in display space. A 1 km observer looks at a ridge 20 km away along a ray that misses sea level. The shader must match transmittance from 512 reference steps up to the ridge within 0.005. Toggling an opaque cloud behind the ridge should change the sky while leaving the ridge color within 0.001.

From 6.5 km, a ray through the cloud layer hits a 1.85 km peak after 45 km. With clouds off, the foreground optical column is 22.67 km and the entire ray measures 121.19 km. The same 0.005 transmittance limit applies. The green swatch should retain at least 0.06 more green than red or blue. Adding an opaque cloud in front must bring red transmission below 2%. For a visual check, run `ASTRAL_EXPLORERS_CLOUDS=off target/release/astral-explorers --capture target/ridge.png pad --camera free 0.001` and repeat with `ASTRAL_EXPLORERS_CLOUDS=high`. Look for the peaks through gaps in the clouds at the center of the frame.

To isolate the high ice layer, look straight up from 10, 16 and 18 km through a uniform ice field. Transmission should increase from below to inside and reach 1 above the layer or with clouds off. A grazing ray from 18 km misses the lower deck and crosses the ice twice. Both crossings must attenuate stars, and only the near crossing may attenuate terrain.

For the terminator check, `probeSunset` uses the same uniform ice and production `cirrusLight` function. Look up from 10 km, down from 90 km, and both ways from 16 km. Check noon, then sweep solar elevation from 0° to −22° in 0.02° steps. The ice should stay warm after ground sunset, with the upper half brighter than the lower one when the Sun reaches the 16 km horizon (−13.1°). Check for faint skylight at −15°, darkness by −22° and unchanged opacity throughout. The maximum step in any linear RGB channel must stay below 0.01. On the M3 Max it fell from 0.20864 to 0.00480. For a visual check use the 450 s flight view below and follow the orange streaks to the right of the ship.

To measure cirrus shimmer, `probeIce` keeps the weather fixed and uses 4,096 directions per view. At a vertical field of view of 60° the 745-row sky texture spans about 1/645 radian per texel near the lens centre. Compare opacity at the texel centre with the average of rays half a texel above and below. This estimates the change along the same world direction when a camera pan shifts the sampling grid by half a texel. A separate check raises the eye by 10 m with no rotation. That change includes genuine parallax. The test also checks opacity contrast so a flat field cannot pass.

| View | RMS pan before | RMS pan after | RMS 10 m climb before | RMS 10 m climb after |
|---|---:|---:|---:|---:|
| 1 km, looking up | 0.00196 | 0.00074 | 0.00176 | 0.00084 |
| 1 km, low elevation | 0.01548 | 0.00538 | 0.00489 | 0.00218 |
| 10 km | 0.00941 | 0.00440 | 0.00500 | 0.00344 |
| 16 km, inside ice | 0.00120 | 0.00112 | 0.00642 | 0.00554 |
| 45 km, limb | 0.05325 | 0.01100 | 0.00881 | 0.00213 |
| 300 km, limb | 0.07672 | 0.01761 | 0.00451 | 0.00062 |
| 900 km, limb on Fast | 0.06921 | 0.02335 | 0.00056 | 0.00029 |

These are absolute opacity differences from the M3 Max. All rows except the last use the Balanced and High ice path. The 1 km low-elevation view retained an opacity standard deviation of 0.098. At 300 km it fell from 0.154 to 0.117 as fine strands merged.

Three additional rays at 1 km check horizon filtering. Below the horizon the ground hides the far cloud layer. The tangent ray should transmit about half the light, and the ray above the horizon should transmit under 2%.

At the flight camera’s minimum clearance of 0.55 m, 96 rays sweep the azimuth at 0.5°, 1° and 3° below horizontal. Each air column must agree with a 64-step double-precision reference within 0.5%. The terrain shader uses the column to weight haze and shadows, so even a short path with nearly full transmission can cause visible flicker if its estimated length varies with the view.

The ground check samples the production grain on Earth and the Moon along three axes. With a 2 m pixel footprint, the mean squared color difference at a 512 m offset must exceed 80% of the average at 384 and 640 m. The old repeating pattern gave nearly zero. With a 3 cm footprint, moving the coordinate origin by one block while sampling the same ground must change RGB by less than 0.001 RMS. To check the appearance, run `cargo run --release -- --capture target/fields.png flight 12 --camera orbital 0.3` and look for repeated clearings to the left of the rocket.

Small squares can survive the 512 m test. For each of four pixel footprints (0.008, 0.055, 0.38 and 2.65 m), sample 6,144 points on a 512-pixel square near the pad. Compare colors two pixels apart along eight bearings. The normalized second and fourth harmonics of the mean squared difference measure alignment along one axis and two perpendicular axes. Keep them below 3.5% and 1% respectively. Require at least 0.008 RGB RMS variation to catch excessive blur. The ground texture is baked once into a separate mipmapped 96³ volume, leaving cloud and water sampling unchanged.

The ascent regression uses the baked 96³ volume and weather cube. It follows 288 grazing directions at eight heights spaced 10 m apart starting at 12.6 km. A second integrator samples the same density with 50 m steps from the eye. High must stay below 0.02 RMS error for transmission and 0.01 for its change between adjacent frames. Balanced allows 0.015 for the change. Fast uses a coarser field and allows 0.16 and 0.015 respectively. Off must transmit exactly 1. The comparison separates real changes in cloud coverage from sampling artifacts.

To catch a repeating grid, sample density at the ends of 31, 37 and 43 km chords on a 604 km sphere. At each of two filter levels, compare mean squared differences over 1,024 azimuths along each planet and formation axis. A repeat makes the 37 km difference smaller than its neighbors. The ratio must exceed 0.85, and distant filtering must preserve broad variation while suppressing detail at 500 m. The probe also straddles every edge of both weather cubes. It tracks 6,144 equal-area samples fixed to the planet to check that both layers change smoothly over a frame, move over five minutes and join at the end of a rotation.

Six unit directions compare the shader’s biome against reference values from `terrain::biome` within 0.0001. The forest sample must contribute more moisture than the desert and ice samples. The absolute correlation of low humidity and upper ice coverage must stay below 0.25. Ice coverage must retain variance above 0.005. The revised bake measured 0.124 correlation and 0.222 ice standard deviation.

### How the two layers follow the weather

Swirls occur at several heights. [NASA's Heard Island image](https://science.nasa.gov/earth/earth-observatory/going-with-the-flow-88005/) shows vortices in low marine stratocumulus. [A mature extratropical cyclone](https://science.nasa.gov/earth/earth-observatory/extratropical-cyclone-over-hudson-bay-88566/) can produce a broad comma shape. [High cirrus](https://weather.metoffice.gov.uk/learn-about/weather/types-of-weather/clouds/high-clouds) often follows winds in the upper troposphere and spreads ahead of a warm front. The [National Hurricane Center's mariner's guide](https://www.nhc.noaa.gov/marinersguide.pdf#page=24) also distinguishes spiral bands of thunderstorms from their overlying cirrus canopy.

On Earth the two startup bakes share a pressure field. Its zero contour represents a front. The four circulation centres differ in width and strength. Broad low-cloud bands bend around them, while the fine breakup, local billow offsets and much of the cloud height variation use uncurled coordinates. The high layer has a wider band of enhanced ice around the same fronts, broken up by its own humidity and streaks. The association is strongest at the start of the weather cycle. High clouds can drift away while low-level moisture stays tied to the surface. This is an artistic approximation with fixed pressure centres. There is no storm simulation or change to flight physics.

The Metal check samples both cubes at the start of the cycle. It compares directions close to a front (absolute pressure under 0.06) with those farther away (over 0.23). Mean low humidity rises from 0.395 to 0.569, and the mean ice mask rises from 0.065 to 0.202. These are unitless texture values. To detect stretched billows, compare the mean squared difference of local displacements across 8 km in strongly bent and quiet regions. The ratio went from 3.29 to 1.008. The test allows 0.5–1.7. Only texture generation changed, with no additional textures, per-frame lookups or ray steps.

## Still PNG structural check

For the static Solar System gallery, validate the read-only 1440 × 900 PNG
envelope using the Python standard library:

```sh
python3 tools/check_gallery_png.py target/solar-gallery/jupiter.png target/solar-gallery/saturn-rings.png target/solar-gallery/uranus.png target/solar-gallery/moon-limb.png
python3 tools/test_gallery_png.py
python3 -O tools/test_gallery_png.py
```

The verifier checks the PNG signature, dimensions, IHDR format, required
chunk ordering, chunk CRCs, nonempty IDAT payload, truncation and trailing
bytes. Inputs are capped at 16 MiB per file, with chunk payloads read in
bounded blocks. It does not decompress pixels or establish whether the
intended body, planetary rings or a lunar surface horizon are actually
visible, and it makes no renderer or timing claim. Inspect the pictures
separately.

## Visual checks

```sh
cargo build --release --locked
target/release/astral-explorers --capture target/horizon.png pad --camera auto 0.001
target/release/astral-explorers --capture target/below.png flight 38
target/release/astral-explorers --capture target/inside.png flight 43
target/release/astral-explorers --capture target/between.png flight 60
target/release/astral-explorers --capture target/ice.png flight 75
target/release/astral-explorers --capture target/above.png flight 100
target/release/astral-explorers --capture target/low-orbit.png orbit Earth 0
target/release/astral-explorers --capture target/limb.png flight 300
target/release/astral-explorers --capture target/ascent-late.png flight 370
target/release/astral-explorers --capture target/ascent-high.png flight 450
target/release/astral-explorers --capture target/globe.png map 540
target/release/astral-explorers --capture target/fronts.png map 540 20 70 1.4
target/release/astral-explorers --capture target/low.png map 0 42 112 2.25 --focus-body earth
target/release/astral-explorers --capture target/wave.png map 0 338 75 2.25 --focus-body earth
```

Follow cloud bases through the ascent and check the blue limb against the stars. The separate `orbit Earth 0` capture starts at 180 km. Flight 90 is still in the atmosphere. The lower deck spans 3.1–5.8 km. At startup, four circulation centers curl a noisy pressure field into broken fronts. A 256² RGBA8 cube face stores moisture, relative cloud height and two displacement components. Sampling by direction gives continuous coverage at the poles. The displacement bends the 37 km formation texture so nearby copies have different outlines. The 96³ volume still supplies local billows and 4.7 km erosion on separate axes. Each density sample trades the old 371 km coverage lookup for one cube lookup. Nearby lighting probes reuse that result.

The lower deck’s humidity includes Earth’s continuous land biome and smooth local variation at a scale of about 25 km. Forests favor denser clouds, deserts and glaciers favor gaps, and a broad coast mask blends into the ocean. The startup bake mirrors the [terrain climate](../../src/terrain.rs) and [coastline](../../src/terrain/vale.rs) in kilometres. Keep the shader and six test samples in sync if the terrain changes. The climate stays anchored to Earth while the billows move with height-dependent shear.

The upper deck spans 15.6–16.4 km. A separate 512² RG8 cube stores patches of ice and the fine bends of a meandering jet. The shader evaluates the broad bends analytically so that the narrow fibres follow smooth curves. The jet has its own zonal wind, peaking near 39 m/s at the equator. Both winds use Earth’s rotation as the clock for flight and the map. They repeat once per Earth day, freeze on pause and require no history during time warp. Weather is visual only.

Each visible half of the thin ice shell takes one filtered density sample at the midpoint in squared radius. Limiting optical depth on long slants avoids an opaque ring at the limb. Clear-air lighting uses six steps to the ice. Ice on the far side contributes only through gaps in the low deck and above the horizon. Ice on the near side can veil both lower clouds and terrain. Only the lower deck casts ground shadows.

At each ice crossing, estimate how much of the Sun’s 2.2° disc is visible above the local horizon. The filter includes the change in horizon clearance along the crossing. Sample the existing Rayleigh table toward the visible part of the disc. One more lookup estimates the light reaching the air one density scale height above the ice, so diffuse skylight can linger after direct light disappears. This approximation keeps the original day and night fill colors and adds no ray steps.

A sky texel covers a longer strip of the shell at grazing angles. The filter scales its footprint by the inverse cosine of the incidence angle, capped at the midpoint of a chord tangent to the inner sphere. This cap keeps partial crossings finite. The ice map and fine fibres use separate mip levels. The second noise read now supplies a wider band that stays visible when narrow fibres merge. At long range the detail fades back to the baked ice mask. These changes require no previous frame or additional samples.

The lower march skips volume reads outside the local cloud height, clips each step to its own shell interval, uses deterministic midpoints and filters the noise by distance from the eye. On High, spacing grows from 125 to 350 m with the width of a sky texel. The march stops below 1% transmission. High uses three sunward probes for self-shadow. Foreground haze is evaluated at the opacity-weighted mean cloud distance. Ground shadows use the reference sphere. Thin clouds at grazing angles are the hardest case for the bounded step count.

The sky and terrain have different exposure needs. Keep the sky, cloud light and air in front of clouds at the original solar exposure. Over terrain the gain rises from 3 to 14 over 30–130 km of equivalent sea-level air. For low views estimate the density integral along the curved planet’s camera-to-hit chord with Simpson’s rule, then scale each color by its share of extinction. This approximates lighting along the chord. It avoids another ray march per fragment. The estimate blends back into the full column between 18 and 35 km camera altitude.

Earth’s tallest peaks lie below cloud base. Only the near crossing of the cloud layer can block terrain. The march records transmission there and continues through the far crossing for the sky. Both use the same opacity-weighted lighting. The surface texture stores square-root encoded radiance and foreground cloud transmission including ground shadows. The sky has a separate single-channel cloud transmission texture.

The sky pass reruns without history or camera-cut dependencies. At 3456 × 2234 its three outputs are 1152 × 745, about 10.6 MiB together. The static 256 × 128 optical table and noise volume with mipmaps take about 2 MiB together. The lower weather cube adds 2 MiB and the upper cube adds 4 MiB, including mipmaps. The main scene stays at drawable resolution.

## Quality and cost

Select **Menu → Clouds** or set `ASTRAL_EXPLORERS_CLOUDS` before launch. Off skips both cloud layers. Fast uses the baked upper field alone. Balanced and High add up to two filtered volume reads for ice fibres in cloudy areas. The spacing and lighting below describe the lower march. All settings use the same clear-air Rayleigh integration, sky texture dimensions, native scene resolution and MSAA.

| Setting | Spacing | Lighting | Median GPU | p95 GPU |
|---|---|---|---:|---:|
| Off | Skip both layers | No cloud shadows | 0.92 ms | 0.93 ms |
| Fast | 480–850 m | Local density estimate, broad shapes, no ground shadow | 1.29 ms | 1.81 ms |
| Balanced (default) | 190–440 m | One sun probe, fine erosion, ground shadows | 1.88 ms | 2.46 ms |
| High | 125–350 m | Three sun probes, fine erosion, ground shadows | 2.40 ms | 3.05 ms |

These are full command buffer times for one short serial run per mode before the weather change on the M3 Max at 3456 × 2234 with 4× MSAA. Compare with Off to estimate incremental cost. For example, enabling Balanced added about 0.96 ms at the median in this climb. This estimate varies with GPU clocks and scene. [Measure presentation separately](../frame/README.md).

```sh
for mode in off fast balanced high; do
    ASTRAL_EXPLORERS_CLOUDS=$mode ASTRAL_EXPLORERS_PROFILE=150 target/release/astral-explorers --capture target/$mode.png flight 27 >target/$mode.csv
done
```

## Weather cost

To isolate clouds, build two release copies of `8ceb0bd`. In the second copy use `native/host.m` from `fdb8427` and the moving weather versions of `native/clouds.metal` and `native/sky.metal`. For each copy, run the following with a separate output directory. Alternate build order between scenes, then repeat in reverse order.

```sh
profile_sky() {
    ASTRAL_EXPLORERS_CLOUDS=balanced ASTRAL_EXPLORERS_PROFILE=150 target/release/astral-explorers --capture "target/$1$2.png" "$@" >"target/$1$2.csv"
}
profile_sky pad
for t in 27 42 87 297; do profile_sky flight "$t"; done
profile_sky map 540
```

On Apple M3 Max, 36 GiB, macOS 27.2.1 (26B131), nominal thermal state, low power mode off, 3456 × 2234 with 4× MSAA, each version contributed 1,800 frames after warmup. Times below pool the six scenes. GPU time covers the full command buffer. Serial time includes simulation and the wait for GPU completion. Startup, PNG encoding and presentation are excluded. GPU clocks and the amount of visible cloud can vary between runs.

| Balanced | Median GPU | p95 GPU | p99 serial | Maximum serial |
|---|---:|---:|---:|---:|
| Previous coverage | 1.90 ms | 3.37 ms | 9.27 ms | 14.02 ms |
| Weather and drift | 2.03 ms | 3.56 ms | 8.79 ms | 9.59 ms |

## Two-layer comparison

Starting from `ab84684`, compare the release build with and without the two-layer shader and Metal bindings. The historical comparison used `profile_sky` for the pad and flight times 27, 42, 51 and 297 s, plus the [map zoom sweep](../frame/README.md#upper-atmosphere-map-zoom) at 90 s with 150 measured frames. The current upper-atmosphere sweep uses 200 and 220 s; keep the original 90 s scene when reproducing the historical comparison. Alternate the build order and repeat in reverse. The table pools 1,800 offscreen frames per build on an M3 Max at 3456 × 2234 with 4× MSAA and Balanced clouds.

| Layers | Median GPU | p95 GPU | p95 serial | p99 serial | Frames above 16.67 ms |
|---|---:|---:|---:|---:|---:|
| Lower only | 3.21 ms | 5.26 ms | 9.62 ms | 10.05 ms | 5 |
| Both | 3.22 ms | 5.14 ms | 9.86 ms | 14.38 ms | 15 |

Median GPU time rose by 0.14 ms at 42 s and 0.33 ms in orbit. GPU clocks varied across runs. The 15 slow frames came from the 42 and 51 s ascents, with CPU callbacks or waits contributing to the spikes. The slowest GPU command buffer took 7.28 ms. Two more 180-frame runs of each ascent with `ASTRAL_EXPLORERS_PROFILE_CPU=1` stayed below 10 ms serial for all 720 frames. The two-layer map sweep had a 12.31 ms serial p99. These checks exclude display presentation and startup bakes.

## Real-time cloud rendering review

- [Schneider and Vos, SIGGRAPH 2015](https://advances.realtimerendering.com/s2015/The%20Real-time%20Volumetric%20Cloudscapes%20of%20Horizon%20-%20Zero%20Dawn%20-%20ARTR.pdf#page=83) separate coarse density tests, fine detail and lighting. Here erosion can only subtract density, so zero coarse density safely skips erosion and all lighting. This also avoids a jump at the coarse threshold.
- [Nubis, SIGGRAPH 2017](https://d3d3g8mu99pzk9.cloudfront.net/AndrewSchneider/Nubis-Authoring-Realtime-Volumetric-Cloudscapes-with-the-Decima-Engine-Final.pdf#page=98) measures gains from excluding occluded areas. We clip analytically to the ground and both shell intervals. Terrain depth is unavailable when this compute pass runs.
- [Epic’s volumetric cloud guide](https://dev.epicgames.com/documentation/en-us/unreal-engine/volumetric-cloud-component-in-unreal-engine) describes conservative density evaluation and separate shadow sampling budgets. The presets keep more samples along the view ray than along the light path. Nearby light probes share the large-scale weather lookup.
- [Toft, Bowles and Zimmermann](https://arxiv.org/abs/1609.05344) explore jitter with fewer samples and analytical integration. We retain exponential attenuation and use deterministic midpoint samples with distance-dependent filtering. This keeps independent frames stable through fast climbs, warp and camera cuts without a history buffer.

## Background

The [project atmosphere notes](../../research/reports/P6.md#p6b--atmosphere-view-scale-and-temporal-quality) compare table layouts. Sebastian Lague’s [Atmosphere](https://www.youtube.com/watch?v=DxfEbulyFcY) and [Clouds](https://www.youtube.com/watch?v=4QOcCGI6xOU) point to [O’Neil on optical depth and single scattering](https://developer.nvidia.com/gpugems/gpugems2/part-ii-shading-lighting-and-shadows/chapter-16-accurate-atmospheric-scattering) and [Schneider and Vos on spherical cloud layers, density and lighting](https://www.guerrilla-games.com/read/the-real-time-volumetric-cloudscapes-of-horizon-zero-dawn).

## Full-panel timing procedure

Use identical game code and replay the same capture with the old and new renderer. In a disposable release build set the screenshot size in `src/main.rs` to 3456 × 2234. In `Renderer.capture` reuse the offscreen render pass for 35 calls to `render:drawable:` before the PNG readback. The capture input has zero elapsed time. Record `1000 * (cmd.GPUEndTime - cmd.GPUStartTime)` after each offscreen completion in `native/host.m`, skip the first five frames and compare the remaining 30. Alternate renderer order between scenes. These times cover the whole submitted GPU frame, including MSAA and UI. They exclude simulation, startup bakes, presentation and PNG encoding. Other GPU workloads can affect both samples.

To time the sky compute pass alone, commit the command buffer immediately after `encodeSky`, wait for completion and record its GPU timestamps. Use a fresh buffer for the remaining passes. This diagnostic adds a synchronization point and excludes the full-resolution composite.

## Static Solar System gallery

These are still map views at epoch zero, with fixed camera azimuth, tilt and
zoom. They use the ordinary renderer, without starting a timed benchmark or
advancing the scene. From the project root:

```sh
cargo build --release --frozen
mkdir -p target/solar-gallery
exe=target/release/astral-explorers
"$exe" --capture target/solar-gallery/jupiter.png map 0 30 65 1.3 --focus-body Jupiter
"$exe" --capture target/solar-gallery/saturn-rings.png map 0 24 28 0.7 --focus-body Saturn
"$exe" --capture target/solar-gallery/uranus.png map 0 30 65 1.3 --focus-body Uranus
"$exe" --capture target/solar-gallery/moon-limb.png map 0 30 65 1.8 --focus-body Moon
```

Leave panel capture and profiling environment options unset for standalone
1440 × 900 stills. Linux offscreen Vulkan and Metal use the same command
syntax. The Saturn recipe shows the ring divisions, occlusion and planet shadow. The ring view was verified on Metal.

For the near-surface lunar horizon, replay the local Kestrel mission to a
fixed descent tick and render that state. This view shows the lunar skyline,
cratered foreground and lander near the surface. The capture
freezes the state at the selected tick. The flight replay advances to that
tick before rendering.

```sh
"$exe" --capture target/solar-gallery/moon-horizon.png recording benchmarks/mission/lune.kmr --tick 119000 --camera free 3
```

The tick is specific to the current recording. After regenerating the mission,
choose a descent tick near the surface and inspect the altitude and skyline
before updating this recipe. The camera follows the lander, which occupies
the center of the frame. The static map camera remains useful for globe views.

For visual comparison, see these Cassini photographs from NASA Photojournal.

- [Jewel of the Solar System (PIA17474)](https://science.nasa.gov/photojournal/jewel-of-the-solar-system/) — a natural-color view of the full planet and its broad rings, including their visible shadow. Credit: NASA/JPL-Caltech/SSI/Cornell.
- [A Full Sweep of Saturn’s Rings (PIA11142)](https://science.nasa.gov/photojournal/a-full-sweep-of-saturns-rings/) — a natural-color detail of the rings' contrasting bands and gaps. Credit: NASA/JPL/Space Science Institute.

Check each output is nonempty and that its PNG header specifies 1440 × 900:

```sh
for name in jupiter saturn-rings uranus moon-limb moon-horizon; do
    file="target/solar-gallery/$name.png"
    test -s "$file" || exit 1
    file "$file"
done
```

Verified at source revision `ea7852bbdcdee78aead43853814970c9fd14ae5e`:
ordinary release desktop CLI, Linux SDL offscreen Vulkan / Mesa llvmpipe,
4× MSAA. All four files decoded as nonempty 1440 × 900 PNGs with nonconstant
RGB pixels, and displayed the intended body at MET 00:00:00. The observed
file sizes were Jupiter 623,410 B, Saturn globe 527,306 B, Uranus 602,734 B,
Moon limb 664,904 B. That earlier Linux run used `map 0 30 45 0.7 --focus-body Saturn` for the Saturn globe. It predates the ring pass. The Moon limb image remains a separate globe view.

### Capture a custom craft in flight

Use the same local design file for the assembly, pad and orbit views. The
orbit command takes the destination name before its optional elapsed time.
The camera option can be combined with the craft path.

```sh
RUSTC_WRAPPER= cargo build --frozen --bin astral-explorers
mkdir -p target/solar-gallery
exe=target/debug/astral-explorers
"$exe" --capture target/solar-gallery/arm-bay.png bay --craft examples/inspection-arm.craft
"$exe" --capture target/solar-gallery/arm-pad.png pad --craft examples/inspection-arm.craft --camera free 3
"$exe" --capture target/solar-gallery/arm-orbit.png orbit Earth --craft examples/inspection-arm.craft 1 --camera free 3
```

An unreadable or invalid craft file stops the capture before rendering.


### Capture custom landing legs

Load a craft in the bay or hangar and preview its landing legs at an elapsed
time in seconds. This example writes a disposable design under `target`.

```sh
RUSTC_WRAPPER= cargo build --frozen --bin astral-explorers
mkdir -p target/overhaul
printf '%s\n' 'KSP7 0 ~02F2a~02B5a~02F7a~01B7a' > target/overhaul/custom-legs.craft
exe=target/debug/astral-explorers
"$exe" --capture target/overhaul/custom-legs-12.png bay --craft target/overhaul/custom-legs.craft --legs 1.2
"$exe" --capture target/overhaul/custom-legs-24.png hangar --craft target/overhaul/custom-legs.craft --legs 2.4
```


### Capture custom entry and recovery craft

Use an installed crew and recovery assembly to inspect re-entry and parachute
deployment with the same craft file. Entry defaults to 25 seconds and chute
to 8 seconds. Omitting `--craft` retains the standard scenario for each mode.

```sh
RUSTC_WRAPPER= cargo build --frozen --bin astral-explorers
mkdir -p target/overhaul
exe=target/debug/astral-explorers
"$exe" --capture target/overhaul/friendship-entry.png entry --craft examples/friendship.craft 25 --camera free 3
"$exe" --capture target/overhaul/friendship-chute.png chute --craft examples/friendship.craft 8 --camera free 3
```

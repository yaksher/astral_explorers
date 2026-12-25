# Vale sky checks

From the project root on a Mac with Metal, run

```sh
mkdir -p target
clang -O3 -Wall -Wextra -fobjc-arc -framework Foundation -framework Metal benchmarks/sky/check.m -o target/check-sky
target/check-sky
```

The probe dispatches the production optical table and tests 196 rays. The mask covers 10 m to 300 km, seven elevations relative to the geometric horizon and four solar elevations. The reference integrates each view segment and its sunlight in double precision with 512 midpoint samples each. The check repeats at 256 to estimate convergence. It compares linear single scattering before exposure, sky filtering, stars or clouds. The luminance floor is 0.0001 per unit solar irradiance. Limits are 0.25 stops at p95, 0.02 stops for reference refinement and 0.02 maximum absolute RGB transmittance error.

White noise and weather textures force a solid cloud layer for the same rays. Check that rays ending below the layer and those missing it from space see no cloud. Rays through the full layer should transmit under 2%. This tests shell clipping and extinction independently of the noise pattern.

Three surface checks dispatch the production sky kernel into one-pixel RGBA16Float, RGBA8Unorm and R8Unorm targets. A green swatch viewed from 90 km at noon must retain at least 0.08 more green than red or blue in display space. A 1 km observer looks at a ridge 20 km away along a ray that misses sea level. The shader must match transmittance from 512 reference steps up to the ridge within 0.005. Toggling an opaque cloud behind the ridge should change the sky while leaving the ridge color within 0.001.

From 6.5 km, a ray through the cloud layer hits a 1.85 km peak after 45 km. With clouds off, the foreground optical column is 22.67 km and the entire ray measures 121.19 km. The same 0.005 transmittance limit applies. The green swatch should retain at least 0.06 more green than red or blue. Adding an opaque cloud in front must bring red transmission below 2%. For a visual check, run `ASTRAL_EXPLORERS_CLOUDS=off target/release/astral-explorers --capture target/ridge.png pad --camera free 0.001` and repeat with `ASTRAL_EXPLORERS_CLOUDS=high`. Look for the peaks through gaps in the clouds at the center of the frame.

Three additional rays at 1 km check horizon filtering. Below the horizon the ground hides the far cloud layer. The tangent ray should transmit about half the light, and the ray above the horizon should transmit under 2%.

At the flight camera’s minimum clearance of 0.55 m, 96 rays sweep the azimuth at 0.5°, 1° and 3° below horizontal. Each air column must agree with a 64-step double-precision reference within 0.5%. The terrain shader uses the column to weight haze and shadows, so even a short path with nearly full transmission can cause visible flicker if its estimated length varies with the view.

The ground check samples the production grain on Vale and Lune along three axes. With a 2 m pixel footprint, the mean squared color difference at a 512 m offset must exceed 80% of the average at 384 and 640 m. The old repeating pattern gave nearly zero. With a 3 cm footprint, moving the coordinate origin by one block while sampling the same ground must change RGB by less than 0.001 RMS. To check the appearance, run `cargo run --release -- --capture target/fields.png flight 12 --camera orbital 0.3` and look for repeated clearings to the left of the rocket.

Small squares can survive the 512 m test. For each of four pixel footprints (0.008, 0.055, 0.38 and 2.65 m), sample 6,144 points on a 512-pixel square near the pad. Compare colors two pixels apart along eight bearings. The normalized second and fourth harmonics of the mean squared difference measure alignment along one axis and two perpendicular axes. Keep them below 3.5% and 1% respectively. Require at least 0.008 RGB RMS variation to catch excessive blur. The ground texture is baked once into a separate mipmapped 96³ volume, leaving cloud and water sampling unchanged.

The ascent regression uses the baked 96³ volume and weather cube. It follows 288 grazing directions at eight heights spaced 10 m apart starting at 12.6 km. A second integrator samples the same density with 50 m steps from the eye. High must stay below 0.02 RMS error for transmission and 0.01 for its change between adjacent frames. Balanced allows 0.015 for the change. Fast uses a coarser field and allows 0.16 and 0.015 respectively. Off must transmit exactly 1. The comparison separates real changes in cloud coverage from sampling artifacts.

To catch a repeating grid, sample density at the ends of 31, 37 and 43 km chords on a 604 km sphere. At each of two filter levels, compare mean squared differences over 1,024 azimuths along each planet and formation axis. A repeat makes the 37 km difference smaller than its neighbors. The ratio must exceed 0.85, and distant filtering must preserve broad variation while suppressing detail at 500 m. The probe also straddles every cube edge at weather mip levels 0 and 2. It tracks 6,144 points fixed to the planet to check that weather changes smoothly over a frame, moves over five minutes and joins at the end of a rotation.

## Still PNG structural check

For the static Solar System gallery, validate the read-only 1440 × 900 PNG
envelope using the Python standard library:

```sh
python3 tools/check_gallery_png.py target/solar-gallery/jupiter.png target/solar-gallery/saturn-globe.png target/solar-gallery/uranus.png target/solar-gallery/moon-limb.png
python3 tools/test_gallery_png.py
python3 -O tools/test_gallery_png.py
```

The verifier checks the PNG signature, dimensions, IHDR format, required
chunk ordering, chunk CRCs, nonempty IDAT payload, truncation and trailing
bytes. Inputs are capped at 16 MiB per file, with chunk payloads read in
bounded blocks. It does not decompress pixels or establish whether the
intended body, planetary rings or a lunar surface horizon are actually
visible, and it makes no renderer or timing claim. Inspect the pictures
separately; the Saturn and Moon fallback limitations remain.

## Visual checks

```sh
cargo build --release --locked
target/release/astral-explorers --capture target/horizon.png pad --camera auto 0.001
target/release/astral-explorers --capture target/below.png flight 22
target/release/astral-explorers --capture target/inside.png flight 29
target/release/astral-explorers --capture target/above.png flight 45
target/release/astral-explorers --capture target/low-orbit.png flight 90
target/release/astral-explorers --capture target/limb.png flight 300
target/release/astral-explorers --capture target/dusk.png flight 370
target/release/astral-explorers --capture target/globe.png map 540
target/release/astral-explorers --capture target/fronts.png map 540 20 70 1.4
```

Follow cloud bases through the ascent, check the blue limb against the stars and inspect the terminator. The cloud shell spans 3.1–5.8 km. At startup, four circulation centers curl a noisy pressure field into broken fronts. A 256² RGBA8 cube face stores moisture, relative cloud height and two displacement components. Sampling by direction gives continuous coverage at the poles. The displacement bends the 37 km formation texture so nearby copies have different outlines. The 96³ volume still supplies local billows and 4.7 km erosion on separate axes. Each density sample trades the old 371 km coverage lookup for one cube lookup. Nearby lighting probes reuse that result.

Vale’s rotation supplies a shared clock for flight, the map and shadows. A smooth east-west drift peaks near 10.5 m/s at the equator. Taller clouds move farther relative to the front, changing individual outlines. This visual model repeats once per Vale day, freezes on pause and requires no history during time warp. It does not affect flight physics.

The march skips volume reads outside the local cloud height, clips each step to its own shell interval, uses deterministic midpoints and filters the noise by distance from the eye. On High, spacing grows from 125 to 350 m with the width of a sky texel. The march stops below 1% transmission. High uses three sunward probes for self-shadow. Foreground haze is evaluated at the opacity-weighted mean cloud distance. Ground shadows use the reference sphere. Thin clouds at grazing angles are the hardest case for the bounded step count.

The sky and terrain have different exposure needs. Keep the sky, cloud light and air in front of clouds at the original solar exposure. Over terrain the gain rises from 3 to 14 over 30–130 km of equivalent sea-level air. For low views estimate the density integral along the curved planet’s camera-to-hit chord with Simpson’s rule, then scale each color by its share of extinction. This approximates lighting along the chord. It avoids another ray march per fragment. The estimate blends back into the full column between 18 and 35 km camera altitude.

Vale’s tallest peaks lie below cloud base. Only the near crossing of the cloud layer can block terrain. The march records transmission there and continues through the far crossing for the sky. Both use the same opacity-weighted lighting. The surface texture stores square-root encoded radiance and foreground cloud transmission including ground shadows. The sky has a separate single-channel cloud transmission texture.

The sky pass reruns without history or camera-cut dependencies. At 3456 × 2234 its three outputs are 1152 × 745, about 10.6 MiB together. The static 256 × 128 optical table and noise volume with mipmaps take about 2 MiB together. All six weather faces and their mipmaps add 2 MiB. The main scene stays at drawable resolution.

## Quality and cost

Select **Menu → Clouds** or set `ASTRAL_EXPLORERS_CLOUDS` before launch. These settings control only the cloud layer. All use the same Rayleigh integration, sky texture dimensions, native scene resolution and MSAA.

| Setting | Spacing | Lighting | Median GPU | p95 GPU |
|---|---|---|---:|---:|
| Off | Skip layer | No cloud shadows | 0.92 ms | 0.93 ms |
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
"$exe" --capture target/solar-gallery/saturn-globe.png map 0 30 45 0.7 --focus-body Saturn
"$exe" --capture target/solar-gallery/uranus.png map 0 30 65 1.3 --focus-body Uranus
"$exe" --capture target/solar-gallery/moon-limb.png map 0 30 65 1.8 --focus-body Moon
```

Leave panel capture and profiling environment options unset for standalone
1440 × 900 stills. Linux offscreen Vulkan and Metal use the same command
syntax. The wider, oblique Saturn view is currently a **globe fallback**:
the tested frame shows the planet and its moon orbit guides, but not a
rendered planetary ring system. It should not be used as a rings reference.
An additional visual-only ring-rendering path is needed for that shot.

For visual comparison only, use these existing Cassini photographs from
NASA Photojournal, not screenshots or assets produced by the game:

- [Jewel of the Solar System (PIA17474)](https://science.nasa.gov/photojournal/jewel-of-the-solar-system/) — a natural-color view of the full planet and its broad rings, including their visible shadow. Credit: NASA/JPL-Caltech/SSI/Cornell.
- [A Full Sweep of Saturn’s Rings (PIA11142)](https://science.nasa.gov/photojournal/a-full-sweep-of-saturns-rings/) — a natural-color detail of the rings' contrasting bands and gaps. Credit: NASA/JPL/Space Science Institute.

These linked references are for art review only. They are not rendered
captures, are not validated by the gallery PNG check, and do not resolve
the missing in-game rings shot. No external image is bundled or composited
into the verified Saturn globe capture.

The Moon image is a globe/limb view, **not** a near-surface lunar horizon.
The static world-focused map camera targets the center of the body and
clamps its distance to at least twice the body's radius. This entry does
not provide a surface scenic camera. A future visual-only capture command
that places a camera above the lunar surface at a fixed epoch would cover
the missing horizon shot without advancing the scene.

Check each output is nonempty and that its PNG header specifies 1440 × 900:

```sh
for name in jupiter saturn-globe uranus moon-limb; do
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
Moon limb 664,904 B. This is still-image validation only, not a timing or
physical GPU qualification. The two fallback views do not satisfy the
missing rings and surface-horizon references.

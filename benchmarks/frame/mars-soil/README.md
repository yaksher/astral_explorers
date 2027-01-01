# Close views of Mars

`51-mars-soil` · In **Esc → Debug → Free Cam**, close the menu, press **M** and **J**, then choose **Mars**. Press **M** again for the flight view. Fly toward the lit surface with **W**, slowing with the scroll wheel and then **1** for 1 m/s. Drag to look across the ground and use **A/D** to check that the ridges stay put. The [camera controls](../../../README.md#fly-the-debug-camera) also support a keyboard or touch screen.

The [terrain shader](../../../native/terrain.metal) uses the same Mars pigment, TES brightness and polar coverage as the globe. The wind direction is an artistic choice fixed to the rotating body. The rock and sand change the color seen from a few metres above the ground. The terrain height, collision surface, atmosphere, shadows and crater model stay as they were.

## Metal comparisons

In every pair the **left** image uses the stock shader from `ef21a49a`. The **right** image uses the new material. These JPEGs are previews. The [comparison](compare.py) reads the full RGB values from the original 1024 × 640 PNGs. It requires an exact match for the five controls, full ice and the inner 160 × 160 pixels of the crater.

**Plains** · Looking across a bright plain at 1.25 m, a second site under lower light at 1.6 m, then straight down from 7 m.

![Three paired views of the original plains and wind ripples](plains.jpg)

**Exposed rock and approach** · A canyon slope at 6 m, the bright plain at 45 m and a 2.5 m radius impact scar from 8 m. The dark glass in the centre and pale ejecta cover the new material.

![Paired slope, descent and impact scar](slope.jpg)

**Continuity and frost** · The first two rows show a 1.44 cm camera shift through a 512 m origin boundary. The final rows show partial frost at 79° N and a fully ice-covered site at 81.1° N.

![Paired views at each side of the coordinate wrap and two polar sites](seam.jpg)

**Controls** · Night, Mars at 2.4 km, Earth, the Moon and Mercury.

![Pairs of unchanged night, far and non-Mars views](controls.jpg)

## Work per fragment

- The wind phase advances by 24, −16 and 72 whole cycles over a 32 m shift along X, Y and Z. The same phase therefore meets across a 512 m eye wrap. Existing field, patch and grain values bend and interrupt the crests. The base spacing where the wind lies tangent to the surface is about 41 cm.
- Daylit Mars flight fragments closer than 360 m and finer than 24 cm per pixel can use the material. Its distance fade starts at 120 m. Ripple contrast fades from 3.8 to 11 cm per pixel. The rock relief fades from 3.5 to 14 cm. Full ice, the dark side and the interior of an impact keep the original shading.
- Smooth plains use the existing seven grain lookups plus arithmetic, including one sine and one cosine. The exposure blend follows the sine of the local slope with noise from two existing layers. Where stone contributes and the footprint is under 14 cm, **one extra clump lookup** samples up to 5 cm toward the Sun. Height differences between the two samples shade the fractured faces. Both use the same input coordinates apart from the offset, so the longest dependent chain remains five lookups.
- No new texture, sampler, atlas, buffer, draw or simulation input. In the mixed and other-world SPIR-V fragments the number of static image sample instructions went from 63 to 64 for the 3D texture and 150 to 154 for the MoltenVK array path. The extra instructions in the latter cover the two slices at each of two mip levels. The specialized Earth and Moon variants kept their original sample and branch counts. These are static counts. There was no timing run.

## Reproduce

Use a stock and a candidate desktop executable with matching KFR formats, plus the candidate desktop test binary. Follow [the shared Cargo instructions](../../../AGENTS.md#share-cargo-build-artifacts) and pin each executable before reusing the target. For the test binary use `cargo test --frozen --no-run --bin astral-explorers`. The [fixture](views.rs) makes a private in-memory scene and calls the ordinary Free Cam terrain path. Only the cut case injects an impact into its fresh terrain journal.

From the repository root set `STOCK`, `GAME` and `TEST` to absolute paths of the three pins. Use a fresh output directory for each run. The following procedure needs ImageMagick 7 and Python 3.10 or newer.

```sh
set -eu
out="$PWD/dist/51-mars-soil-repeat"
mkdir -p "$out/home" "$out/tmp" "$out/control" "$out/final"
export HOME="$out/home" TMPDIR="$out/tmp"
export XDG_DATA_HOME="$HOME/data" XDG_CACHE_HOME="$HOME/cache" XDG_CONFIG_HOME="$HOME/config"
export XDG_STATE_HOME="$HOME/state"
unset ASTRAL_EXPLORERS_PROFILE ASTRAL_EXPLORERS_RECORD_FRAME ASTRAL_EXPLORERS_PANEL
"$TEST" platform::mars_soil terrain_capture:: free_cam::tests:: spatial::observer:: \
    platform::t08_replay_reuses_the_final_arrays_without_game_or_font_callbacks \
    platform::metal_contract::t08_centimeter_motion_near_lune \
    ground_grain_tracks_a_fixed_site_across_camera_wraps_on_all_bodies platform::terrain_maps::
ASTRAL_SOIL_VIEWS="$out/views" "$TEST" --ignored --exact platform::mars_soil::export
export ASTRAL_EXPLORERS_VERIFY_REPLAY=2
for input in "$out"/views/*.kfr; do
    name="$(basename "$input" .kfr)"
    "$STOCK" --replay-frame "$input" "$out/control/$name.png"
    "$GAME" --replay-frame "$input" "$out/final/$name.png"
done
python3 -B benchmarks/frame/mars-soil/compare.py "$out/control" "$out/final"
clang -O3 -Wall -Wextra -fobjc-arc -framework Foundation -framework Metal \
    benchmarks/sky/check.m -o "$out/check-sky"
"$out/check-sky"
python3 -B -W error tools/test_terrain_vertex_scene.py
for target in linux macos; do
    CARGO_CFG_TARGET_OS="$target" python3 -B tools/vulkan_shaders.py "$out/$target" glslangValidator
    for f in "$out/$target"/*.spv; do spirv-val --target-env vulkan1.0 "$f"; done
done
```

The [Metal probe](../../sky/check.m) compares 1,024 fractional positions per axis at 1.2 cm per pixel. Each sample is represented in both neighbouring eye blocks. It also compares RGB differences across 15 cm steps parallel and perpendicular to the projected wind. The along-wind to crosswind RMS ratio must exceed 1.4 on the plain and stay below 1.35 on the slope. See [the verification log](../../../tracker/51.md#wind-ripples-and-exposed-rock-on-mars).

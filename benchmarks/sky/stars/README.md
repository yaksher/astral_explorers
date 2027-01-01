# A single sky in flight and on the map

`51-space-stars` compares the published `0d54a4b1` game with the change in
[scenery.metal](../../../native/scenery.metal). These are native Metal
readbacks of the same frame packets. All crops keep the original pixel scale.

| View | Original | Candidate |
|---|---|---|
| Looking along +X, former hemisphere split across the middle | ![Original split](split-original.png) | ![One star field](split-candidate.png) |
| Earth orbit at 180 km | ![Earth](orbit-original.png) | ![Earth](orbit-candidate.png) |
| Moon orbit at 100 km | ![Moon](moon-original.png) | ![Moon](moon-candidate.png) |
| Earth map, lit limb | ![Day](bright-original.png) | ![Day](bright-candidate.png) |
| Earth map, opposite limb | ![Night](dark-original.png) | ![Night](dark-candidate.png) |

The former field sampled independent discs on either side of inertial
`z = 0`. A blue noise layer covered even directions far from any planet.
The full-resolution background fragment now samples 12,019 fixed directions
on a thin spherical shell. Flight, the proving ground and the map use the
same inertial axes as the rings. The lens projects each point into drawable
pixels. Point width varies with brightness and drawable height, with a
minimum Gaussian width of 0.56 px. Camera position and time never enter the
catalogue. There are no face textures or clock-driven twinkles.

Empty space starts black. The Sun, the ring planes, atmospheric extinction
and scattering still contribute along their own rays. Flight retains the
altitude fade for atmospheres with positive depth. A zero-depth world
cannot suppress stars via a division by zero. The separate hangar and the
solid diagnostic background for isolated terrain captures are unchanged.
Cloud reconstruction, aurora and settlement lighting are outside this change.

## Reproduce

On arm64 macOS, use a frozen original desktop executable for `old`. Set
`metal` and `vk` to separate pins from `cargo build --frozen --release`
and `cargo build --frozen --profile play --features vulkan` respectively.
Follow the [shared target instructions](../../../AGENTS.md#share-cargo-build-artifacts)
and the [MoltenVK setup](../../../native/vulkan/README.md#test-on-macos-with-moltenvk).
Run at the repository root with Python 3.13, NumPy and Pillow.

```sh
out="$PWD/dist/51-space-stars-repeat"
mkdir -p "$out/home" "$out/tmp"
export HOME="$out/home" TMPDIR="$out/tmp" XDG_DATA_HOME="$out/home/data"
export XDG_CACHE_HOME="$out/home/cache" XDG_CONFIG_HOME="$out/home/config"
python3.13 -B benchmarks/sky/stars.py "$metal" "$out/metal"
"$old" --replay-frame "$out/metal/yaw-0.kfr" "$out/split-original.png"
SDL_VIDEODRIVER=offscreen SDL_AUDIODRIVER=dummy \
  python3.13 -B benchmarks/sky/stars.py "$vk" "$out/vk"
python3.13 -B benchmarks/sky/limb_check.py "$metal"
ASTRAL_EXPLORERS_PANEL=1 python3.13 -B benchmarks/sky/limb_check.py "$metal"
"$metal" --mission
```

[The check](../stars.py) writes KFR v25 frames without foreground geometry.
It enumerates the entire seeded shell in double precision, projects each
point from the camera basis and scatters its finite footprint. This bypasses
the shader’s local search and per-ray distance calculation. The first
original view failed with zero pure black pixels and 248/255 peak channel
error. On both Metal and SDL3 Vulkan through MoltenVK, every channel of
all 29 views matched the reference within 1/255. Across backends only 23
channels differed, by one. Each build also passed the following checks.

* Eight yaw views, both poles and the direction (1, 1, 1) cover the old
  split, cube edges and a corner. A full 360° turn changed two channels by
  one code value due to the nonzero sine in the input. An exact repeat
  matched byte for byte.
* A pitched and rotated flight view and its map equivalent agreed within
  one code. Translating the flight eye by (10, −20, 10) million metres
  left every pixel unchanged.
* Eight pans of approximately 1/8 px at the optical axis moved bright
  points smoothly. Among 38 isolated bright stars, the largest range of
  summed RGB over the nine samples was 1.013% of its mean. The peak step
  in the central 384 × 384 region was 30/255. The 384² and 1536² views
  also passed the projection check.

Use the unmodified camera and Balanced clouds for the game views.

```sh
compare_sky() {
  name="$1"
  shift
  ASTRAL_EXPLORERS_RECORD_FRAME="$out/$name.kfr" \
    "$old" --capture "$out/$name-original.png" "$@"
  "$metal" --replay-frame "$out/$name.kfr" "$out/$name-candidate.png"
}
compare_sky orbit orbit Earth 0
compare_sky moon orbit Moon 0
compare_sky bright map 0 20 70 1.4 --focus-body Earth
compare_sky dark map 0 200 110 1.4 --focus-body Earth
compare_sky globe map 0 20 70 2.25 --focus-body Earth
compare_sky sun map 0 --focus-body Sun
compare_sky rings map 0 31 68 1.2 --focus-body Saturn
compare_sky pad pad
ASTRAL_EXPLORERS_PANEL=1 compare_sky orbit-panel orbit Earth 0
```

The flight crop rectangles (left, top, width, height) are (235, 125, 634,
420) and (239, 155, 667, 380). Both map crops use (200, 152, 421, 318).
In the open-sky rectangle (32, 240, 388, 301), the median RGB changed
from (7, 11, 20) in Earth orbit and (5, 9, 17) in Moon orbit to (0, 0, 0).
Of 116,788 pixels, 115,511 and 115,521 respectively became pure black.
The two map views had 115,546 and 115,653 black pixels. Vulkan matched
both flight rectangles exactly and each map rectangle except for one
channel by one code. The central rectangle (602, 275, 239, 230) on the
two Earth maps, Sun and Saturn matched the original Metal RGB exactly.
The entire pad PNG was byte-identical.

## Lens extremes and work per pixel

In flight, hold **Option** on macOS or **Alt** elsewhere with **=** or
**+** to widen the vertical field of view. From the default 60° the
[flight controls](../../../src/flight_orbit.rs) add 5° per second up to
160°. The modifier with **−** narrows it to 20°. Modified scrolling also
changes the lens. Double-click the middle button to recenter and reset to
60°. Ordinary scrolling changes eye distance.

The three 768² neutral frames look in the same direction. Compare the
central 128 × 128 pixels at [20°](fov-20.png), [60°](fov-60.png) and
[160°](fov-160.png). Respectively 44, 439 and 9,737 pixels have any
nonzero channel. The narrow view sees few stars. The wide rectilinear
lens projects many more directions onto the centre than the edges. To
limit crowding, the shader fades unresolved points there. The brightest
central channel at 160° was 66/255, against 228/255 at 60°. The wide
view still has a visible concentration of faint stars.

The check counts cell visits per full-resolution fragment on a centred
lens at yaw 17° and pitch 22°. Each visit computes a seed and checks shell
membership. Only points inside the projected footprint need a Gaussian.
These are CPU counts from the loop limits, independent of GPU timing.

Each entry shows the first spherical search (`b5324d6c`) followed by the
tighter per-axis search. The original blue background used a different
algorithm. The new search trades one scalar square root for three
component square roots. Fewer visited cells alone do not establish a
speedup.

| Drawable | Vertical lens | Mean | p99 | Peak | Bound |
|---|---:|---:|---:|---:|---:|
| 1440 × 900 | 20° | 4.291 → 2.763 | 8 → 8 | 8 → 8 | 8 → 8 |
| 1440 × 900 | 60° | 4.721 → 3.687 | 8 → 8 | 8 → 8 | 8 → 8 |
| 1440 × 900 | 160° | 8.127 → 6.906 | 48 → 36 | 125 → 80 | 125 → 100 |
| 3456 × 2234 | 20° | 4.251 → 2.600 | 8 → 8 | 8 → 8 | 8 → 8 |
| 3456 × 2234 | 60° | 4.435 → 3.150 | 8 → 8 | 8 → 8 | 8 → 8 |
| 3456 × 2234 | 160° | 5.796 → 4.828 | 18 → 18 | 64 → 48 | 64 → 48 |

Let R be the screen ray length and S the filter support in pixels, at
most 4% of R. The old search used the same half-width
`hypot(0.31, 41 S/(R−S))` along all axes. A star within S makes an
angle θ to the ray with `sin θ ≤ S/R`, since the distance from the
screen sample to the line through that star is at most S. Shell radii
lie between √1576 and √1624. The component along the ray therefore lies
between `√1576 √(1−0.04²)` and √1624, within 0.34 of 40. The transverse
component has length at most `D = 40.31 S/R`. Projecting both onto each
coordinate axis gives the conservative half-width
`b = 0.34 q + D √(1−q²)` for absolute unit ray component q.

Each axis visits at most `ceil(2 b) + 1` cells. The largest D occurs at
the optical axis. The unconstrained maximum of b is `hypot(0.34, D)`,
but at least one q is ≥ 1/√3. On that axis at 160°, b is at most
1.441 for 900 rows or 0.987 for 2234 rows, limiting the product to
5 × 5 × 4 or 4 × 4 × 3. The general bound at smaller sizes remains
5³ = 125. The actual 60° Earth orbit packets averaged 3.699 and 3.161
cells at ordinary and panel resolution, both peaking at eight.

The tighter search kept all 46 Metal and 37 MoltenVK PNGs byte-identical
to the first search on their respective backends. Metal used the same
frame renderer with the concatenated candidate shader supplied at load
time. Vulkan used a fresh play build. Both include the 29 neutral views.
To repeat the additional 160° pan, use `f = 384 / tan(80°)`, pitch 22°
and yaw `17° + atan(i / (8 f))` in the 768² neutral view for i = 0…8.
Both Metal searches agreed exactly throughout. All three runs matched the
reference within one code. The largest single step in the central
128 × 128 pixels was 13/255. The crowded centre at 160° is unchanged.

These checks cover offscreen images on one Mac. Window presentation,
other Vulkan drivers, GPU cost and full T08 qualification remain open.

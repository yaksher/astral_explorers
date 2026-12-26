# Static chart sky cache: weather phase

Base: `386507881ab714a4853fda4927492d9c35703382` (weather update
`6d3d99b`). Scope: the three skyView display textures for a fixed chart
camera. This is a host cache identity change, not a shader, terrain,
simulation, or weather-motion change.

## Why this equivalence is safe

The full 92-float scene comparison previously invalidated on every change
of the 48-day weather phase at word 7. In the chart shader, word 2 is
exactly 2, word 42 contains the packed atmosphere key (bits 0–6 are
style, 7–14 are body identity), and word 30 is the cloud preset.
For the existing shader source:

* `skyView` returns the empty field on the same camera/ray exclusions
  as before. On a non-Earth atmosphere style, its haze branch returns
  **before** the only direct read of weather phase (`cloudWind(s[7])`).
  This branch, including chart daylight, does not read phase.
* For Earth with CloudsOff, `marchClouds` returns fixed direct,
  ambient and distance 0, transmission and foreground 1, before
  sampling weather. The opacity-dependent composition and both cirrus
  paths are skipped; the computed wind is unused. Clear air, eclipse
  lighting, and the three stored fields therefore depend on the same
  remaining words, not phase.
* Fast, Balanced and High Earth clouds retain every word. The separate
  surface cloud shadow path receives the original scene; it is not
  altered. No non-chart input gains a new equivalence.
* Reject unknown styles, fractional/out-of-range selectors and presets,
  invalid phase, nonfinite scene values and any remaining word change.
  Exact existing identity remains the first shortcut. Development
  shader builds retain exact identity only, because a modified shader
  can introduce another dependency. Both host callers retain the old
  resize, force/replay, validity, memory-lifetime and failed-producer
  rules. The cached key is the scene that actually wrote the textures;
  switching style/preset, or changing camera/illumination or any other
  word, rebuilds normally.

The source reasoning covers the current shaders, not any arbitrary
replacement. The original shader bytes are unchanged, SHA-256:

* `native/clouds.metal`:
  `3dea74e69a03baa110c20e29812b94b8401f5c6d3ed3dcb58a22e12cdf15147a`
* `native/sky.metal`:
  `b3784b40a666ef30d4c9438eeb21b2b8a450faca69d0aa4b5f1fdbb5cbda57c2`

If future shader changes introduce another read of phase in either
qualified branch, this helper must be revisited. No shader precision,
texture layout, queue scheduling or resource ownership changed.

## Host-independent qualification

From the repository root (ordinary C11 compiler, no game build or
graphics SDK):

```sh
src=benchmarks/sky/qualification/weather-cache/key_probe.c
cc -std=c11 -O2 -Wall -Wextra -Werror -pedantic "$src" -o /tmp/weather-key
/tmp/weather-key
cc -std=c11 -O2 -Wall -Wextra -Werror -pedantic \
   -DASTRAL_EXPLORERS_DEV_SHADERS "$src" -o /tmp/weather-key-dev
/tmp/weather-key-dev
cc -std=c11 -O2 -Wall -Wextra -Werror -pedantic \
   -fsanitize=undefined "$src" -o /tmp/weather-key-ubsan
/tmp/weather-key-ubsan
```

Debian GCC 14.2.0 passed all three. The [receipt](receipt.txt) covers
131,072 packed-key/preset combinations in both directions, all 91
remaining words (single-bit changes, including signed zero), 22 invalid
inputs, and six 180-frame synthetic chart sequences. The Moon, Mars,
and Earth-Off controls have *only* phase change; modeled sky dispatches
per sequence fell from 180 to 1. Fast/Balanced/High Earth controls
remain 180. The development build also remains 180 for all cases.
At a 1440×900 drawable with the existing half-size sky field, this is
179 avoided dispatches of a 720×450 field, i.e. 57,996,000 logical
sky-field texels per qualifying synthetic sequence. These are
**predicate-driven dispatch counts**, not actual driver/GPU timing
or measured allocation savings.

Offscreen checks on macOS compared six static chart views against forced
recomputation. All three sky fields and the final images matched byte for
byte on Metal and Vulkan with MoltenVK. [Integration results](../../../../tracker/51.md#static-chart-weather-cache)

For qualification on other devices, repeat those comparisons and include
camera and lighting changes, resize, replay and shader-generation controls.
Measure real dispatch counts and GPU frame timing. Changes to the camera,
atmosphere or lighting can invalidate the cache during normal map use.

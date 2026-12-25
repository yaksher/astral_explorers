# Current production flight packet profile

Baseline a64eefc, Linux x86-64, release Rust 1.95.0, AMD EPYC 9V74
shared VM. The existing civilian-profile diagnostic uses real
`Game::render → Host::draw` callbacks at 1440×900. Added three isolated
cases: `ground-view` (stock pad), `coast-view` (stock orbital craft),
and `map-nav` (same coast with ordinary key-driven yaw and zoom).
These publish one normal fixed flight boundary before drawing; the
existing ascent and moving map advance fixed control ticks. No GPU
work is included in packet time.

```sh
cargo build --frozen --release --features civilian-profile --bin astral-explorers
for scene in ascent map coast-view ground-view map-nav; do
  target/release/astral-explorers --profile-civilian "$scene"
done
```

[Initial CPU rows](baseline-cpu.csv.gz) (360 warmed samples per scope,
one process per scene) and [self-PC samples](baseline-symbols.txt) (three
fresh processes per scene, which include cold starts) identify targets,
not matched speedups. First exploratory batch ran pinned to core 8 but
the shared environment was active.

| Scene | Packet thread CPU median / p95 (ms) |
|---|---:|
| Flight ascent | 5.282 / 8.519 |
| Moving ascent map | 2.338 / 5.142 |
| Fixed pad | 0.053 / 0.098 |
| Fixed orbital pilot | 0.059 / 0.156 |
| Fixed orbit, navigating map | 2.316 / 6.969 |

Terrain remains the leading packet cost in pilot flight and moving
orbital map: 863/1829 observed ascent PCs in `Observer::visit`, and
319/923 navigation PCs there. The important *non-terrain* ascent-map
paths are aerodynamic/force/clearance calculations in fresh atmospheric
predictions (`Panel::resolve`, `Air::force`, `Arc::advance_probed`),
not the authoritative control tick alone. Do not elide fresh predictions
to improve a rendering number; that would change the displayed path.
Fixed pad/coast warm packets are far smaller because terrain caches can
be reused. Flight-only HUD skin geometry is visible in the smaller PC
samples (`skin::bezel`, `Canvas::quad`), but cold terrain generation
dominates those fresh-process counts.

For sampling use the existing PC probe and pass `--case ground-view
--case coast-view --case map-nav` to `pc_summary.py`; file prefixes now
require a numeric run suffix so `map1.pc` and `map-nav1.pc` are not
accidentally combined.

## Native transfer-buffer turnover (experiment, not adopted)

A creates a fresh upload transfer buffer for each batch and releases it
after encoding. B retains a staging buffer in each frequently updated
HUD shape/glyph, pose and effect slot, maps with SDL's cycle flag true,
and rewrites the entire referenced range; static assets and terrain,
trees and sprites keep the old lifetime. Capacity rises only at a new
high-water mark, with old buffers released through SDL's safe deferred
release. The tradeoff is retaining those four slots until renderer
destruction, rather than allocating them every frame. No simulation,
packet schema or shader change.

The production tree contains the counters and results. The experimental
B renderer was discarded. The following Linux procedure requires a saved
experimental executable to recreate the original comparison.

For A/B, save each release executable separately. Capture ordinary pad,
one-second flight, orbit and map at 1440×900, then use the same A packet
for eight serial byte-verified readbacks. Use Vulkan llvmpipe on Linux,
SDL offscreen, one worker and the same logical CPU, 1× MSAA and validation
requested. For example:

```sh
d=benchmarks/spaceplane/hotpaths
cc -O2 -fPIC -shared -I"$ASTRAL_DEPS_ROOT/include" "$d/count_upload.c" -ldl -o target/count-upload.so
taskset -c 8 python3 "$d/native_pairs.py" target/before target/after target/native-pairs \
  --preload target/count-upload.so
```

Three interleaved AB/BA/AB blocks, two discarded warmups, six retained
frames/block = 18 observations per variant per scene. Two independent
captures in each scene matched full KFR and PNG byte for byte, and all
192 timed replay repetitions matched the captured PNG. [Host wall
measurements](native-timings.csv), nearest-rank p50 / p95 ms:

| Scene | A through submit | B through submit | A verified total | B verified total |
|---|---:|---:|---:|---:|
| Ascent | 5.627 / 15.825 | 4.238 / 15.175 | 1646.596 / 1859.281 | 1633.278 / 1743.366 |
| Coast | 2.394 / 9.568 | 4.427 / 17.078 | 976.714 / 1176.177 | 958.556 / 1185.526 |
| Pad | 3.558 / 12.142 | 4.035 / 18.913 | 1571.531 / 1828.146 | 1569.290 / 1936.827 |
| Map | 2.353 / 9.341 | 1.413 / 57.416 | 391.557 / 525.907 | 459.229 / 586.304 |

These short software-rendered samples are mixed and too noisy to establish
a latency or FPS improvement. In particular, six-frame paired block
medians disagree within scenes. No change in rendering quality is used.
The experiment demonstrates **materially fewer SDL transfer create/release
calls**, confirmed separately with the optional Linux interposer, but the
latency and retention tradeoff did not justify adopting the staging change:

| Scene | Create calls A → B | Release calls A → B | Map calls A → B |
|---|---:|---:|---:|
| Ascent | 47 → 26 | 47 → 26 | 54 → 54 |
| Coast | 39 → 18 | 39 → 18 | 46 → 46 |
| Pad | 39 → 25 | 39 → 25 | 46 → 46 |
| Map | 28 → 14 | 28 → 14 | 35 → 35 |

[Raw API counts and caller CPU time](transfer-calls.csv) include setup,
eight reads and cleanup, and are not Vulkan driver allocation counts.
Caller CPU time in these few calls is small and varies; timings are
separate from the interposer to avoid its overhead. Mesa llvmpipe
25.0.7, LLVM 19.1.7, CPU device. Hardware-GPU performance and
presentation stalls remain unqualified.

## Fixed flight instrument rim candidate

The pilot instrument rims repeatedly evaluate identical angular subdivisions,
lighting and colors. Cache the fixed local-coordinate strips once. Their
translations, Canvas transform, UI scale, vertex order, triangles and
dynamic fills still follow the original path. Five fixed rim tables use at
most roughly 61 KiB of strip data; no viewport-sized mesh or image cache.

Two matched runs compare the exact same native upload implementation in
both variants, changing only the Rust rim generation. Initial AB/BA/AB
and independent confirmation BA/AB/BA/AB/BA; 30 warmup and 360 retained
samples per fresh process. [Raw paired packet readings](hud-pairs.csv.gz).
The second series used 1,800 warmed samples per variant per scene and
lower CPU times overall (the host's workload/frequency varied between
series). CPU p50 / p95 in ms:

| Scene | First A | First B | Confirm A | Confirm B |
|---|---:|---:|---:|---:|
| Pad, fixed | 0.0889 / 0.1136 | 0.0694 / 0.0969 | 0.0537 / 0.0963 | 0.0491 / 0.0734 |
| Orbit, fixed | 0.0887 / 0.1188 | 0.0768 / 0.1061 | 0.0588 / 0.0982 | 0.0542 / 0.0830 |
| Map navigation | 2.0938 / 7.3083 | 1.9751 / 7.0134 | 1.5505 / 5.6050 | 1.5932 / 5.6306 |
| Moving ascent | 6.2737 / 9.0834 | 6.4117 / 9.1048 | 5.0913 / 7.4453 | 5.2788 / 8.1148 |
| Moving ascent map | 2.1308 / 4.6686 | 2.2865 / 4.4788 | 1.8840 / 3.8923 | 1.7924 / 3.7400 |

Fixed pad and orbit improved in median and p95 **every one of the eight
paired blocks**. On confirmation the fixed-view median gain is only about
4.6 µs each. The larger first-series differences should not be projected
onto all flight views. Ascent and camera-navigation timings vary and show
possible modest regressions; moving ascent-map median regressed in the
first set and improved in the second. No reliable moving-frame speedup
or consistent regression is established. All moving ascent/map simulation
end-state lines matched exactly. These times are packet CPU, not GPU or FPS.

For the rim comparison, use the same revision and
`benchmarks/spaceplane/cpu.rs` in both checkouts. The original baseline
lacks the three added profile modes. Restore just `src/instruments/skin.rs`
from the pre-change revision for A. Build both with
`--features civilian-profile` and run with fresh output directories.
On macOS omit `taskset -c 8`.

```sh
taskset -c 8 python3 benchmarks/spaceplane/hotpaths/view_pairs.py A B target/hud-first
taskset -c 8 python3 benchmarks/spaceplane/hotpaths/view_pairs.py A B target/hud-confirm \
  --order BA --order AB --order BA --order AB --order BA \
  --case ground-view --case coast-view --case ascent --case map --case map-nav
```

The final production branch omits the native staging experiment. The
HUD-only candidate passed all 20 desktop instrument tests via
`cargo test --frozen --bin astral-explorers instruments:: -- --test-threads=1`.
The new test verifies every output coordinate bit and color at varied
screen sizes, centers and a nonidentity Canvas transform.

Final release with the original Vulkan C host: fresh-process
1440×900 4× MSAA captures of pad, coast (orbit Vale at 1 s), stock ascent
at 1 s and map at 1 s matched both full KFR and PNG bytes against A.
The validation log contained no Vulkan validation errors. Both
`--mission` outputs also matched byte for byte, with the current model's
stock Lune landing at T+22231.4 s, fuel 25.2%, surface contact 1.51 m/s
and peak 4.69 g. These check actual capture/mission entry points on
llvmpipe, not physical display performance.

# Static assembly editor callback

**Done** · Retain exact committed parked layouts in the measured favorable
few-group regime and avoid per-piece temporary local arrays for simple
loose stock civilian pieces. Profile and time real production editor
callbacks after all previous delivered editor optimizations.

Exact combined local base `72e4b44d62ab64f36109bf1fc3eb435982c9b7b3`
(current main `c10334c` with previously delivered primary passes 3–5
applied; optional terrain pass 5 excluded). No prior held-part,
thumbnail, filter, terrain or native renderer work is replaced.

## Diagnostic and profile

```sh
cargo test --release --locked --no-run --bin astral-explorers
taskset -c 3 <release-test-binary> civilian_static_assembly_frames --ignored --nocapture --test-threads=1
# Single-case exploratory profile without per-frame hashing/printing:
ASTRAL_EDITOR_STATIC_CASE=many-parked ASTRAL_EDITOR_STATIC_PROFILE=1 \
  taskset -c 3 gprofng collect app -p 1 -o scene.er <release-test-binary> \
    civilian_static_assembly_frames --ignored --nocapture --test-threads=1
python3 benchmarks/editor-static/compare.py base1.log opt1.log base2.log opt2.log base3.log opt3.log --raw samples.csv.gz --ends ends.csv
```

For the baseline, copy the `static_scene_performance` module and omit
`civilian_parked_native_capture`, which uses the new cache. Run the
same CPU test on both builds. It drives the real `Game::render` callback,
retained model/frame and thumbnail begin/finish as the desktop host.
Stock VAB and hangar, small parked stack, a 514-active/513-parked
stack at rest and during right-drag orbit, 512 individual loose pieces
beside one active tank, 194-active/193-parked with 32 braces, and a
1,026-active-part mass-marker view. It requires no design edits or
hardware mesh revision changes during the timed static frames.
24 warmup frames, then 360 current-thread CPU/wall samples. Outside
the measured intervals it hashes all scene bits, UI vertices and labels,
revisions, and once at the end all hull position/normal/color/tag bits
and ordered indices plus thumbnail pixels. Profile mode runs 3,000
callbacks without per-frame printing/hashing or the final large-mesh hash.

Four exploratory GNU gprofng 1 ms profiles on CPU 3 included cold setup
and warmed callbacks. Parked-layout traversal accounted for 11.21%
inclusive sampled CPU for one large parked stack (107 ms total sampled)
and 17.33% for many separate groups (75 ms). Braced parked work also
sampled brace point transforms/filter traversal (87 ms total). The mass
marker profile (151 ms) identified its own transform/mass work, but is
an unchanged control in this pass. [Sampled function summaries](profile-summary.txt).

A narrow same-process probe of the exact baseline library's parked
layout-only work, alternating full local layout construction against
a retained array guarded by full Craft equality, found a useful
one-large-group reduction (roughly 13.5 to 7 µs) but a regression for
512 separate groups (26 to 46 µs). This is an exploratory layout
probe, not a release callback result. Consequently the retained scene
cache is deliberately gated to the few-group regime; a large
collection of individual pieces never incurs that equality scan.

## Scope and invalidation

The normal committed bay draw retains one complete Craft snapshot,
one parked+active instance vector and resolved braces for a qualifying
assembly (at most 32 parked groups and 16,384 active+reported parked
members, with at least 16 parked and an average of at least four
members per group unless braced). The full design key is exact
structural equality, and the view key consists of the actual f32 tip
coordinate bits consumed by the old parked layout. Whenever those
change it runs the original parked layout function. A plain active
suffix is copied fresh each frame; the brace result is retained only
when the active instance geometry also compares exactly. Its initial
order/physical remapping is the original `spatial::design_struts`
iterator, not an approximation. Small, no-parked, many-group and
oversized assemblies retain the original draw path; the cache drops
its old layout when bypassed.

Separately, a single-piece local stack with no rings/root traversal
and a stock civilian model has exactly one neutral local layout
instance. Construct it directly with the existing layout initializer
and the same floating-point position arithmetic rather than allocating
a temporary one-element vector per group. All other groups use the
original full local layout. The many-separate-pieces diagnostic
measures this direct path independently with the retained cache
disabled. No physical simulation, saved design encoding, contact or
native render ABI is changed.

## Paired release results

Linux x86-64, Rust 1.95 release, 1340×850 logical viewport at 120% UI
scale, CPU 3 pinned during timing; other heavy builds/timing were held
outside the measured window. Five fresh alternating process pairs.
All ten processes matched exact callback/final-hull digests, active/parked
counts and static mesh revisions. Primary metric is current-thread CPU,
median of run medians and nearest-rank p95s, milliseconds.

| Scenario | Baseline p50/p95 ms | Optimized p50/p95 ms | Median speedup |
|---|---:|---:|---:|
| Stock VAB | 0.03976 / 0.06653 | 0.03977 / 0.06441 | 1.00× |
| Stock hangar | 0.02994 / 0.04713 | 0.02990 / 0.04244 | 1.00× |
| Small parked stack | 0.02988 / 0.05613 | 0.02984 / 0.04468 | 1.00× |
| 514+513 parked stack | 0.09064 / 0.15083 | 0.08350 / 0.13483 | 1.09× |
| Same stack, camera orbit | 0.09039 / 0.12474 | 0.08368 / 0.14719 | 1.08× |
| 512 individual loose pieces | 0.05786 / 0.08617 | 0.04040 / 0.06235 | 1.43× |
| 194+193 parked, 32 braces | 0.05999 / 0.09079 | 0.05149 / 0.07953 | 1.17× |
| 1,026-part mass marker (control) | 0.14905 / 0.24938 | 0.14529 / 0.21299 | 1.03× |

The direct singleton path (cache disabled in 512-group case) gives
the largest actual saving, 17.46 µs median. The retained few-group
cache saves 6.7–8.5 µs on the large stack/orbit/braced scenarios.
Stock and small layouts are effectively unchanged. The orbit tail
varied across runs, including one optimized p95 of 0.390 ms; no
improved tail is claimed for that case. These are warmed editor
callback CPU times, not FPS, GPU upload or presentation savings.

[Raw paired frame samples](samples.csv.gz) ·
[exact end states](end-states.csv).

The independent one-piece headless library oracle passed (1 targeted
test, 589 filtered out) on a single-job optimized dev build without LTO:

```sh
CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_LTO=false \
CARGO_PROFILE_DEV_CODEGEN_UNITS=16 cargo test --locked --no-default-features --lib \
  direct_loose_stock_piece_matches_full_local_layout_bits -- --nocapture
```

It compares the original full local layout against the direct path for
every stock civilian part and multiple pose, turn, position and signed
zero inputs. Both release desktop retained-scene oracles also passed,
comparing every visible instance geometry bit and original ordered
brace anchor/slot against fresh layouts through moves, tip shifts,
design replacement and independently changed active report data.

Full release desktop binary suite: 343 passed, 25 ignored, one
pre-existing failure in `countdowns_use_reachable_events_and_recompute_during_ascent`
(`trajectory.rs:485`, missing `LUNE ENTRY`); the exact baseline test
binary reproduces the identical assertion. No trajectory or simulation
behavior was changed.

The ignored `civilian_parked_native_capture` regression warms the real
braced parked editor callback, then captures it through the native
renderer with Linux SDL offscreen/Vulkan software rendering, 120% UI
scale. Running once with `ASTRAL_EDITOR_STATIC_FRESH=1` and once unset
produced byte-identical complete KFR (43 MiB) and PNG outputs, including
actual brace visuals. The fresh control calls the original `BayView`
draw instead of the retained cache in the same binary.

On macOS the Metal host requires the process main thread. Run the ignored
capture test with the offscreen SDL driver and MoltenVK so it can draw
from a Rust test worker. For each case compare both the PNG and KFR.

```sh
export SDL_VIDEODRIVER=offscreen
export VK_DRIVER_FILES=/usr/local/share/vulkan/icd.d/MoltenVK_icd.json
for fixture in braced-parked small-parked many-parked; do
  for mode in fresh cached; do
    unset ASTRAL_EDITOR_STATIC_FRESH
    if [ "$mode" = fresh ]; then export ASTRAL_EDITOR_STATIC_FRESH=1; fi
    ASTRAL_EDITOR_STATIC_CASE="$fixture" \
    ASTRAL_EDITOR_STATIC_CAPTURE="target/$fixture-$mode.png" \
    ASTRAL_EXPLORERS_RECORD_FRAME="target/$fixture-$mode.kfr" \
    cargo test --frozen --features vulkan --bin astral-explorers \
      civilian_parked_native_capture -- --ignored --test-threads=1
  done
  cmp "target/$fixture-fresh.png" "target/$fixture-cached.png"
  cmp "target/$fixture-fresh.kfr" "target/$fixture-cached.kfr"
done
```

The exact production baseline and candidate release CLIs were both built
with `--features civilian-profile`. Stock bay, hangar, struts and welds
captures were each byte-identical across binaries in both KFR and PNG,
with a fresh-process replay of each candidate recording also identical.
The warmed parked KFR replay through the candidate production CLI matched
the native test PNG. [Capture hashes](native-sha256.txt). Native Linux
software Vulkan only; physical display/input, discrete GPU, macOS and
Windows were not measured or qualified here.

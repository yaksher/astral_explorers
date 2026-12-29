# Continue only a budget-limited refill

This second experiment uses the [same renderer, images, profiles and ten camera traces](../README.md) as the broad refill. Its selection happens before breadth-first traversal. A streamed view that consumed the full budget on the previous callback can use two helpers when the current level encounters a fourth miss with at least 48 missing grids still admissible. Other views run the serial specialization. The first frame of a cut after a settled view is therefore serial. A cold start does not create workers. One previously exhausted draw may still select the refill specialization after a transition. It needs sufficient current misses to start any jobs.

The calling thread now reuses its sampler across batches in a draw. The two helpers have independent samplers so no locks or task completion order affect halo reuse. The full stream budget, cache lifetime, morph and publication rules are unchanged. Controls with no worker jobs can still be sensitive to binary layout, CPU frequency and scheduling.

## Reproduction

Build the original release at f3ccbff8 and save its application in target/study/base as in the parent report. Apply only the narrow runtime source commit on that base, alongside these benchmark scripts. For a fresh run, invoke `build.py` once with NARROW_REFILL unset after the release build to create the clean route driver from f3ccbff8. When repeating after the parent study, keep the existing baseline executables. Use the same private Cargo target without other feature variants until the route driver is linked.

```sh
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= NARROW_REFILL=1
study=benchmarks/frame/terrain-throughput
mkdir -p target/narrow/base target/narrow/trial
cp target/study/base/route target/study/base/astral-explorers target/narrow/base/
cargo build --release --frozen --features civilian-profile --bin astral-explorers --example terrain_lod
cp target/release/astral-explorers target/narrow/trial/
python3 -B "$study/build.py"
python3 -B "$study/pilot.py" check
cmp "$study/fingerprint.csv" target/narrow/fingerprint.csv
target/narrow/trial/astral-explorers --mission
python3 -B "$study/pilot.py" time
python3 -B "$study/check_images.py"
python3 -B "$study/reduce.py"
```

The arm64 Metal executable SHA-256 was `ffab3bc3e1abbc53e0edb6ed74975b663cafb934f3dbde04e255bbfcc9d742a4` and the route driver was `e950fa41d3e7d92d511cf5aa13b423b2704eb47d88c6130bf18587cda290284c`. The base binaries are unchanged. All 800 geometry digests and counts matched the [first run](../fingerprint.csv). The guided mission log matched and the Moon landing closed at 0.35 m/s with 8.5% fuel.

## Second Metal pilot

02:36:09–02:36:35 UTC. The earlier preflight saw a compiler, so the launch was deferred. The owner paused it at 02:35:35, and a second process check confirmed the compiler and Cargo both stopped at zero CPU before launch. The earlier sample reported 84.37% idle, one-minute load 4.37. Shared desktop with remaining GPU variance. All 16 [full-resolution PNG hashes](images.csv) matched both stock and the earlier run. Patch counts agreed on all profile rows. In the [paired thumbnails](panel.jpg) stock is left. Flight sweep, map, pad and steady ascent run top to bottom.

Each pair below is stock → trial. [Raw Metal data](metal.csv.gz), [distribution summaries](summary.csv) and [whole process CPU](process.csv). The latter sums user and system time for both runs of a scene from child resource accounting, including setup, warm-up and final PNG. Other columns use the same discarded warm-up and serial completion boundaries as the [prior pilot](../README.md#native-metal-pilot).

| Scene | Callback p95 / p99 ms | GPU p95 / p99 ms | Serial frame p95 / p99 ms | CPU s |
|---|---|---|---|---|
| Flight sweep | 4.095 / 4.830 → 4.199 / 4.705 | 8.170 / 8.905 → 7.118 / 7.205 | 12.412 / 13.745 → 11.839 / 12.655 | 1.445 → 1.493 |
| Map | 3.719 / 3.804 → 3.590 / 3.695 | 3.634 / 3.925 → 3.631 / 3.664 | 8.156 / 8.361 → 7.939 / 8.116 | 1.225 → 1.242 |
| Pad | 0.112 / 0.136 → 0.064 / 0.078 | 8.441 / 9.166 → 5.711 / 5.938 | 9.724 / 10.673 → 6.361 / 6.515 | 0.819 → 0.784 |
| Steady ascent | 2.372 / 2.788 → 2.404 / 2.522 | 9.352 / 9.738 → 7.352 / 7.682 | 12.516 / 13.219 → 10.728 / 10.875 | 1.276 → 1.287 |

Steady ascent's CPU callback total rose from 373 to 381 ms. At p95, submission fell from 0.205 to 0.158 ms, queue from 0.868 to 0.727 ms and completion from 0.488 to 0.350 ms. The static control also had a large GPU tail change with identical output, so the apparent steady frame win cannot be attributed to terrain. Serial frame p95 changed by −4.6% on the flight sweep and −2.7% on the map. Only two process pairs per scene. No display or presentation timing.

## Paired CPU qualification

Run `python3 -B "$study/pilot.py" qualify` followed by `python3 -B "$study/qualify.py"` with the variables above. Dec 29 02:38:00–02:39:42 UTC, 90.58% preflight idle, one-minute load 3.81. The compilation jobs were stopped. Same shared Mac and [paired process protocol](../README.md#paired-cpu-series). Each trace has 10,080 warm observations per arm. All 147,840 counts including the first 16 calls per process per trace matched. [Raw data](qualification.csv.gz) · [Process blocks](blocks.csv) · [Pooled quantiles and paired intervals](qualification.csv).

| Scene | Pooled p95 ms | Pooled p99 ms | Median paired p95 change [95% interval] | Process CPU s |
|---|---|---|---|---|
| Cuts | 1.821 → 1.086 | 2.096 → 1.291 | −40.28% [−41.79, −39.14] | 15.026 → 17.205 |
| Low translation | 0.555 → 0.601 | 0.715 → 0.792 | +3.19% [+2.22, +10.08] | 4.840 → 4.962 |
| High speed | 1.130 → 1.178 | 1.333 → 1.381 | +2.47% [−0.40, +5.54] | 8.973 → 9.154 |
| Reversals | 2.457 → 2.402 | 2.731 → 2.731 | −2.32% [−4.14, −0.25] | 9.780 → 10.389 |
| Map | 1.841 → 1.783 | 2.089 → 2.079 | −1.53% [−4.97, −0.59] | 8.482 → 8.939 |
| Hold | 0.000209 → 0.000209 | 0.000250 → 0.000250 | 0% [0, +0.48] | 0.006 → 0.006 |
| Edits and zoom | 1.748 → 1.799 | 2.492 → 2.473 | +2.85% [+0.01, +5.22] | 2.833 → 3.014 |

Cut caller CPU p95 went from 1.816 to 1.055 ms. Aggregate CPU rose 14.5%. Pooled wall worst went from 3.329 to 7.915 ms. No warm terrain draw crossed 16.67 ms. Low translation caller CPU p95 rose from 0.550 to 0.599 ms. Its paired wall p99 change was +5.34% [−0.06, +20.43]. Splitting the 30 pairs by process order still gave low-flight p95 +3.04% AB and +3.94% BA, compared with −41.36% AB and −39.29% BA on cuts. These are medians of the 15 per-pair p95 ratios in each order.

**Decision.** Keep the stock path. The sustained-cut gain is real for the CPU route, but the warm map and reversal tails lost much of the broad trial's gain. The two full-panel pairs do not qualify an end-to-end benefit and ordinary low flight misses the p99 uncertainty guard. No CPU core affinity, simultaneous physics stress, display cadence, power or resident memory claim.

## Independent checks

The focused release suite passed 37 tests with its manual timing test ignored. This includes both eligibility across successive views and ordered partial admission with holes, comparing every f64 post field to serial generation. The test of the parallel branch requires at least seven logical CPUs and successful worker creation. An extra eligibility test was added under `cfg(test)` after the runs. Only test code differs from the timed source. Before the test addition SHA-256 was `1bd792d2ef4ce203a91997e4f28d21a0d971586788ee03f01a1c42bb0c6f4085` for landscape.rs and `f448cad8521607cb7e989c9446e08d997cb0ca24c99f62b3b1282fc77e47e1bf` for refill.rs.

The single-frame Metal flight capture bypasses streaming and checks the fallback. The 26,373,740-byte packet and the PNG matched the clean executable byte for byte. Packet SHA-256 `0b46c6a391e490a0089985c539b7d7500496b93e2d5bccadc34ad20f1238ca39`.

```sh
for arm in target/study/base target/narrow/trial
do
  ASTRAL_EXPLORERS_TERRAIN=0.35 ASTRAL_EXPLORERS_RECORD_FRAME="$arm/flight.kfr" \
    "$arm/astral-explorers" --capture "$arm/flight.png" flight 28
done
cmp target/study/base/flight.kfr target/narrow/trial/flight.kfr
cmp target/study/base/flight.png target/narrow/trial/flight.png
python3 -B "$study/counts.py"
cargo test --release --frozen --features civilian-profile --bin astral-explorers landscape::
cargo build --release --frozen --features vulkan --bin astral-explorers
```

The untimed [dispatch census](counts.csv.gz) injects counters into a private trial source copy. It checks all 352 counts per trace against stock and the first 80 ordered field hashes against the independent correctness run. When running after a Vulkan build, select the earlier Metal library with `TERRAIN_RLIB=libastral_explorers-522770205d5613fe.rlib` on this machine, or use the corresponding Metal library filename from your own build.

| Trace, 336 warm calls | Eligible after full budget | Sent jobs | Total tiles in batches including caller |
|---|---:|---:|---:|
| Cuts | 336 | 336 | 48,845 |
| Reversals | 60 | 60 | 5,297 |
| Map | 174 | 83 | 4,901 |
| Edits and zoom | 5 | 5 | 547 |
| Low, fast and held, each | 0 | 0 | 0 |

That last row rules out direct worker launches as the explanation for the warmed low-flight regression. Differences in generated code, thermal state and earlier work in the same process are still possible. The first cut after a settled camera remains serial, so short bursts do not benefit as often as repeated cuts. A later investigation should separate single cuts from sustained bursts and measure their complete frames before paying the complexity of a worker pool.

### Vulkan control

```sh
export VK_DRIVER_FILES=/usr/local/share/vulkan/icd.d/MoltenVK_icd.json
export SDL_VIDEODRIVER=offscreen SDL_AUDIODRIVER=dummy ASTRAL_EXPLORERS_TERRAIN=0.35
trial=target/narrow/trial
cp target/release/astral-explorers "$trial/vulkan"
ASTRAL_EXPLORERS_VERIFY_CAPTURE=2 ASTRAL_EXPLORERS_RECORD_FRAME="$trial/vulkan.kfr" \
  "$trial/vulkan" --capture "$trial/vulkan.png" flight 28
ASTRAL_EXPLORERS_VERIFY_REPLAY=2 "$trial/vulkan" --replay-frame target/study/base/flight.kfr "$trial/replay.png"
python3 -B "$study/compare_packets.py"
magick compare -metric AE "$trial/vulkan.png" "$trial/replay.png" null:
```

MoltenVK with 4× MSAA produced two identical direct captures and two identical replays. The direct capture and stock Metal packet replay differed at 12,283 pixels (0.948%). The [packet comparison](../compare_packets.py) checked every byte. Among 2,754 glyph vertices 2,592 x coordinates differed, by at most 6.059 viewport points. The final checksum also differed. All other bytes matched, including terrain, trees, hulls, scene and effects. These are backend-specific text differences. This check covers offscreen Vulkan and the renderer's common unstreamed packet. It is not a Vulkan streaming performance or interactive display qualification.

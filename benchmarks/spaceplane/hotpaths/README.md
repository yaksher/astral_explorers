# Production CPU hot paths: stock ascent and ground

**Finding:** building the pilot-view render packet, not taking a physics tick,
dominates the first 6.5 simulated seconds. The terrain LOD candidate reduced
the median packet by 1.24 ms. The same change did not move the map median.

A is main `6f5fe01`. B changes only `src/landscape.rs` to `1dff89f` on A.
Both use exactly the same non-test Rust 1.95.0 release diagnostic, thin LTO,
stock parts, fixed font advances, 1440×900, 0.5° terrain. Linux x86-64 AMD
EPYC 9V74 VM, pinned to one logical CPU. Physics/scene evolution was identical:
6.5 s, 195.064609 m, 94.779986% fuel on both views; rover 40.481295 m.
This is **not** FPS; no GPU work is in any callback count.

[Raw CPU and wall samples](paired-cpu.csv.gz). Rebuild the opt-in binary in
both checkouts as described in the [driver](../README.md#production-cpu-and-vulkan-window-diagnostics)
and save each separately. Run `profile.py OUT --cpu-bin BIN --blocks 1` using
a fresh process and output directory each time: A0, B0, B1, A1, A2, B2.
First 30 discarded, 360 retained per process per scope. Table entries are pooled
nearest-rank **p50 / p95 in milliseconds**, 1,080 observations per cell. CPU is
the caller's thread only; wall includes time waiting for other workers or the OS.
The physics and publish rows time each scope separately, not parts of the packet.

| Scope | A CPU | B CPU | A wall | B wall |
|---|---:|---:|---:|---:|
| Stock ascent packet | 4.554 / 6.129 | 3.313 / 4.862 | 4.558 / 6.130 | 3.316 / 4.868 |
| Ascent tick | .022 / .085 | .024 / .079 | .022 / .085 | .024 / .080 |
| Publish ascent | .003 / .005 | .003 / .005 | .003 / .005 | .003 / .006 |
| Same ascent, map packet | .717 / 1.404 | .716 / 1.187 | .718 / 1.410 | .716 / 1.188 |
| Assembly packet | .081 / .156 | .086 / .148 | .082 / .156 | .086 / .149 |
| Cached wind chart packet | .023 / .044 | .024 / .034 | .023 / .044 | .025 / .035 |
| Rover step-course tick | .120 / .403 | .120 / .428 | .120 / .404 | .120 / .435 |

Ascent packet median declined in all three pairs: 4.449→3.615,
4.575→3.325, 4.666→3.085 ms. Pooled median/p95 fell 27.3%/20.7%, but
pair 0 p95 actually rose (5.198→5.326 ms). Do not interpret small changes
in unaffected paths as causal. One separate baseline ascent at the finest
0.35° detail gave 7.768/14.084 ms (one block; not a matched comparison).
Set `ASTRAL_EXPLORERS_TERRAIN=0.35` when invoking the binary directly;
the normal driver deliberately strips game overrides.

### Without a renderer

All three `--mission` runs landed on Lune at T+21488.4 s, 1.50 m/s contact,
48.0% fuel and 4.69 g peak. On A, 169/261 gprofng sample hits were inclusive
in `flight::intercraft::Workspace::propagate` (65%). Loaded debris stepping
accounted for 85/261, loaded active flight 79/261 and workspace snapshots
22/261. Inclusive stacks overlap; these percentages are not additive or
expected speedups. Investigate propagate's repeated world advances and
snapshots in the [existing encounter benchmarks](../../encounters/README.md),
using exact replay state as a guard. That is a different performance problem
from drawing terrain in the first seconds of pilot flight.

### Where the candidate now spends CPU

Five fresh candidate processes per scenario, [exclusive main-thread symbol
counts](self-symbols.txt); each includes startup, cold frames, the fixed workload
and result printing. Sampling and timed runs were separate. Optimized Rust
can fold inlined routines into their caller. Counts locate work, not isolated
causal speedups:

* **Pilot:** `landscape::Observer::visit` is still 1,396/2,259 self hits.
  Separate stack sampling (eight fresh processes; `gprofng collect app -p 1`)
  put 106/133 hits inside `pilot_scene → Landscape::draw_system → visit`,
  82 self. Instrument output transform/packing versus residual mixed-leaf
  morph and child traversal separately before changing the geometry.
* **Map:** `rotation::Air::force` 67/435, `Arc::advance_probed` 39,
  terrain visit 36, `Hull::clearance` 34, `Pair::interval` 33. Eight small
  stack samples put 12/27 hits under `Arc::forecast`. Profile the chart's
  forecast refresh schedule and atmospheric force/clearance evaluations with
  exactly the same predicted path, not just the rendering triangles.
* **Ground:** in 116 samples, `joint_row::Row::solve` got 40;
  constraint projection and its rigid path, 17 and 10. Probe a heavier rover
  contact scenario before optimizing this: the ordinary tick is only 0.12 ms.
* **Editor:** 24/68 in `draw::Canvas::quad`, nine in `model::clamp`
  (includes cold setup). Do not prioritize these over multi-millisecond
  pilot callbacks or claim they explain slow edits; no wing was edited here.

For a coarse exclusive cross-check on Linux x86-64, the optional sampler
below captures the interrupted PC at a nominal 0.481 ms of *main-thread CPU*.
Actual signal delivery is coarser and OS-dependent. It uses SIGUSR2 only
inside the selected profiling process; don't combine with other signal
profilers. Use the exact same unstripped executable when resolving symbols.

```sh
d=benchmarks/spaceplane/hotpaths; out="$PWD/target/pc-run"; mkdir "$out"
cc -O2 -std=gnu11 -shared -fPIC "$d/pc.c" -lrt -ldl -o "$out/pc.so"
exe="$PWD/target/release/astral-explorers" # --features civilian-profile
for scene in ascent map rover bay; do
  for i in 1 2 3 4 5; do
    env PC_LOG="$out/$scene$i.pc" LD_PRELOAD="$out/pc.so" \
        "$exe" --profile-civilian "$scene" >/dev/null
  done
done
python3 "$d/pc_summary.py" "$exe" "$out"
```

Independently captured the one-second stock `flight` and `map` views in
fresh processes with `ASTRAL_EXPLORERS_RECORD_FRAME`. Full KFRs and 4×
llvmpipe PNGs are byte-identical across A/B; KFR SHA-256 respectively
`57ccb93c2a09be34b1e39a0ac850737928509deee2f2f23e619443b268a19354` and
`fc43e5e842b2a79d94109030d112761d4a9cd42fac04449f6584efd12895877f`.

### Software Vulkan backpressure, not hardware FPS

The actual no-argument game entry ran two fresh 28-frame space-center windows
at 1440×900, 4× MSAA, on SDL 3.2.10's offscreen video driver, Vulkan Mesa
25.0.7 llvmpipe (LLVM 19.1.7, CPU device). This deliberately constrained
diagnostic pinned the process to one logical CPU, set `LP_NUM_THREADS=1`,
and used an isolated game-data directory. [All window rows](window.csv);
discarding the first four per process leaves 48. Host-wall p50 / p95:

| Successful loop / segment | ms |
|---|---:|
| Whole loop through submission | 2435.29 / 4156.72 |
| Command buffer + swapchain acquire | 0.058 / 0.291 |
| Rust callback | 0.032 / 0.079 |
| Encode + blit | 1.203 / 2.380 |
| SDL final submission | 2433.56 / 4155.35 |

This identifies **where this software configuration blocked the host**:
`SDL_SubmitGPUCommandBuffer`, not the game callback or swapchain acquire.
It does not measure how much time a particular shader took, actual scanout,
or the cause of historical [Metal landing stalls](../../mission/FRAMES.md).
Repeat on a real GPU/display with fences, GPU timestamps and presentation
feedback before choosing a rendering optimization on hardware.

### Identical frames: capture versus live submission

In each of four fresh baseline KFR replays under the same one-CPU, one-thread
llvmpipe setup, all eight readbacks were identical and the replay PNG matched
the original capture. Discard two warmups; nearest-rank p50/p95 in ms for the
remaining six (p95 is simply the maximum here). These are **host wall** intervals,
not GPU timestamps. [All readback rows](software-readback.csv).

| Scene | Through submit | Fence wait | Verified total |
|---|---:|---:|---:|
| bay | 0.32 / 5.49 | 399.76 / 892.23 | 405.65 / 893.06 |
| flight | 2.38 / 10.80 | 2383.03 / 2823.97 | 2392.69 / 2826.74 |
| map | 0.46 / 7.29 | 436.00 / 729.12 | 436.76 / 729.93 |
| track | 8.55 / 118.87 | 2398.35 / 2693.93 | 2409.60 / 2866.02 |

Flight and map show the stock craft at 1 s, track the paired rovers at 8.6 s;
the bay uses the default craft. The exact same packet is replayed and read
back every frame, forcing outdoor sky work. The dominant wait appears **after**
submission in this mode, unlike the default window where it appeared **inside**
submission. That distinction is why neither number is a live GPU frame time.
Use the [driver](../README.md) with `--vulkan BIN --blocks 1 --replays 6` for
the same warmup and readback counts.

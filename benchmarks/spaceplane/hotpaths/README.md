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

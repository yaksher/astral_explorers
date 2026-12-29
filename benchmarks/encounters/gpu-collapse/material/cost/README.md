# Timing the axial material update

**23-metal-material-cost.** This measures the [unchanged pair kernel](../axial.metal) at `31081758`. Each cost is for one warm command buffer advancing all its pairs through the **entire** simulated interval. The independent pairs share neither endpoints nor histories. The original [material study](../README.md) contains the physical law and accuracy checks.

## How much did locating the break cost?

**The last-substep fracture path added 2.75 µs of GPU time for one pair at 64 subdivisions.** For a dispatch of 1,024 identical pairs all crossing together, the median paired increment was **2.44 µs for the batch**. Both include the bracketed search, release, energy bookkeeping and short free drift. They do not identify the price of just the root search or of a scattered break in a spacecraft.

| Subdivisions | Pairs | Split GPU delta, µs | Above slower | BE intact GPU delta, µs | Split host delta, µs |
|---:|---:|---:|---:|---:|---:|
| 64 | 1 | +2.750 | 28/30 | +0.084 | +2.771 |
| 64 | 1,024 | +2.438 | 29/30 | +0.229 | +1.958 |
| 16 | 1 | +2.937 | 29/30 | +0.042 | +3.771 |
| 16 | 1,024 | +2.834 | 28/30 | −0.125 | +2.271 |

At 64 subdivisions the split GPU median differences for the two submission orders were +2.625 and +2.875 µs for one pair, +2.250 and +2.625 µs for the batch. Host differences swung from −5.125 to +11.166 µs and from −2.333 to +8.416 µs respectively. **Synchronous host measurements were too noisy to resolve the event.** Both widths requested 32 threads per group. Only one lane is active in the single-pair test. Many independent groups can execute concurrently. Dividing this batch delta by 1,024 would obscure latency and shared-node costs.

## Whole update

All entries are microseconds per command buffer. Each method column gives **median / p95**. Δ is the median paired difference (split minus BE). Tension spans two ticks, crush and elastic four ticks each.

| Case | Subdivisions | Pairs | GPU BE | GPU split | GPU Δ | Host BE | Host split | Host Δ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| tension | 64 | 1 | 22.77 / 120.50 | 28.75 / 410.29 | +5.94 | 198.75 / 1628.08 | 204.19 / 722.75 | +4.58 |
| compress | 64 | 1 | 63.12 / 66.54 | 319.00 / 339.62 | +255.50 | 243.33 / 370.38 | 508.85 / 636.00 | +256.94 |
| elastic | 64 | 1 | 55.42 / 107.38 | 298.96 / 418.38 | +243.65 | 240.04 / 1630.42 | 491.12 / 1732.12 | +246.40 |
| tension | 16 | 1 | 9.77 / 516.42 | 14.38 / 95.62 | +4.65 | 182.54 / 891.71 | 192.19 / 1653.88 | +9.62 |
| compress | 16 | 1 | 19.75 / 20.67 | 124.02 / 128.17 | +104.33 | 204.00 / 273.04 | 307.08 / 381.79 | +104.44 |
| elastic | 16 | 1 | 18.38 / 91.33 | 113.02 / 213.25 | +94.92 | 201.40 / 838.88 | 307.25 / 1757.67 | +100.69 |
| tension | 64 | 1,024 | 23.13 / 26.38 | 29.12 / 832.87 | +6.00 | 197.08 / 241.92 | 211.65 / 2496.25 | +8.21 |
| compress | 64 | 1,024 | 68.79 / 69.71 | 319.75 / 372.17 | +252.52 | 248.33 / 315.33 | 514.44 / 687.88 | +265.17 |
| elastic | 64 | 1,024 | 59.50 / 66.25 | 301.12 / 1082.75 | +241.63 | 246.02 / 360.25 | 497.21 / 2690.00 | +251.56 |
| tension | 16 | 1,024 | 10.13 / 18.83 | 14.62 / 71.71 | +4.46 | 190.48 / 920.08 | 194.10 / 919.42 | +8.06 |
| compress | 16 | 1,024 | 21.25 / 25.00 | 124.08 / 129.46 | +102.92 | 205.54 / 322.71 | 305.17 / 425.58 | +101.75 |
| elastic | 16 | 1,024 | 19.17 / 177.25 | 114.25 / 261.08 | +95.02 | 196.60 / 862.67 | 296.04 / 2221.92 | +95.42 |

For 1,024 pairs at 64 subdivisions, the split method adds 6.00 µs of GPU time in the short tension case and 252.52 µs in crush. The nonbreaking elastic control adds 241.63 µs. Most of the cost in this damped four-tick trial is present even with fracture and plastic flow disabled. The kernel still integrates each elastic substep, locates reversals and integrates viscous work. These measurements do not separate those operations.

At 16 subdivisions the split crush batch takes 124.08 µs median GPU time versus 319.75 µs at 64, with 13.741341 versus 13.741344 mm permanent set. The independent continuous value is 13.741348 mm. BE gives 2.161238 and 9.674240 mm respectively. Split tension releases 625 J at both step sizes. Reducing subdivisions is worth testing further on coupled cases. These axial results cannot establish a safe vehicle timestep.

[Preflight and hashes](run.txt) · [Raw commands](raw.csv) · [Numerical parity](parity.csv) · [Full summary](summary.csv). The M3 Max host reported 86.1% and 87.1% idle on the two preflight intervals, with no recorded thermal or performance warning. The run still had large tails, including a GPU p95 of 832.9 µs against a 29.1 µs median for the 1,024-pair split tension arm at 64. All observations are retained. This is a short shared-host pilot with no visibility into unrelated GPU scheduling. It excludes contacts with other objects, shared-node coupling, mixed lane divergence, graphics and fleet scheduling.

## Method

The standalone [host](time.mm) reads the original kernel and header, uses the original safe math setting, pipeline entry point and threadgroup width, and binds resident shared input and output buffers. Every thread in one command buffer takes the same input. One dispatch contains either a single active pair or 1,024 independent copies with distinct output slots. It issues one command at a time on one queue.

- GPU time is `GPUEndTime − GPUStartTime` on a completed command buffer. Host synchronous time runs from just before command buffer creation through encoding, commit and completion wait with the steady clock. Host time already includes waiting for device work. Neither measure includes source compilation, pipeline construction, buffer allocation, building the inputs, reading timestamps, comparing outputs, formatting CSV or teardown.
- Each of 40 configurations runs once to capture its untimed output, then six more times before collection. Thirty rounds cover 20 matched pairs per round. Rotate the starting group by seven positions per round. Alternate first arm per group, 15 in each order. Validate all lanes byte-for-byte against that configuration's untimed output after each matched pair. Compare every field of the original three cases to [the frozen capture](../metal.csv) outside timing.
- Record all 1,200 commands. Each median is the middle two observations averaged. Each p95 is the nearest-rank 29th of 30. The paired difference is the median of the 30 within-round B minus A values, so it can differ from the difference of medians. The [full summary](summary.csv) includes both order medians, counts of positive deltas and the 10th and 21st sorted deltas as a descriptive spread. Serial measurements on one shared machine do not establish independent trials or an isolated per-instruction price.

## What can be attributed to failure

With the original two 1 kg masses, tension opens at 120 m/s for two ticks. Compression and the damped elastic control close at 18 m/s for four ticks. Each tick is 1/60 s. The split update includes analytic propagation, 24-bisection root searches, branch changes, residual time handling and (when damped) five-point quadrature. Backward Euler uses an implicit endpoint and evaluates failure there. Early fracture leaves cheaper free motion for the rest of the interval. Comparing those two complete methods alone cannot isolate the search.

The separate near-threshold control keeps k = 125,000 N/m, the same 0.1 m threshold, zero damping and two equal masses of 69.44444 kg. This makes ω = 60 s⁻¹ so the first tick covers one radian of monotone opening. Speeds are 0.998 and 1.002 times 6/sin(1) m/s. Just below, the split arm stays intact. Just above, it breaks only in the last subdivision, paying 625 J, recording the release, and drifting through the remainder of that subdivision. The earlier steps follow the same code path. Both backward Euler variants remain intact and give a comparison for timing variation. This contrast measures the full extra event path, including the post-break drift, at a deliberately different mass from the original tension case.

## Replay

From this directory, Python 3.11 or newer verifies the archived timing and output files. To rerun, use an Apple silicon Mac with Metal access and macOS 15 SDK or newer. Reserve a clear CPU and GPU window for the `--time` command. Run the numerical checks outside the measured interval.

```sh
python3 -B test_cost.py -v
sh build.sh
out=../../../../../target/metal-material-cost
"$out/time-axial" --check < "$out/cases.txt" > "$out/parity.csv"
python3 -B cases.py "$out/parity.csv"
"$out/time-axial" --time < "$out/cases.txt" > "$out/raw.csv" 2> "$out/run.log"
tail -n +2 "$out/run.log" | cmp - "$out/parity.csv"
python3 -B summarize.py "$out/raw.csv" > "$out/summary.csv"
```

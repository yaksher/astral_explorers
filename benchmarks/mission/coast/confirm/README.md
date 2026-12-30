# Independent lunar transfer series

**Keep the trial offline.** `23-coast-confirm` used the four ordinary model
455 releases from [the pilot](../README.md#paired-screen). The 30 fresh
mission pairs gave an **11.94%** reduction in elapsed p95 on the affected
transfer and **5.20%** in total lunar time. The postflight load check
failed, and the formation and avoidance intervals still allow more than
5% p99 regression. This series cannot qualify the change under the
[performance criteria](../../../../design/validation.md). The game,
orbital propagation and frame mass correction are unchanged.

## Isolation and parity

On 2026-12-30 UTC the shared lock covered 00:23:11–00:29:46. The capture
ran from 00:23:14 to 00:29:43 and completed successfully. The M3 Max
(36 GiB, macOS 27.2.1 arm64) was on AC, power mode 0, with low power
off and nominal thermal state before and after. Available space was
93,564,576 and 93,443,192 KiB. Neither check saw another project workload.
The largest single process across three preflight samples used 20.4% CPU.
After capture, `mediaanalysisd` used 119.0%, 114.3% and 113.8% CPU on
three samples one second apart. The cutoff was at least 80% in two
samples. We cannot tell when that load began. **All blocks are retained
and treated as potentially affected.** There was no retry.

The [launch log](order.csv.gz) contains 476 fresh processes with four
physics workers, including eight warmups. Block zero contributes no
estimates. Both identities per example matched their pinned hashes
before and after. All 62 mission processes matched the five model 455
recordings byte for byte (310 comparisons), the event sequence, and the
reference contact log. The 414 Saturn processes matched every non-clock
column of their respective cases, including solver work. The pilot
supplied executable identities only. No previous samples were pooled.

## Measured differences

Values are median paired **savings in % [95% interval]**. A positive
number means faster. Compute nearest-rank percentiles for each fresh
process before pairing, then take the median of 100 × (1 − trial / stock).
Resample whole pairs 10,000 times. Ticks count observations per arm after
excluding warmup. Windows within the same flight overlap. The mission
CPU clock covers the calling thread. Saturn reports elapsed time only.
These are headless ticks and give no presentation or frame-rate guarantee.

| Mission or tick range | Ticks | Elapsed p95 | Elapsed p99 | CPU p95 | CPU p99 |
|---|---:|---:|---:|---:|---:|
| Lunar flight | 3,704,070 | −0.003 [−0.452, 0.637] | 0.756 [−1.476, 2.920] | −0.108 [−0.451, 0.644] | 0.865 [−1.432, 2.732] |
| First coast 36,710–38,000 | 38,730 | 0.136 [−0.114, 0.375] | 0.149 [−0.288, 0.548] | 0.134 [−0.114, 0.376] | 0.149 [−0.285, 0.553] |
| After cutoff 36,802–38,092 | 38,730 | 0.136 [−0.114, 0.375] | 0.149 [−0.288, 0.548] | 0.134 [−0.114, 0.376] | 0.149 [−0.285, 0.553] |
| Transfer 58,892–61,133 | 67,260 | 12.050 [11.447, 12.501] | 7.662 [7.252, 8.313] | 12.079 [11.453, 12.501] | 7.662 [7.252, 8.305] |
| **After separation 59,129–61,302** | 65,220 | 11.944 [11.386, 12.403] | 7.629 [7.254, 8.235] | 11.945 [11.388, 12.449] | 7.629 [7.254, 8.278] |
| Diagnostic 59,586–59,823 | 7,140 | 7.644 [7.169, 8.291] | 0.823 [0.439, 1.201] | 7.645 [7.194, 8.292] | 0.822 [0.439, 1.201] |
| Diagnostic 66,934–66,975 | 1,260 | 10.389 [9.768, 11.092] | 10.087 [9.137, 10.712] | 10.389 [9.769, 11.073] | 10.080 [9.224, 10.714] |
| Formation | 4,350 | 3.896 [2.291, 4.833] | −3.176 [−17.090, 2.210] | 3.968 [2.391, 4.627] | −1.625 [−17.100, 2.568] |
| Closing | 2,730 | 0.508 [−0.074, 0.844] | 0.150 [−0.524, 0.917] | 0.405 [−0.000, 0.808] | 0.144 [−0.525, 0.914] |
| Impact | 2,040 | 0.202 [−0.296, 0.808] | 0.308 [−0.353, 0.975] | 0.189 [−0.296, 0.815] | 0.162 [−0.314, 0.970] |
| Avoidance | 7,020 | 0.802 [−2.178, 1.650] | −1.788 [−5.695, 1.366] | 1.119 [−2.264, 2.149] | −1.154 [−4.970, 1.345] |

In the aligned transfer, the median process p95 fell from 6.199 to
5.471 ms and p99 from 7.029 to 6.491 ms. Total elapsed time there fell
11.171% [10.240, 11.821]. For the whole lunar flight it fell from 3.776
to 3.577 s, with 5.196% [4.839, 6.134] paired savings. Calling-thread
time fell 5.240% [4.867, 6.144]. The worst lunar tick was 9.065 ms at
66,948 on stock and 7.821 ms at 59,586 on trial. Both first-coast
windows still have zero pair searches, unlike the [old model 389
flight](../README.md#which-work-repeated). Their elapsed maxima were
4.909 and 5.254 ms. Both transfer windows peaked at 8.408 and 7.821 ms.

The [launch-order splits](order-splits.csv) use 15 mission pairs or
34 Saturn pairs per first arm. Aligned transfer p95 saved 12.053%
[11.002, 13.525] with stock first and 11.677% [11.063, 12.204] with
trial first. Both lower bounds exceed 10%. Formation p99 varied from
−10.132% [−21.660, −0.643] stock first to 0.650% [−17.199, 5.091] trial
first. The two diagnostics and all four short controls have fewer than
10,000 ticks per arm. Formation and avoidance p99 medians on each arm
were below 10 μs. Their small absolute costs do not resolve the relative
uncertainty. The short closing and impact runs have fewer than 100 ticks
each, so their p99 is the maximum.

### Saturn V pairs and flyby

Each speed and the flyby had 68 fresh pairs. Full runs start at tick
zero and warm cuts start at tick 30 of those same runs. Each warm cut
exceeds 10,000 measured ticks per arm. Both cuts have p99 lower bounds
of −1% or better at the reported precision.

| Case | Ticks | Total | p95 | p99 |
|---|---:|---:|---:|---:|
| Parked 500 m/s full | 12,308 | 0.027 [−0.206, 0.199] | −0.302 [−0.500, 0.063] | −0.076 [−0.320, 0.186] |
| Parked 500 m/s warm | 10,268 | 0.034 [−0.146, 0.156] | −0.006 [−0.261, 0.235] | −0.076 [−0.320, 0.186] |
| Parked 250 m/s full | 12,308 | −0.022 [−0.232, 0.148] | 0.025 [−0.737, 0.422] | −0.228 [−1.000, 0.351] |
| Parked 250 m/s warm | 10,268 | 0.002 [−0.211, 0.230] | 0.025 [−0.737, 0.422] | −0.079 [−0.556, 0.464] |
| Flyby 120 m/s full | 81,600 | 0.025 [−0.184, 0.112] | 0.239 [−0.138, 0.461] | 0.136 [−0.329, 0.566] |
| Flyby 120 m/s warm | 79,560 | 0.027 [−0.180, 0.117] | −0.004 [−0.370, 0.488] | −0.195 [−0.388, 0.075] |

**Parked 500 m/s** still exceeded 16.67 ms at tick 32 in all 136
measured launches. Tick 33 added three stock stalls in blocks 6–8 and
two trial stalls in blocks 6 and 8, bringing the totals to 71 and 70.
No other tick crossed 16.67 ms in any case. None exceeded 33.33 ms.
Each 500 m/s run peaked at 32. Its per-process p99 is the second slowest
tick, so the p99 comparison alone misses the largest stall.

| Case | Median tick 32, stock → trial (ms) | Worst stock (ms, tick, block) | Worst trial (ms, tick, block) |
|---|---:|---:|---:|
| Parked 500 m/s | 22.5159 → 22.5558 | 27.2703 at 32, 6 | 27.2631 at 32, 8 |
| Parked 250 m/s | 0.4439 → 0.4431 | 8.1948 at 0, 6 | 8.2295 at 0, 10 |
| Flyby 120 m/s | 0.03600 → 0.03655 | 10.1398 at 760, 34 | 10.3570 at 760, 7 |

The 250 m/s warm maxima were 8.1348 and 7.9745 ms at tick 45. See
[ticks 32 and 33](tails.csv.gz), [per-process summaries](blocks.csv.gz)
and [all 140 estimates](effects.csv) for the complete cuts and clocks.

## Recheck

Run from the repository root. The checker rebuilds the balanced schedule,
checks pin identities against the pilot, matches counts of stalls to
ticks 32 and 33 and recomputes all 140 estimates and 168 order splits.
For order splits it resets the seed and draws whole pairs within each
first-arm group. The first arm in the CSV names the launch order. All
savings retain stock as the denominator.

```sh
study=benchmarks/mission/coast
python3 -B "$study/confirm/check.py" | cmp - "$study/confirm/order-splits.csv"
```

The [frozen driver](../paired.py) at `a50eb911` uses seed 230389.
The approved capture arguments were `capture "$out/series" "$pins" 30 68`
under the shared lock. The private paths in `wt-ace11f58-3ba` are
`dist/23-coast` for the ordinary releases and `dist/23-coast-confirm`
for this series, preflight, postflight, logs, raw audit and independent
reductions. Run the following with `out` set to that second directory
and `fresh` set to a new report directory. No capture is needed.

```sh
(cd "$out" && shasum -a 256 -c raw.sha256)
python3 -B "$study/paired.py" reduce "$out/series" "$fresh" 30 68
gzip -dc "$study/confirm/blocks.csv.gz" | cmp - "$fresh/blocks.csv"
cmp "$study/confirm/effects.csv" "$fresh/effects.csv"
```

Normal and optimized Python reductions were byte-identical. A separate
parser checked each release identity, all 310 tapes, event sequences,
contact groups, Saturn fields and the ranks, totals and stall counts
in all 2,192 process rows. The manifest covers 1,591 files and has
SHA-256 `193d051f7d109cfe2122855af1750186ae9928fde60ca87601f24598b48b02d6`.

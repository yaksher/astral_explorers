# Two Saturn Vs and high-speed impact

`23-fast-integrate` compares 4d371a11 (449/450) with d42d1452 (451/452).
The combined build includes the [terrain changes](stencil/), the
[compression guard](split/) and the [8 km/s Rendezvous start](../../../src/rendezvous.rs).
The merge combines ca15797d, be98c0d9, 412704c0, 2bda66d0, 59fc3011
and 519b1a7a. The [turn](turn/) and [copy](copies/) trials are evidence
only. Orbital propagation remains unchanged. The scheduling experiments
and follow-up slope trial are excluded.

## What changed in a collision

Across 14 small-craft pairs, peak observed part overlap fell from
**392.392 to 171.854 mm**. In the worst case two 8 km/s craft close
at 16 km/s. The playable preset closes at 8 km/s and still peaks at
159.901 mm. Five small-craft cases and two ground cases miss the 100 mm
preference. The largest sampled depth against the current terrain
is **210.796 mm**. All sampled values fit the 300 mm ceiling.
The data cannot rule out a larger peak between observations.

The table uses the independent reconstruction of accepted poses,
including internal boundaries. Upper endpoints are rounded to the
nearest 0.001 mm. The pre-cut column tests the newly separated
members at the preceding pose at the same epoch. Released measures
the maximum observed between separated parts of one craft. The
largest overlap at a published tick can be much lower.

| Pair | Stock peak | Combined pre-cut | Released | Published | Combined peak time, ms |
|---|---:|---:|---:|---:|---:|
| Opposed | 392.392 | 171.854 | 171.854 | 155.886 | 9.920756 |
| Head and common shift | 240.258 | 166.804 | 166.804 | 160.179 | 19.563802 |
| Warp | 240.258 | 168.757 | 168.757 | <0.001 | 19.531250 |
| Rendezvous preset | 159.901 | 159.901 | 159.901 | 159.901 | 8000.000000 |
| Glance and mirror | 72.595 | 72.595 | 72.595 | 0 | 21.23656 |

For the two glances the geometric interval is 68.72–72.60 mm.
The other seven pair cases have zero measured external or newly
released penetration. Opposed first responds at 9.375 ms. The pilot
collar breaks at 9.887695 ms with 155.886 mm closure. The target
collar breaks **33.061 µs later**, at the larger depth. Sampling
only the published tick hides that second peak.

The [14 pair reports](checks/split-v2/summary.csv) and
[eight ground reports](checks/baseline/summary.csv) describe this build
for their respective cases. All 96 raw file hashes matched these inputs
including the ordered events, body histories, paths and clocks. The
[ground tables](ground/reports/) also matched byte for byte. The
[guard's case ledger](split/evidence/cases.csv) and
[contact accounting](split/evidence/transfer.csv) explain why head,
bulk, opposed and warp histories change after response. The same
material law decides the break. The finer accepted motion avoids
two secondary jet losses in head and opposed. The head-on pilot
tank now takes more damage and discharges its fuel.
Dry mass still balances. The [pulse ledger](split/#cut-and-pulse-checks)
separates mechanical energy from unspent work capacity that expires
when a detached part has no deformable frame. Re-seated collars
still force the original grid.

### What the clocks establish

The [independent checks](checks/) found 19 responses within the
1 µs and 1 mm limits and three clear controls. The 767 nominal calls
yielded 79,751 observation groups after excluding 28 shortened probes.
Ten cases had a call end early on impact. Every publication advanced.
Both the altered step schedule and its consequences are retained.

[Half-tick records](checks/split-v2/targets.csv) keep each requested
time and the actual samples around it. A game tick is 1/60 s.
The first observed boundaries on or after one and two ticks were
within 50 µm for every positive pair case. Only head, common shift
and opposed had co-timed observations at both requested deadlines.
For the preset, response plus two ticks was 8.032533243 s. The
[next actual boundary](split/evidence/recovery.csv) was at
8.033333333 s. No search exhausted its budget. The source identities
remained accounted for. Warp still interrupts on contact.

The [independent deadline check](checks/deadline/) was rerun on
d42d1452. All 56 pair files matched, including 620 plain publications
and both clear controls. All 600 steps in the 12 positive paths
were identical again under separate coefficient capture. All 422
motion rows and the packed endpoint poses matched. The resulting
[bounds](checks/deadline/bounds.csv) matched byte for byte. They are
conditional on the recorded swept inputs over the accepted interval
containing the free-touch upper endpoint plus **2/60 s**. The
response-based time is recorded separately. The preset has at least
51.887 mm clearance in that interval and opposed at least 49.123 mm.
These bounds cover neither earlier peaks nor the separate
[shifted starts](checks/shifted.csv).

The [ground recovery](ground/reports/recovery.csv) remains sampled.
For all five fast strikes the minimum sampled gaps to both the patch
and current terrain in the one-tick brackets were above 1.18 m.
At two ticks they were above 0.61 m, with zero measured penetration
between separated pieces. For example, the normal-strike deadline
was 34.326175 ms and the natural observations bracketed it at
34.318213–34.375000 ms. Neither bracketing nor a separate shortened
probe proves continuous clearance. The two slow controls used the
normal skin throughout.

### Terrain and slow approaches

The [ground reference](ground/#observed-baseline) measures both
local contact geometry and a footprint against actual terrain.
At 8 km/s in the lunar normal case the solver patch reaches
12.175 mm. A rim sample sits **210.796 mm below the edited bed**
at 6.334051 ms. In the oblique case, a crater moves the patch
through an unchanged capsule pose by enough to create 119.294 mm
of overlap, reaching 130.473 mm after another 3.213 µs. These are
remaining terrain-edit problems. One normal-strike tank splits into
two halves, so a separate pre-cut depth for those new halves is
undefined. The 2.864 m traversal of already excavated ground uses
the old bed and is excluded.

Ridge reached 46.978 mm sampled radial depth. The air-breakup case
peaked at 68.895 mm between parts. The intact Earth case had a
0.177 mm patch depth and a 0.233 mm radial sample. At low speed the
two lunar patch maxima were 0.063 and 0.061 mm against a 0.18 mm
skin. Their terrain samples reached 0.528 and 0.875 mm respectively.
The second craft landed on tick nine and stayed down through 2 s.
The two slow external pair tests kept their 50 µm limit.

## 60 matched release comparisons

The integrated change reduced 500 m/s p95 by **about 10%**. Its
10.064% paired median has a 95% interval of **9.749–10.638%**.
The point estimate meets the 10% criterion and the interval crosses
it. Stock-first pairs gave 10.55%, combined-first 9.85%. Each group
had 30 pairs. The [separate same-model terrain result](stencil/)
was 10.40% [10.03, 10.90] across its own 60 pairs. Do not pool them.
The 250 m/s and flight cases improved by less than 10%. All three
p99 intervals exclude a 5% regression. The integrated build reduced
both parked totals without changing their contact histories. The
isolated terrain study supplies the performance qualification for
that path on this host. The combined comparison alone cannot
establish a gain of at least 10% with that confidence.

These are headless 60 Hz physics times in ms. Total, p95, p99 and
peak are medians of per-run measurements. Max is the worst individual
tick of any measured run. Counts span 10,860 measured ticks per arm
at each parked speed and 72,000 per arm in flight. Both arms
advanced 3.000349754 s at 500 m/s, 3.009853474 s at 250 m/s and
19.994958610 s in flight. Each parked run begins after a setup tick.
Final hit counts were 1,594, 466 and 316, losses 20, 19 and 20,
and terrain revisions 454, 875 and 468 respectively.

| Case | Arm | Total | p95 | p99 | Peak | Max @ tick | Worst tick × runs | >16.67 | >33.33 |
|---|---|---:|---:|---:|---:|---:|---|---:|---:|
| 500 | stock | 506.395 | 7.568 | 17.225 | 25.429 | 26.248 @ 32 | 32 × 60 | 118 | 0 |
| 500 | combined | 447.547 | 6.823 | 15.385 | 23.011 | 23.644 @ 32 | 32 × 60 | 60 | 0 |
| 250 | stock | 259.470 | 3.663 | 7.258 | 7.778 | 8.237 @ 0 | 0 × 60 | 0 | 0 |
| 250 | combined | 239.382 | 3.409 | 6.906 | 7.635 | 8.103 @ 0 | 0 × 59, 45 × 1 | 0 | 0 |
| Fly | stock | 443.801 | 1.355 | 2.117 | 9.835 | 10.241 @ 760 | 760 × 60 | 0 | 0 |
| Fly | combined | 420.154 | 1.265 | 2.086 | 9.678 | 10.651 @ 760 | 760 × 52, 633 × 8 | 0 | 0 |

The absolute worst fly tick increased by 0.410 ms. Its median peak
fell. At 500 m/s, **tick 32 still missed 60 Hz in every run**. Tick
33 went from 58 misses to zero. No other measured Saturn tick missed.
The exact 1/60 s cutoff and 16.67 ms gave the same counts here.

| Case | Total saved % | p95 saved % | p99 saved % | Peak saved % |
|---|---:|---:|---:|---:|
| 500 | 11.38 [11.26, 11.67] | 10.06 [9.75, 10.64] | 10.77 [10.44, 11.17] | 9.37 [8.93, 9.88] |
| 250 | 7.60 [7.46, 7.77] | 6.72 [6.30, 7.25] | 4.76 [4.46, 5.26] | 1.82 [1.48, 2.55] |
| Fly | 5.23 [5.03, 5.45] | 6.61 [6.45, 7.01] | 1.63 [0.78, 2.16] | 1.64 [1.44, 1.80] |

### Fixed zero-based ticks

Floor rejections come from the separate [stock diagnostic](work/trials.csv).
The elapsed clocks use uninstrumented releases. A rejected sweep
at the refinement floor differs from an early return at impact.

| Case | Tick | Stock → combined ms | Saving % [95% interval] | Stock floor rejects |
|---|---:|---:|---:|---:|
| 500 | 32 | 25.429 → 23.011 | 9.37 [8.93, 9.88] | 97 |
| 500 | 33 | 17.225 → 15.385 | 10.77 [10.44, 11.17] | 78 |
| 250 | 45 | 7.258 → 6.906 | 4.76 [4.46, 5.26] | 0 |
| 250 | 101 | 4.353 → 3.949 | 9.39 [8.95, 9.66] | 22 |
| 250 | 102 | 3.979 → 3.648 | 8.23 [7.53, 8.84] | 21 |
| Fly | 760 | 9.835 → 9.671 | 1.69 [1.49, 1.92] | 0 |

### Small-craft and ground controls

The [supplemental process](work/small.rs) separates 13 short cases.
Head and opposed compare different physical histories.
The guard changes the first interrupted time and subsequent contact
work for head and opposed. Neither percentage estimates a speedup at
fixed work. In the remaining cases the same state and work repeated.
With three to five steps per case, nearest-rank p95 and p99 are both
the maximum. Across 120 trajectories per arm per case, only **ground
oblique** exceeded either threshold. Three steps took more than
33.33 ms on every trajectory, 360 total on each arm. Its single
worst step fell from 64.224 to 60.517 ms at tick 3.

| Case | Total ms | p95 = p99 = peak ms | Paired peak saving % [95% interval] |
|---|---:|---:|---:|
| pair-head | 2.4724 → 1.6193 | 0.7401 → 0.5862 | 20.95 [20.46, 22.69] |
| pair-glance | 16.7705 → 16.7004 | 12.4282 → 12.3751 | 0.37 [0.24, 0.59] |
| pair-opposed | 3.8762 → 1.9069 | 0.9639 → 0.5731 | 40.62 [40.43, 40.76] |
| pair-clear | 0.0282 → 0.0282 | 0.0131 → 0.0130 | 0.32 [−0.24, 0.95] |
| pair-slow | 1.5328 → 1.5320 | 0.3437 → 0.3423 | 0.33 [0.05, 0.60] |
| tank-head | 0.0413 → 0.0405 | 0.0251 → 0.0244 | 2.24 [1.77, 3.12] |
| tank-slow | 0.0310 → 0.0306 | 0.0129 → 0.0127 | 2.01 [0.89, 2.57] |
| tank-clear | 0.0106 → 0.0106 | 0.0051 → 0.0051 | −0.42 [−1.03, 0.01] |
| ground-normal | 13.9965 → 12.6950 | 5.4514 → 4.9672 | 9.15 [8.37, 9.90] |
| ground-oblique | 168.6729 → 150.3162 | 61.6556 → 58.3634 | 5.33 [4.97, 5.62] |
| ground-earth-intact | 0.4029 → 0.3956 | 0.3456 → 0.3423 | 1.14 [0.74, 1.68] |
| ground-clear | 0.0433 → 0.0432 | 0.0224 → 0.0224 | 0.14 [−0.20, 0.60] |
| ground-slow | 0.0796 → 0.0694 | 0.0259 → 0.0225 | 13.40 [12.96, 14.15] |

### Source, host and verification

[Reproduction](combined/) includes Python 3.10+ commands, the two
release targets per revision, separate untimed captures and the
[raw clocks and traces](combined/raw.zip). The audit ran under
`/opt/homebrew/bin/python3`. Python 3.9 bundled with Xcode cannot
import the union annotations. The [identities](combined/identity.csv)
show distinct executables and distinct flight and debris
`respond_row` text for both comparisons. Cargo reported fresh
compilation of each example with optimization 3 and no features.
Only the combined binaries and dependency lists contained
`src/terrain/edits/neighborhood.rs`. Hashes matched again after timing.

On the 14-core Apple M3 Max, macOS 27.2.1, Rust 1.101.0 arm64, the
Dec 29 UTC slot began at 04:55. We delayed for a background process
using 81–102% of one CPU. The final 04:55:26–29 preflight had no
competing compiler, simulation or sustained full core. The largest
process share was 38.8% (Conductor). All 488 launches ran from
04:55:33 to 04:58:47. Other project jobs were held. The desktop was
active, without CPU pinning, frequency lock or continuous isolation
monitoring.

For the three primary cases all 1,562 per-tick state digests matched
4d371a11 on both arms at one, two, four and five physics workers.
The [digest](../../../examples/saturn_crash.rs) includes ships,
debris, fracture, transient contact starts and encoded terrain. No
recording-model tag enters it. Every timed launch separately matched
the reference simulated time, status, losses, hits, edits and work
columns. The supplemental traces changed only on head ticks 1–4
and opposed ticks 0–4. All worker counts agreed within each arm.
There was no cap exit. No conclusion about rendering, input latency
or total frame time follows from headless physics alone.

[Per-run metrics](combined/blocks.csv), [effects](combined/effects.csv)
and [absolute peaks and counts](combined/summary.csv) retain the
fixed ticks separately from actual worst ticks. The
[mission recordings](../../mission/README.md#structural-compression-and-impact-replay)
and [test log](../../../tracker/23.md#high-speed-integration) cover
the guided flight, saves and replay.

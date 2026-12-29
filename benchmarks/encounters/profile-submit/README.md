# Did Metal submission slow down again at 250 m/s?

**The confirmation passed the prespecified criteria for review.** The
initial 5.61% wall and 5.62% CPU p99 submission losses did not recur in
60 new pairs on the same two Moon practice binaries. Both overall
intervals exclude a 5% loss and include zero. The evidence supports
reviewing a separate opt-in build. Release approval remains with main.

The [initial screen](../profile-lunar/README.md) remains a failed
12-pair screen per case. Its 500 and 250 m/s replay-step p95 savings
were 11.16% and 12.21%, and offscreen frame p95 savings were 3.91%
and 6.40%. At 500, frame 32 exceeded 33.33 ms in every launch on both
builds. This confirmation addresses only 250 m/s. All estimates below
exclude the original data.

## Decision at 250 m/s

The [plan](PLAN.md) at `99f3bb75cc0c017847c6277452d0f6a9c600d13f`
used 120 processes. Each of six blocks contains five pairs in
each order. The 181 measured frames per process put nearest-rank p99
at the second slowest frame. Positive numbers mean savings. Arm columns
are medians in µs. Paired columns use medians of within-pair differences
and percentages, with 95% percentile intervals from 10,000 resamples of
whole pairs. Wall and calling-thread CPU measure the same submission,
so the two clocks provide correlated evidence.

| Submission p99 | Stock → profile µs | Paired µs saved | Paired % saved [95%] | Wins |
|---|---:|---:|---:|---:|
| Wall, all | 1423.98 → 1411.35 | 10.12 | 0.72 [−0.81, 2.26] | 34/60 |
| CPU, all | 1424.06 → 1409.50 | 11.17 | 0.78 [−0.45, 2.26] | 35/60 |
| Wall, stock first | 1424.21 → 1402.08 | 32.52 | 2.23 [−0.22, 3.46] | 19/30 |
| CPU, stock first | 1424.35 → 1400.79 | 32.54 | 2.23 [0.41, 3.45] | 20/30 |
| Wall, profile first | 1422.04 → 1426.81 | −2.31 | −0.17 [−2.51, 1.48] | 15/30 |
| CPU, profile first | 1422.12 → 1427.13 | −2.35 | −0.17 [−2.51, 1.48] | 15/30 |

Launch order changed the sign. Neither order approached the 5% loss
limit. Submission wall p99 savings by block were 0.04%, 3.63%, −0.16%,
2.67%, 0.06% and 0.26%. CPU savings were 0.41%, 3.63%, −0.17%, 2.68%,
0.06% and 0.26%. Some other submission statistics worsened. The median
paired total per 181 frames grew by 294 µs wall and 298 µs CPU. The
single largest wall observation rose from 2.293 to 2.389 ms.

| Span | p95 ms | p99 ms | Paired p99 saving [95%] | Median total ms | Actual maximum ms |
|---|---:|---:|---:|---:|---:|
| Submit wall | 1.222 → 1.219 | 1.424 → 1.411 | 0.72% [−0.81, 2.26] | 159.978 → 159.874 | 2.293 → 2.389 |
| Submit CPU | 1.222 → 1.219 | 1.424 → 1.410 | 0.78% [−0.45, 2.26] | 160.009 → 159.893 | 2.293 → 2.389 |
| Step and publication | 3.450 → 3.009 | 6.983 → 6.130 | 12.23% [11.75, 12.59] | 253.037 → 223.206 | 8.092 → 7.208 |
| Full offscreen frame | 22.161 → 20.706 | 23.610 → 21.708 | 8.24% [8.00, 8.43] | 3019.502 → 2913.393 | 27.934 → 22.979 |

Step p95 saved **12.69% [12.15, 13.05]** against the 10% target
(12.79% stock first, 12.65% profile first). Full-frame p95 saved
**6.71% [6.34, 7.10]** (6.77% and 6.65%). Both improved in 60/60 pairs.
Other paired p99 estimates ranged from −0.18% for step CPU and −0.03%
for GPU to 12.85% for callback wall and 13.19% for callback CPU.
All passed the 5% limit. Of 10,860 frames per arm, 5,454 → 5,077
exceeded 16.67 ms and zero exceeded 33.33 ms. No replay step exceeded
either threshold. These overlapping spans come from serialized offscreen
Metal. Interactive pacing and displayed FPS remain unmeasured.

## Fixed frames and exploratory attribution

Each fixed step improved in every pair. Values are medians. The two
submission columns report paired savings in µs. Full frame includes
the other work on the same zero-based frame, reaching tape tick +1.

| Frame | Submit wall µs saved | Submit CPU µs saved | Step ms | Full frame ms | Paired full-frame saving |
|---|---:|---:|---:|---:|---:|
| 0 | 6.52 | 6.48 | 7.625 → 6.950 | 21.466 → 20.716 | 3.51% |
| 45 | −5.94 | −6.21 | 6.983 → 6.130 | 20.664 → 19.723 | 4.40% |
| 47 | 8.625 | 8.42 | 1.798 → 1.545 | 15.097 → 14.735 | 2.27% |
| 101 | −11.71 | −11.63 | 3.932 → 3.428 | 21.548 → 20.737 | 3.92% |
| 102 | −15.125 | −15.125 | 3.635 → 3.158 | 20.514 → 19.788 | 3.64% |
| 169 | −5.48 | −5.46 | 1.720 → 1.545 | 24.308 → 22.354 | 8.23% |

Frame 0 was the worst submission on both clocks in all 120 launches.
Frame 47 accounted for 45 stock and 43 profile p99 submissions on
each clock. Frame 45 accounted for seven stock and 12 profile wall
observations at p99, seven stock and 13 profile on CPU. Frame 169
was the full-frame maximum in 56 stock and 58 profile runs. The
overall slowest stock frame was 88. Frame positions describe where
time accrued and cannot establish why order mattered.

[Process statistics](process.csv) · [Paired estimates by order](summary.csv) ·
[Block medians](blocks.csv) · [Pooled frame counts and peak locations](pooled.csv) ·
[Submission ranks and concurrent frame times](attribution.csv).
The first column in blocks.csv is the block number. The two count
metrics over16 and over33 use strict 16.67 and 33.33 ms thresholds.
For counts the gain column reports fewer misses. Other gains are percent.
All durations use ms except columns ending in _us.

## Checks and reproduction

The approved Dec 29 2026 run started at 09:25:00 UTC and completed
at 09:32:09, inside the 510-second cap. Live preflight recorded
91.57% idle in the last sample, 6.0 GiB available and no thermal
warning or competing project workloads. Every M3 Max launch reported
normal thermal state and low-power mode off. Each used the same four
configured physics workers, 3456 × 2234 offscreen Metal, 4× MSAA,
one frame in flight, 30 held views of tape tick zero and fresh private
homes. All 120 matched the expected nonclock rows and KFR and PNG bytes.
The [driver](run.py) compared each capture to the old control and
recorded hashes before linking duplicates to the first new capture.

Both pre/post checks passed the original [295 inputs](../profile-lunar/inputs.csv).
The [stock and profiled binaries](../profile-lunar/identity.csv) are
ce133871 and df780650 from b7be6886 with [profile 02e26223](../profile-lunar/profile.json).
The launch and verification code matched the earlier archived method.
All earlier evidence is read-only. The new local directory is
`/private/tmp/astral-23-profile-submit-99b99a9a-99b/target/submit`.
It retains the full preflight, controls, logs and all capture paths.

[Portable archive](evidence.zip) SHA-256
`6198c83159407afaaf75f6697c0fbcd6a90b1239a32f47db8b095bfd95fff273`
contains every raw CSV, launch log, control row, endpoint digest and
a preflight summary. The [reducer](reduce.py) checks hashes, order and
reference fields. Image bytes and executable checks require local originals.
The extracted archive reproduced all five CSV tables byte for byte under
Python 3.15.2. From the repository root, use a fresh directory.

```sh
set -eu
d=benchmarks/encounters/profile-submit
out=$(mktemp -d)
unzip -q "$d/evidence.zip" -d "$out"
python3 -B "$d/reduce.py" "$out" "$out/reduced"
for name in process summary blocks pooled attribution; do
    cmp "$d/$name.csv" "$out/reduced/$name.csv"
done
```

Read-only eligibility and schedule verification in the retained worktree
use the original source paths.

```sh
u=/private/tmp/astral-23-profile-lunar-b7be6886-99b/target/lunar
x=target/submit
python3 -B "$d/run.py" "$u/build" "$u" plan "$x" | cmp - "$d/order.csv"
python3 -B "$d/run.py" "$u/build" "$u" check "$x" | cmp - "$x/eligible.log"
```

The one authorized invocation used `run.py "$u/build" "$u" reserved "$x" 2026-12-29T09:25:00+00:00`
with unbuffered Python and bytecode writes disabled. Output went to
`$x/series/run.log`. [Bundling](bundle.py) used `bundle.py "$x" "$u"`.
All launches completed on the first attempt.

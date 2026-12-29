# Ordered terrain queries in two-Saturn V crashes

`23-fast-stencil` · Across **60 fresh, randomized pairs**, the three
terrain changes together reduced the 500 m/s p95 by **10.40%**. The
95% interval barely clears the 10% criterion. The 250 m/s p95 improved
**7.13%**, below the same criterion. The single-vehicle control gained
**6.73%**. None of the p99 intervals included a 5% regression. At 500 m/s,
tick 32 still exceeds 16.67 ms on every run. The 8 km/s oblique
ground strike still exceeds 33.33 ms on three steps per run.

This is a performance result for the existing physics model. The
separate structural guard and ground sweep need a combined replay and
measurement before extending this conclusion to a playable build.

## Confirmation

Times in ms are medians of within-process statistics. Max is the single
longest tick in any measured run. The counts cover all measured ticks.
The parked cases each contribute 10,860 ticks per arm and fly contributes
72,000. No measured trials are excluded.

| Case | Arm | Total | p95 | p99 | Peak | Max | Worst tick × runs | >16.67 | >33.33 |
|---|---|---:|---:|---:|---:|---:|---|---:|---:|
| 500 | stock | 507.164 | 7.631 | 17.190 | 25.369 | 26.342 | 32 × 60 | 118 | 0 |
| 500 | stencil | 448.700 | 6.820 | 15.345 | 22.952 | 23.936 | 32 × 60 | 60 | 0 |
| 250 | stock | 259.647 | 3.663 | 7.276 | 7.769 | 8.528 | 0 × 59, 45 × 1 | 0 | 0 |
| 250 | stencil | 239.172 | 3.413 | 6.904 | 7.668 | 8.118 | 0 × 60 | 0 | 0 |
| fly | stock | 444.925 | 1.357 | 2.142 | 9.846 | 10.282 | 760 × 58, 633 × 2 | 0 | 0 |
| fly | stencil | 420.757 | 1.269 | 2.093 | 9.694 | 10.226 | 760 × 55, 633 × 5 | 0 | 0 |

The [paired effects](confirm-effects.csv) are percent saved with 95%
block-bootstrap intervals. [Per-process statistics](confirm-blocks.csv)
include the index of every observed peak. At 500 m/s, stock misses came
from tick 32 on all 60 runs and tick 33 on 58. The candidate eliminated
all tick 33 misses. The exact 60 Hz budget and 16.67 ms threshold gave
the same counts here.

| Case | Total | p95 | p99 | Peak |
|---|---:|---:|---:|---:|
| 500 | 11.72 [11.43, 12.11] | 10.40 [10.03, 10.90] | 10.80 [10.32, 11.21] | 9.60 [9.30, 9.79] |
| 250 | 7.88 [7.74, 8.02] | 7.12 [6.59, 7.56] | 4.97 [4.76, 5.40] | 1.27 [0.69, 1.91] |
| fly | 5.61 [5.25, 5.88] | 6.73 [6.28, 7.21] | 2.08 [1.03, 2.90] | 1.53 [1.27, 1.73] |

The 500 m/s result lies close to the threshold. Its paired median p95
gain was 10.49% in the 30 stock-first blocks and
10.26% in the 30 candidate-first blocks. Keep each workload separate.
A gain in headless physics does not establish a presentation-time gain.

### Fixed ticks

| Case | Tick | Stock → stencil ms | Paired saving % [95% interval] | Floor rejects |
|---|---:|---:|---:|---:|
| 500 | 32 | 25.369 → 22.952 | 9.60 [9.30, 9.79] | 97 |
| 500 | 33 | 17.190 → 15.345 | 10.80 [10.32, 11.21] | 78 |
| 250 | 45 | 7.276 → 6.904 | 4.97 [4.76, 5.40] | 0 |
| 250 | 101 | 4.351 → 3.898 | 10.05 [9.48, 10.75] | 22 |
| 250 | 102 | 3.988 → 3.618 | 9.05 [8.55, 9.78] | 21 |
| fly | 760 | 9.846 → 9.688 | 1.58 [1.41, 1.74] | 0 |

### Supplemental single-worker cases

Each trajectory has only three to five ticks. Nearest-rank p95 and p99
therefore both equal its peak. Times are in ms and savings in percent.
The final column counts ticks above 16.67 and 33.33 ms for each arm,
including both repetitions. Both thresholds and both arms yielded identical
counts in every case. The intervals describe these short replays only.

| Case | Total stock → stencil | Total saving [95%] | p95 and p99 stock → stencil | p95 and p99 saving [95%] | Misses per arm |
|---|---:|---:|---:|---:|---:|
| pair-head | 2.4839 → 2.4816 | 0.02 [−0.26, 0.29] | 0.7433 → 0.7429 | 0.08 [−0.20, 0.38] | 0 |
| pair-glance | 16.8083 → 16.7556 | 0.23 [0.06, 0.47] | 12.4676 → 12.4433 | 0.28 [0.00, 0.40] | 0 |
| pair-opposed | 3.9297 → 3.9219 | 0.12 [−0.06, 0.41] | 0.9800 → 0.9777 | 0.16 [−0.15, 0.58] | 0 |
| pair-clear | 0.0283 → 0.0283 | 0.69 [−0.60, 1.48] | 0.0130 → 0.0130 | −0.08 [−0.98, 0.80] | 0 |
| pair-slow | 1.5417 → 1.5388 | 0.03 [−0.26, 0.17] | 0.3434 → 0.3440 | −0.27 [−0.65, 0.20] | 0 |
| tank-head | 0.0412 → 0.0414 | −0.37 [−1.37, 0.30] | 0.0248 → 0.0252 | −1.23 [−1.94, −0.25] | 0 |
| tank-slow | 0.0310 → 0.0312 | 0.00 [−1.01, 0.86] | 0.0130 → 0.0133 | −1.61 [−3.24, 0.00] | 0 |
| tank-clear | 0.0107 → 0.0106 | 1.08 [0.48, 2.14] | 0.0052 → 0.0051 | 1.62 [0.81, 2.80] | 0 |
| ground-normal | 13.9821 → 12.7120 | 8.77 [8.51, 9.38] | 5.4423 → 4.9745 | 8.57 [8.04, 9.08] | 0 |
| ground-oblique | 168.9144 → 151.1038 | 10.44 [10.15, 10.85] | 61.9898 → 58.7784 | 5.16 [4.80, 5.53] | 360 |
| ground-earth-intact | 0.4014 → 0.3943 | 1.70 [1.42, 2.11] | 0.3459 → 0.3407 | 1.41 [1.16, 1.93] | 0 |
| ground-clear | 0.0433 → 0.0432 | 0.12 [−0.24, 0.29] | 0.0224 → 0.0224 | 0.18 [−0.19, 0.37] | 0 |
| ground-slow | 0.0793 → 0.0688 | 13.27 [13.03, 13.72] | 0.0259 → 0.0224 | 13.61 [12.92, 14.08] | 0 |

The oblique case missed both limits on 360 of 480 measured ticks per
arm. The 8 km/s glancing case still used 422 trials, 2,693 casts and 15
refinements on tick 2. Its median tick fell from 12.468 to 12.443 ms.
The comparison preserves the original [overlap observations](../work/README.md).
In particular the 16 km/s opposed case reached 392.392 mm after fracture,
past the 300 mm limit. Confirming identical results cannot repair that
failure or certify continuous recovery. Model changes to address breakup
must be tested separately.

## Pilot and selection

In the earlier [12-block pilot](pilot-blocks.csv), the full candidate led
both alternatives in each primary median total and p95. Compared with the
two caches alone, the added lists saved 9.45%, 2.76% and 5.91% p95 on
500, 250 and fly. The new confirmation uses only stock and the full
candidate. No pilot timings contribute to its intervals.

| Pilot case | Stock p95 ms | Both caches | With lists | With lists vs stock, paired % [95%] |
|---|---:|---:|---:|---:|
| 500 | 7.666 | 7.367 | 6.658 | 13.62 [10.79, 14.10] |
| 250 | 3.672 | 3.486 | 3.407 | 6.69 [5.84, 7.58] |
| fly | 1.372 | 1.336 | 1.264 | 7.59 [6.84, 8.42] |

The [pilot effects](pilot-effects.csv) include every arm, secondary
case and fixed tick. At 500 m/s, stock had 24 misses above 16.67 ms
and each candidate had 12. No primary tick exceeded 33.33 ms.


## What the lists save

The [instrumented post-cache profile](profile.csv) still placed 64% of
accounted fragment phase time in motion through the ground sweep at
500 m/s, 61% at 250 m/s and 45% on the fly control. These are sums of
worker measurements in a play build, including instrumentation. They
include concurrent work and do not measure the release critical path.
The phase measurements used the build with GRID unset. A second pass
counted candidates
for an ideal list with no capacity limit. At 500 m/s it retained 4.22
million of 15.99 million point visits and found 8,317 queries with overfull lists.
That estimate motivated the bounded candidate.

The original index uses 64 m cells and successively larger powers of two,
all aligned to the same coordinate origin. Every half-open 4 m tile lies
in one cell per scale, including on the negative side of a boundary.
A miss walks those cells once in stock order, using the tile centre and
2.001 m per-axis padding for block bounds, trough reach and crater or
manual-cut extents. The 1 mm allowance covers coordinate rounding only
in this rejection test. A retained cut still runs the exact point test.
The list never combines buckets across a cell boundary. Neighbouring
samples can therefore use different lists without duplicating a cut.

Each worker adds 128 direct-mapped slots for each of two snapshots,
16 KiB total. A slot holds the body and integer tile key and up to
16 IDs. Source pointers are guarded by live weak references. Eviction
and same-count stroke changes clear the affected table. Overflow caches a
marker and falls back to the original full walk. Exceptional coordinates
also use that path. The base height, clamp, clock, solver and damage remain
unchanged.

These [observed candidate counts](lists.csv) come from a separate build.
Direct is the original point walk on each actual depth miss, recorded
alongside the candidate. Kept and fallback count exact point samples.
Rebuild counts the cut IDs examined to make new lists. The two kinds
of check have different costs. Residency can vary with worker assignment,
so compare counts within this run. All observed digests matched stock.

| Four workers | Depth misses | Warm lists | Direct | Kept | Fallback visits | Rebuild IDs | Point samples avoided |
|---|---:|---:|---:|---:|---:|---:|---:|
| 500 | 1,622,791 | 1,587,404 | 15,856,685 | 3,621,367 | 512,514 | 319,352 | 11,722,804 |
| 500 tick 32 | 75,452 | 72,668 | 412,129 | 173,735 | 0 | 15,095 | 238,394 |
| 500 tick 33 | 51,901 | 50,433 | 479,180 | 227,077 | 892 | 11,206 | 251,211 |
| 250 | 714,010 | 694,170 | 7,016,317 | 476,204 | 1,106,388 | 266,970 | 5,433,725 |
| 250 tick 45 | 12,319 | 11,722 | 23,664 | 8,744 | 0 | 1,089 | 14,920 |
| 250 tick 101 | 10,894 | 10,571 | 95,522 | 7,802 | 2,682 | 3,602 | 85,038 |
| 250 tick 102 | 9,930 | 9,686 | 81,411 | 7,136 | 1,062 | 2,409 | 73,213 |
| fly | 410,650 | 404,573 | 9,219,757 | 2,345 | 2,177,022 | 117,899 | 7,040,390 |
| fly tick 760 | 7,542 | 7,541 | 20 | 5 | 0 | 1 | 15 |

There were 8,278, 15,292 and 29,806 fallback queries respectively.
The stock [trial outcomes](../work/trials.csv) include 97 and 78 floor
rejections at 500 ticks 32 and 33, zero at 250 tick 45 and fly tick 760,
and 22 and 21 at 250 ticks 101 and 102. The list does no work in
pair-glance, pair-head, ground-normal or ground-oblique. Improvements in
these cases cannot be attributed to avoiding cut IDs.

## Experiment design

Compare stock `4d371a116782c2a6d87f27c48b97ba2ba857f063`,
both [previous cache candidates](../work/README.md) together
(`31812095`, `e1bf8493`) and that pair plus `ce8a3689`. The last build
adds only the ordered terrain lists. None of the breakup, sweep or
allocation experiments participates. Models and orbital propagation are
unchanged. These are headless measurements on the same 14-core M3 Max
with rustc 1.101.0, macOS 27.2.1, the frozen lockfile and no default
features. They do not measure rendering or presentation.

The unmodified release saturn_crash driver measures each call to
`Flight::step(1./60.)` using four physics workers. The parked scenarios
use two complete lunar stacks. The pilot and confirmation both keep the
full trajectory, including the first tick and every shortened tick.
Each primary scenario and arm starts in a separate process. Block zero warms
the binaries and is retained but unscored. [run.py](run.py) shuffles the
scenario order for each block, independently assigning each scenario a
shuffled balanced list of arm orders using seed 0x23FA57. The pilot uses
all six permutations twice per scenario. Each small-craft process also
runs the ground controls. This separate single-worker process repeats each
of the [13 fixtures](../work/small.csv) twice, retaining both runs and
using their median per block. Small-case intervals describe process variation only.

For each block compute the nearest-rank percentiles within the trajectory,
the largest step and its index, counts above 16.67 ms, 33.33 ms and
the exact 60 Hz budget, fixed tick times and total. Report the median
paired percentage saved, positive for a speedup. Percentages are computed
within each matched block before taking the median. The count effects are
differences in ticks. Each marginal interval uses the 2.5th and 97.5th
percentiles of 10,000 bootstrap medians resampling whole paired blocks.
The [reader](analyze.py) reuses random ranks, seeded with 0x23FA57 plus
block count. No comparison pools the two impact speeds.

[Raw archive](raw.zip) includes the original per-tick timings, excluded
warm-ups, UTC process order, preflights, cold traces, diagnostics, build
logs and patches. The unchanged stock and two-cache binaries match their
earlier SHA-256 records. All release executables link only libSystem.
The depth and tangent caches were identified with nm. Both new binaries
also have the inlined neighborhood source string, include the new source
in Cargo dependencies and increase Mach-O thread data from 69,312 to
85,696 bytes. Only the secondary executable has the two setup functions.
The first secondary compile stopped for another reservation and completed
in its private target after release. The Rust tests were appended in a
cfg(test) block after freezing the measured source. The hashes of the
runtime portion appear in pre-test-source.sha.

Independent `--trace` or `trace` processes with one and four workers
match every stock state digest across all three arms. The clock records
also match every non-time gameplay field in the original
[tick records](../work/ticks.csv) and supplemental fixtures. This covers
elapsed simulation, contact counts, trial counts and refinements,
debris, losses and terrain revisions. Instrumented and timing binaries
are distinct. A trace match retains the original high-speed limitations
and cannot demonstrate a new overlap bound.

The pilot ran Dec 29 UTC 04:32:30–04:33:32 and the confirmation
04:35:30–04:38:44. The latter balanced 30 stock-first and 30
candidate-first starts independently for each workload, plus one
unscored pair. All 644 launches across both windows completed.
No other compiler or simulation was visible in the top 21 CPU processes
at either preflight. The largest observed process shares were 12.1%
of one core for plugin-container and 35.9% for codex respectively.
The desktop remained active. There was no continuous isolation audit,
CPU pinning or frequency lock. Both windows used unchanged executables.

## Reproduce

Use Python 3.10+ from the repository root. Keep the
[cache pilot evidence](../work/README.md) in the adjacent work directory.
The archived patches reconstruct the variants directly from stock.
The first commands check the raw measurements without building or timing.

```sh
set -eu
d=benchmarks/encounters/high-speed/stencil
out=$(mktemp -d)
python3 -B "$d/analyze.py" "$d/raw.zip" "$out" stencil
python3 -B "$d/counters.py" "$d/raw.zip" "$out"
for file in pilot-blocks pilot-effects confirm-blocks confirm-effects lists profile; do
    cmp "$d/$file.csv" "$out/$file.csv"
done
```

To rebuild, give each arm and fixture type its own target. The following
checks the two worker counts in fresh processes, then runs the 41
targeted Rust tests and one ignored probe in the candidate tree.

```sh
export CARGO_BUILD_JOBS=1 RUSTC_WRAPPER= CARGO_INCREMENTAL=0
unset CARGO_TARGET_DIR
mkdir "$out/cold"
for arm in stock both stencil; do
    mkdir "$out/cold/$arm"
    for mode in saturn small; do
        dir="$out/$arm-$mode"
        python3 -B "$d/export.py" "$dir" "$arm" "$mode"
        exe=saturn_crash
        if [ "$mode" = small ]; then exe=fast_work; fi
        (cd "$dir" && cargo build --jobs 1 --offline --frozen --release --no-default-features --example "$exe")
        cp "$dir/target/release/examples/$exe" "$out/cold/$arm/"
    done
done
python3 -B "$d/../work/check.py" "$out/cold" stock both stencil
(cd "$out/stencil-saturn" && CARGO_PROFILE_TEST_OPT_LEVEL=0 cargo test --jobs 1 --offline --frozen --no-default-features --lib -- terrain::edits t05_dry_debris a_projection_through an_earlier_remote_fracture fleet_probe t02_short guided_landing --test-threads=1)
```

Reserve an idle host for each timed run. The primary commands use
`parked 500 181`, `parked 250 181` and `fly 120 1200`. The reader
rejects unexpected process order, time or workload mismatches, missing
ticks and altered digests. Each child has a timeout.

```sh
python3 -B "$d/run.py" "$out/pilot" "$out/cold" stock both stencil >"$out/pilot.log"
python3 -B "$d/run.py" "$out/confirm" "$out/cold" stock stencil >"$out/confirm.log"
python3 -B "$d/analyze.py" "$out" "$out/new" stencil
```

For diagnostics use separate fresh exports with `both profile` or
`stencil observe`. Build saturn_crash with `--profile play` in the
profile tree. Run each primary case with four workers and `--trace`,
once with GRID unset and once with GRID=1. Keep stderr separately as
cached-profile and grid-post logs. In the observation tree build both
examples with `--profile play` and `CARGO_PROFILE_PLAY_OPT_LEVEL=1`.
Use check.py with an obs subdirectory of binaries as the only arm.
The [counter reader](counters.py) documents the raw column order.
The original exports and binaries are retained at
`/private/tmp/astral-23-fast-work-4d371a11-b7b/target`.

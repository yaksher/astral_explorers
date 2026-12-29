# Fragment retries after a floor rejection

## Decision and release pilot

Keep [the checkpoint change](prefix.patch) offline. It saved about 0.72 ms at the median of tick 32, yet that tick exceeded a 60 Hz frame in all twelve runs. The other primary crash changed very little. This is a screen of twelve matched four-worker process pairs per case, below the [validation](../../../../design/validation.md) sample requirement. The second experiment moves [copies into the existing jobs](claim/README.md) and uses its own stock runs.

| Case | Total ms | p95 ms | p99 ms | Peak ms | Worst ms | >16.67 / >33.33 ms |
|---|---:|---:|---:|---:|---:|---:|
| 500 stock | 449.334 | 6.859 | 15.460 | 23.033 | 23.800 | 12 / 0 |
| 500 checkpoint | 444.984 | 6.718 | 15.162 | 22.316 | 23.520 | 13 / 0 |
| 250 stock | 239.325 | 3.409 | 6.845 | 7.653 | 8.189 | 0 / 0 |
| 250 checkpoint | 239.180 | 3.436 | 6.934 | 7.636 | 7.941 | 0 / 0 |
| Fly stock | 429.597 | 1.285 | 2.117 | 9.668 | 10.110 | 0 / 0 |
| Fly checkpoint | 434.473 | 1.290 | 2.190 | 9.852 | 10.174 | 0 / 0 |

Totals, percentiles and peaks above are medians over runs. Worst and stall counts cover all measured calls. At 500 m/s, 12 of 2,172 stock calls and 13 of 2,172 checkpoint calls exceeded 16.67 ms. Both arms missed in 12 of 12 runs. The extra checkpoint miss occurred on tick 33 in block seven. At 250 and fly there were zero misses in 2,172 and 14,400 calls respectively per arm and zero of 12 runs with a miss in each case. None of these cases exceeded 33.33 ms. Oblique ground exceeded both thresholds in 36 of 48 calls per arm and 12 of 12 runs. Ground ridge exceeded 16.67 ms on 24 of 48 calls in 12 of 12 runs, without exceeding 33.33 ms.

In both trials the reports also separate exact 60 Hz misses (`over_budget`) from the rounded thresholds. Paired effects below are medians of within-block percent changes, with 95% percentile intervals from 10,000 resamples of pairs. Negative is faster.

* At 500 m/s tick 32 improved in eleven pairs, −3.009% [−3.495, −1.937]. Tick 33 improved 1.360%. Total fell 0.848% and p95 changed −1.035% [−2.661, +0.761].
* At 250 m/s tick 45 changed +0.758%, tick 101 −1.346% and tick 102 +0.011%. Total changed +0.005% and p95 +0.606% [−0.985, +1.527].
* Fly tick 760 changed +1.181%, total +0.443% and p99 +2.113% [+0.632, +3.421].

The isolated pilot ran on Apple arm64 with rustc 1.101.0 in release mode. On Dec 29 at 05:59:16–20 UTC the one-minute load was 4.33 falling to 4.30, with 87–92% CPU idle across the four interval samples and no competing project workload seen. The 104 processes ran from 05:59:30 to 06:00:06 UTC. Eight warm-ups were excluded. See [summary](summary.csv), [individual blocks](blocks.csv) and [paired effects](effect.csv) for every case. Unpack [all rows](rows.tar.xz) into a new directory, then run `python3 -B analyze.py UNPACKED OUTPUT` here to recompute the reports. The [archiver](archive.py) omits machine-specific process lists.

Verify **both** archived comparisons without running the game. From the repository root use a new output directory and Python 3.10+ with assertions enabled.

```sh
bash benchmarks/encounters/strike/retry/recheck.sh target/retry-recheck
```

## What repeats

`23-strike-retry` starts from `745014cfc0dc218d7e23eb528278aedfe56a8138`, models 451/452. The [untimed shadow](shadow.py) observes the original Saturn V pair, pilot and mast geometry, control times and participant order. It compares serialized fragment state and additional attitude scratch, then compares the entire prepared attitude including entries, gimbal targets and incident heat, torque, step bound, thrust axis, fin command and travel, and ablation power. It compares bytes directly for these records. It does not use a digest to authorize reuse.

In the one-worker [opportunity counts](shadow.csv), tick 32 at 500 m/s rejected 97 of 177 candidate trials. Of 3,138 visits in the final floor group of each trial, 1,010 revisited the same slot on the directly following shorter trial at the same start with the same terrain snapshot and no support links. All 1,010 preparations matched. Only 209 retained the same first requested thermal endpoint. The final time changed on 921 visits. Where both sides measured the starting gap, all 908 agreed. Of those 908, the first end gap changed in 530. The four-worker shadow made 428 speculative claims beyond the serial stopping slot. Claims vary with scheduling, while the stopping slot follows serial traversal priority.

A [recorded counterexample](divergence.csv) occurs at tick 32, slot 25, epoch 0.5388637805658643 s. The two-part assembly starts 0.566984 mm inside the surface. With the same initial loads, a trial ending at 0.5402292671766156 s sees +2.910050 mm and no ground boundary. The next, shorter trial ending at 0.5398200421540426 s sees −1.287016 mm and **does** return a ground boundary. Substituting the longer result would miss contact. In the extract, trial one stopped at slot 9 after the recorded slot 25 visit. Trial two repeats slot 25 at that earlier stop time. These are internal probes of a discarded trial. The negative starting gap measures the apron contact query, not intercraft penetration.

| Case | Tick | Serial floor rejects | Equal preparations | Equal first request | Equal recorded segments / total |
|---|---:|---:|---:|---:|---:|
| Parked 500 | 32 | 97 | 1,010 | 209 | 1,016 / 6,729 |
| Parked 500 | 33 | 78 | 1,000 | 212 | 1,016 / 5,984 |
| Parked 250 | 45 | 0 | 0 | 0 | 0 / 0 |
| Parked 250 | 101 | 22 | 115 | 26 | 108 / 1,219 |
| Parked 250 | 102 | 21 | 129 | 29 | 145 / 1,196 |
| Fly 120 | 760 | 0 | 0 | 0 | 0 / 0 |

The last column counts equal successive terrain start/end epochs and gaps, and equal motion start/end times and boundaries, stopping at the first unequal record. It is a screen. Two chords can reach the same root from different brackets. Internal fleet replays can visit more than one group per trial. [count.py](count.py) uses the final group and excludes cross-replay matches. `busiest` and `busiest_fresh` sum the maximum slot count on one worker per group before and after discounting repeated preparation. They measure counts, not time. Four-worker scheduling, extra claims and worker distribution are observer-dependent. At 500 tick 32 a full force cache would write about 1.15 MB and read 0.56 MB of serialized load records on one worker. These are byte proxies, without allocation, indexing or native padding.

## Work on the path to the last worker

The [group counts](work.csv) include **all** floor probes, including nested shorter replays. At 500 tick 32, 176 of 177 trials ran at least one such probe. With one worker, rejected attempts took 3,018 of 6,832 material and motion segments. The subsequent 97 shorter retries took 4,369. These subsets overlap because 35 retries also rejected, accounting for 1,397 segments. The union accounts for 5,990 segments. A rejected probe stopped after 1,043 of 2,576 possible fragment visits in total. The other 1,533 visits were already avoided by the stock stop rule.

In the four-worker shadow, a group cannot finish before the worker processing the largest number of segments completes its assigned work. Sum these per-group maximum counts to estimate the exposed work. This is an untimed measure of load, since individual segments have unequal cost and the observer changes scheduling. For tick 32 this measure was 2,955 segments, including 1,724 on rejected probes and 1,639 on shorter retries, with 671 in both. Rejected probes alone caused 428 extra speculative claims. At 250 tick 101 rejections account for 418 of 702 exposed segments and at tick 102 for 374 of 634. At tick 45 and fly tick 760 there was no multi-ship floor work. In [work.py](work.py), `longest_piece` sums the maximum segment count of one fragment per group. Neither count identifies elapsed time or the worker that actually returned last.

## Exact checkpoint experiment

The trial saves one full private fragment and the unconverted integration arc per slot after the third uninterrupted segment. Three steps amortize the deep copy over multiple thermal, structural and ground solves. The candidate keeps the original loop, newest-first claims, earliest serial stop, restoration of speculative claims and full shorter-root search. A saved state must satisfy all of the following.

* A multi-ship floor probe starts from the same immutable world with no support links, unchanged terrain snapshot and a short request (at most one control interval). There is no external contact load in this path.
* Within the measurement, a sequence number changes on every iteration except the immediate continuation of a rejected probe, without compression or support work. The storage lives only for this call to the propagation loop. There is no reuse across accepted motion, contact response, topology, stage or source changes. A retry requires the same paired/unpaired stop policy.
* Each of the first three steps has positive duration and reaches its full requested `until`. A shortened chord, zero-time replan, interruption, settling or breakup cannot create a checkpoint. Every step reaches the normal loop continuation, so all tests for early return still run.
* The target must be **strictly later** than the checkpoint. With the short-step cap, the target enters each integrated prefix only through a minimum with the intrinsic step bound and final-endpoint tests. The prefix was strictly interior on both paths, so both choose the same bound. At equality or inside the prefix the ordinary solver starts from the original state. The partial last chord always runs to its own target.

[prove.py](prove.py) runs only in an instrumented copy. For each actual reuse it also clones the original source, runs the cold solver to the *new* target and checks the checkpoint time, each remaining segment's start, request, accepted time, onset, boundary and settling decision, loop exit branch, serialized fragment and debug representation. For the first 32 recorded writes in each process, the script forces a target inside the third step, one representable time before its end, at its end, one time after it and at the original target. It also tries a stale sequence containing a poisoned position and the opposite participant policy. The cache must miss both.

[Observed proof totals](proofs.csv) cover the first 34 ticks at 500 and 103 at 250 with one and four workers. All 844 natural hits, 640 endpoint probes and 256 invalidation probes matched. Eighteen of the natural hits stopped short of the target. The one-worker 500 tick 32 used 81 copies and made 203 stores for 243 skipped segments. At 250 ticks 101 and 102, 36 stores yielded only four hits. The four-worker proof includes speculative claims. The shadow counts omit non-final groups, while the checkpoint probe records every multi-ship group. Neither diagnostic binary was timed.

## Reproduction

Use Python 3.10+ with assertions enabled and an unused output directory under `target`. The executable identity checks use macOS Mach-O tools. This is a CPU-only experiment. Both arms export the same setup helpers with the [existing high-speed fixture script](../../high-speed/work/fixture.py). The release executables use the same unmodified `examples/saturn_crash.rs`. The trial changes exactly `src/debris.rs` and `src/intercraft.rs`. The other 437 files under `src` and all examples, content and native files matched in the timed exports. Keep development, diagnostic and release builds distinct.

From the repository root, run each command to completion before the next build.

```sh
d="$PWD/benchmarks/encounters/strike/retry"
o="$PWD/target/retry-repeat"
mkdir "$o"
bash "$d/shadow.sh" "$o"
bash "$d/build.sh" "$o/stock"
bash "$d/build.sh" "$o/prefix2" "$d/prefix.patch"
bash "$d/check.sh" "$o/proof" "$d/prefix.patch" > "$o/proof.log"
RETRY_THREADS=1,2,4,5 python3 -B "$d/bench.py" check "$o" series stock prefix2
python3 -B "$d/verify.py" "$o"
```

The checker verifies source and executable hashes, fresh optimized artifacts, distinct Mach-O `Debris::step_piece` code ranges, tick digests and all nonclock fields. The tested exports had 16,324 bytes for the original routine and 17,044 for the checkpoint routine. See [identities](identity.csv). Absolute hashes vary with relinking. A separate initial attempt nested inside another checkout silently skipped the patch with `git apply`. Direct comparison caught stock sources in that target. It was excluded before any timing. The reproducer uses `patch -p1` and verifies both intended source files before compilation.

Run the next command **only** in an isolated benchmark window. Record CPU and disk activity, active processes and UTC timestamps first. The optional `RETRY_DEADLINE` is an absolute UNIX timestamp that bounds the final subprocess. Time one release process per case and arm in order-balanced, randomly shuffled blocks. There are twelve measured pairs per case after one excluded warm-up pair.

```sh
python3 -B "$d/bench.py" time "$o" series stock prefix2
python3 -B "$d/analyze.py" "$o/series" "$o/review"
```

The comparison includes the parked Saturn V pair at 500 and 250 m/s over 181 ticks each and the single flying Saturn V with pitch at tick 120 over 1,200 ticks. [Supplemental setups](bench.py) run in one more process per arm each block. They cover the 8 km/s pair, both glancing offsets, opposing 8 km/s craft, common bulk, clear and slow controls, dry tanks, and all eight ground fixtures including the shallow ridge strike. Single short cases have three to five ticks, so nearest-rank p95 and p99 both select the maximum. Step times for the two Saturn V pairs and the flying control are in milliseconds. Tick numbers are zero-based.

At 1, 2, 4 and 5 workers the 1,562 Saturn payloads and nonclock rows per arm agreed with the [reference](../../high-speed/work/ticks.csv). All 91 supplemental steps agreed between arms and worker counts. Timings always use four workers. With the patch applied to the base source, run the following focused tests. The absolute output directory must be unused or belong solely to this build.

```sh
export CARGO_TARGET_DIR="$PWD/target/test-retry" CARGO_INCREMENTAL=0 RUSTC_WRAPPER=
export CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_PROFILE_TEST_DEBUG=0
cargo test -j1 --offline --frozen --no-default-features --lib -- floor_ interrupted_fragment_batches grazing_debris t05_dry_debris t05_debris_ricochet fast_pair fast_ground --test-threads=1
cargo test -j1 --offline --frozen --no-default-features --lib guided_landing -- --test-threads=1
```

Fifteen focused tests and the guided landing passed. One explicit capture driver was ignored as intended. No orbital, replay model, contact tolerance or material change was tested here.

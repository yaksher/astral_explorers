# Fragment heat trials in the Saturn V collisions

`23-strike-loads` · Models 451/452 · Base `745014cfc0dc218d7e23eb528278aedfe56a8138` · Trial `666b6456fe9e719ea95a6c2a569ab73ba75b98e0`.

**Keep the current implementation.** Smaller temperature records cut total cost by 2.22% at 500 m/s and 1.77% at 250 m/s. The paired p95 gains of 1.91% and 3.09% fall short of the [10% target](../../../../design/validation.md). The single vehicle gained 1.26% at p95. The 250 m/s worst tick stayed at 0. Fly peaked at tick 760 on stock and at 633 in nine of the 12 trial runs. At 500 m/s, tick 32 still missed 60 Hz in every pair on both arms, and the slowest observed step grew from 23.3605 to 23.5225 ms.

The small-craft controls independently argue against adoption. Head-on peaks rose 22.45% at 8 km/s closing and 24.58% at 16 km/s. Each added about 0.16 ms, with all 12 pairs slower at each speed, including both process orders. The glancing case rose 4.60% and its interval extends beyond the 5% stress limit. All three kept the same contact and workload history. This pilot does not isolate the cause of the regression. There was no improvement in the number of late ground steps.

This pilot screened the change with 12 measured pairs per workload. The project calls for 30 or more independent pairs and 10,000 warm frames per core workload for adoption. No confirmation or unrelated optimization was attempted. The [process summaries](summary.csv), [paired effects](effects.csv), [raw records](records.zip) and scripts reproduce the decision without adopting the code.

## Release results

All durations in ms, stock → trial. The maximum column gives the slowest individual step and its zero-based tick in each arm. Miss counts cover all measured runs at >16.67 / >33.33 ms.

| Case | Total | p95 | p99 | Peak | Maximum @ tick | Misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 500 | 447.264 → 439.232 | 6.798 → 6.645 | 15.347 → 15.142 | 23.037 → 22.683 | 23.360 @ 32 → 23.523 @ 32 | 12/0 → 12/0 |
| 250 | 238.597 → 234.266 | 3.385 → 3.325 | 6.881 → 6.833 | 7.651 → 7.529 | 8.037 @ 0 → 7.681 @ 0 | 0/0 → 0/0 |
| fly | 417.194 → 409.574 | 1.250 → 1.234 | 2.073 → 2.030 | 9.683 → 9.427 | 10.074 @ 760 → 9.635 @ 633 | 0/0 → 0/0 |

Paired savings in percent with 95% intervals. Positive values favor the trial.

| Case | Total | p95 | p99 | Peak |
| --- | ---: | ---: | ---: | ---: |
| 500 | +2.22 [+0.82, +2.67] | +1.91 [+1.47, +3.61] | +1.67 [-0.69, +2.13] | +1.89 [+0.04, +2.19] |
| 250 | +1.77 [+1.52, +1.99] | +3.09 [+1.20, +4.27] | +0.08 [-0.31, +0.81] | +1.96 [+0.40, +3.06] |
| fly | +1.86 [+1.11, +2.67] | +1.26 [+0.53, +1.97] | +1.64 [+0.44, +2.88] | +3.00 [+2.12, +4.15] |

Fixed ticks selected before timing, independently of which tick ran longest.

| Case | Tick | Median ms | Savings % [95% interval] | Faster pairs |
| --- | ---: | ---: | ---: | ---: |
| 500 | 32 | 23.037 → 22.683 | +1.89 [+0.04, +2.19] | 9/12 |
| 500 | 33 | 15.347 → 15.142 | +1.67 [-0.69, +2.13] | 8/12 |
| 250 | 45 | 6.881 → 6.833 | +0.08 [-0.31, +0.81] | 8/12 |
| 250 | 101 | 3.940 → 3.869 | +2.32 [+0.76, +3.31] | 10/12 |
| 250 | 102 | 3.651 → 3.581 | +2.15 [+0.34, +3.48] | 10/12 |
| fly | 760 | 9.683 → 9.391 | +3.17 [+2.82, +5.41] | 12/12 |

### Additional controls

| Case | Total | p95 = p99 = peak | Peak savings % [95% interval] | Maximum @ tick | Misses |
| --- | ---: | ---: | ---: | ---: | ---: |
| pair-head | 1.528 → 1.882 | 0.55010 → 0.71156 | -22.45 [-32.52, -19.94] | 0.61171 @ 2 → 0.74850 @ 2 | 0/0 → 0/0 |
| pair-glance | 16.535 → 17.115 | 12.354 → 12.937 | -4.60 [-5.32, -3.96] | 13.232 @ 2 → 13.501 @ 2 | 0/0 → 0/0 |
| pair-opposed | 1.871 → 2.277 | 0.55270 → 0.71155 | -24.58 [-27.54, -22.90] | 0.59129 @ 1 → 0.73750 @ 1 | 0/0 → 0/0 |
| pair-clear | 0.02780 → 0.02754 | 0.01285 → 0.01282 | -0.16 [-1.10, +1.62] | 0.01392 @ 1 → 0.01383 @ 1 | 0/0 → 0/0 |
| pair-slow | 1.531 → 1.540 | 0.34187 → 0.34327 | -0.68 [-1.72, +0.88] | 0.35521 @ 1 → 0.35825 @ 1 | 0/0 → 0/0 |
| tank-head | 0.04136 → 0.04057 | 0.02511 → 0.02453 | +2.62 [-0.59, +4.20] | 0.02987 @ 1 → 0.02825 @ 1 | 0/0 → 0/0 |
| tank-slow | 0.03077 → 0.03097 | 0.01276 → 0.01296 | -0.25 [-3.59, +1.23] | 0.01463 @ 0 → 0.01713 @ 0 | 0/0 → 0/0 |
| tank-clear | 0.01052 → 0.01063 | 0.00505 → 0.00507 | -0.20 [-2.94, +1.67] | 0.00525 @ 1 → 0.00637 @ 1 | 0/0 → 0/0 |
| ground-normal | 12.596 → 12.596 | 4.895 → 4.915 | +1.45 [-2.90, +2.63] | 5.114 @ 1 → 5.190 @ 1 | 0/0 → 0/0 |
| ground-oblique | 148.027 → 149.536 | 57.692 → 58.083 | -0.01 [-0.90, +0.57] | 58.582 @ 3 → 59.221 @ 3 | 72/72 → 72/72 |
| ground-earth-intact | 0.38003 → 0.38398 | 0.32909 → 0.33219 | -0.12 [-1.91, +1.23] | 0.37433 @ 0 → 0.39429 @ 0 | 0/0 → 0/0 |
| ground-clear | 0.04038 → 0.04043 | 0.02089 → 0.02094 | -0.10 [-0.81, +0.10] | 0.02396 @ 2 → 0.02400 @ 2 | 0/0 → 0/0 |
| ground-slow | 0.06484 → 0.06588 | 0.02102 → 0.02111 | +0.00 [-0.95, +0.89] | 0.02913 @ 0 → 0.04075 @ 0 | 0/0 → 0/0 |
| ground-ridge | 44.456 → 44.260 | 19.176 → 19.137 | -0.61 [-1.26, +0.62] | 19.882 @ 3 → 20.044 @ 3 | 48/0 → 48/0 |

For the two head-on controls the paired peak increases were consistent in both process orders. With stock first, `pair-head` rose 21.71% and `pair-opposed` rose 25.19%. With trial first they rose 27.27% and 24.28% respectively. The total costs grew 16.72% and 19.80% across the 12 pairs. The 8 km/s oblique ground case still had 72 calls over 33.33 ms on each arm. No single combined score is used.

### Release pilot method

The project reserved the host on 2026-12-29. Only the uninstrumented release comparison ran from 06:34:00 to 06:34:41 UTC. The 06:33:48 preflight showed no competing project jobs among the busiest processes. Load averages were 5.61, 4.14 and 4.15. The most active process was iTerm2 at 15.3% of one core. Ordinary desktop and background services remained present. There was no CPU pinning or continuous load monitor. These are CPU step durations on one machine. No rendering, frame presentation, energy use or cross-machine portability was assessed.

Each workload had one discarded warmup pair and 12 measured pairs of new processes, with six stock-first and six trial-first in shuffled order. Seed `0x745014CF + 12` determines process order. The two parked Saturn V collisions use `parked 500 181` and `parked 250 181`. The single Saturn uses `fly 120 1200`. Each ran at 60 Hz with four physics workers. The separate one-worker driver ran each short case twice per process in fixed order. Ground uses `Run::tick`, pairs use `Flight::step(1/60)`. On the Apple M3 Max (14 cores, 36 GiB, macOS 27.2.1), timer brackets exclude construction, serialization and CSV writing. Every Saturn step advanced to a common epoch for craft and debris. The small driver also asserts that the search limit did not stop advancement. The unmodified Saturn driver has no separate limit flag. All 104 processes including warmups matched the untimed nonclock references, including time reached and workload counts.

Reported values are medians of process statistics. Savings use the median of `100 × (1 − trial/stock)` within pairs. Brackets give marginal 95% percentile intervals from 10,000 resamples of whole pairs, seed `0x23FA57 + 12`. Percentiles use nearest ranks within one trajectory. Short cases have 3–5 steps so p95, p99 and peak coincide. For these cases each process contributes the mean of its two trajectory statistics and all missed steps. The absolute worst step is the raw maximum. Miss thresholds are strict, at 16.67 ms and 33.33 ms. `over_budget` separately uses exactly 1/60 s.

### Physics workload at fixed ticks

The release executable also emitted these counters, identical for every arm and process. Batches count calls to `Workspace::build_tracks` for encounter screening. The parallel scopes below count separate calls to the debris pool. Hits and lost parts are cumulative. Edits show the current terrain revision.

| Case | Tick | Time reached (s) | Trials | Refinements | Casts | Batches | Debris | Edits | Hits | Lost parts |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 500 | 32 | 0.550349754 | 177 | 104 | 2213 | 232 | 27 | 30 | 1471 | 20 |
| 500 | 33 | 0.567016420 | 147 | 79 | 1047 | 212 | 27 | 42 | 1520 | 20 |
| 250 | 45 | 0.776520141 | 57 | 0 | 567 | 100 | 18 | 15 | 334 | 19 |
| 250 | 101 | 1.709853474 | 44 | 23 | 134 | 64 | 25 | 191 | 435 | 19 |
| 250 | 102 | 1.726520141 | 40 | 22 | 109 | 57 | 25 | 202 | 435 | 19 |
| fly | 760 | 12.678291943 | 108 | 0 | 860 | 112 | 9 | 1 | 169 | 20 |

## Where the time went

The earlier terrain profile (evidence commit `8e5d361a`) found many small fragments on the last worker of each batch. A new stock export measured the work inside `Debris::step_piece`. These are **diagnostics only**. The private build used the play profile at opt-level 1, four physics workers, clocks at phase boundaries and three captures under concurrent load. All nine sequences of per-tick digests match the [combined reference](../../high-speed/combined/raw.zip). Clock reads, thread-local counters and locks perturb the work and which worker finishes last.

For each parallel scope we took the physical worker that last left its job loop, summing all loops on that thread within that scope. This captures the work done by a late finisher, including claims that are later undone. It omits queue delay before that worker starts and idle gaps between its loops. Serial means a fragment call outside those worker loops. It excludes the player craft's own dynamics. `scopes.csv` gives the tick, acquisition, pilot, sweep, response and parallel timings, including all workers and the last worker separately. `pieces.csv` splits serial, last and other workers by phase, shape and outcome. Both regenerate from [the archive](records.zip). Each number below is a separate median of three run sums, in ms except the counts. These medians need not add exactly.

| Case and tick | Trial snapshots | Trial advance | Parallel scopes | Last loops | Last pieces | Serial pieces | Single | Linked | Floor attempts | Rejected piece time at floor |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 500 · 32 | 2.585 | 19.171 | 203 | 13.278 | 12.924 | .311 | 9.752 | 3.475 | 97 | 6.823 |
| 500 · 33 | 1.949 | 12.807 | 153 | 8.865 | 8.555 | .010 | 7.056 | 1.503 | 78 | 4.903 |
| 250 · 45 | .860 | 4.493 | 70 | 2.039 | 1.839 | 0 | .603 | 1.293 | 0 | 0 |
| 250 · 101 | .611 | 3.254 | 44 | 2.028 | 1.946 | 0 | 1.576 | .339 | 22 | .881 |
| 250 · 102 | .516 | 3.053 | 40 | 1.931 | 1.831 | 0 | 1.502 | .387 | 21 | .877 |
| Fly · 760 | .328 | 7.985 | 0 | 0 | 0 | 7.525 | 6.283 | 1.242 | 0 | 0 |

Single and linked are the calls without and with an assembled frame at entry, across serial and last. Parked calls have their own bucket. Floor attempts count starts still attributed to the floor outcome after restart accounting. The floor time column covers the same two lanes in attempts rejected before the sweep, including a rebound guard where applicable. It overlaps the other columns. At 500 tick 32 these lanes also spent .221 ms on sweep rejects, .537 ms on internal restarts and 1.576 ms reaching trial endpoints beyond the first hit. At 250 tick 45 over half of the measured piece time went to linked fragments and no floor retries occurred. Fly tick 760 was entirely serial for fragments. The two parked collisions had 3,467 and 2,274 parallel scopes across their full runs.

| Case and tick | Lane | Calls | Torque | Ablation | Thermal | Motion | Structure | Changes | Contact | RK force | Ground advance |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 500 · 32 | Last | 980 | 1.690 | .128 | 1.222 | 6.876 | .551 | .311 | 1.704 | 1.086 | 3.695 |
| 500 · 32 | Serial | 10 | .058 | .002 | .024 | .137 | .028 | .013 | .042 | .007 | .106 |
| 500 · 33 | Last | 741 | 1.071 | .090 | .808 | 4.947 | .284 | .165 | .906 | .629 | 3.173 |
| 250 · 45 | Last | 313 | .216 | .017 | .198 | .658 | .359 | .097 | .221 | .200 | .249 |
| 250 · 101 | Last | 200 | .298 | .027 | .235 | .882 | .072 | .039 | .267 | .181 | .467 |
| 250 · 102 | Last | 177 | .291 | .025 | .219 | .806 | .082 | .041 | .291 | .161 | .429 |
| Fly · 760 | Serial | 990 | 1.049 | .123 | 1.404 | 3.323 | .569 | .200 | .471 | 1.339 | 1.150 |

At 500 tick 32, all worker loops together took 42.676 ms across scopes lasting 15.670 ms. Adding worker durations would overstate the potential gain. The last workers alone spent 12.924 ms inside fragment steps and .354 ms more in their surrounding loops by difference of medians. The trial advance interval includes pilot and worker activity. Ground advance can include RK force evaluations and both are nested inside motion. They cannot be added to it. Ground advance includes trajectory work beyond direct terrain samples. Its times are not comparable to the earlier terrain-only probe.

### Reading the counters

- `step_ns` spans the simulation step before printing. `snapshot` times motion snapshot acquisition. `trial` includes the whole advance, `pilot` the player update, `sweep` the first sweep, `solve` resolution and `cuts` deferred piece cuts. `parallel` spans the job scope through join, `last_end` ends at the latest loop exit, `last_work` sums that worker's loop durations, and `all_work` sums all worker loops. Outer durations can contain inner timers. Remaining tick time includes restoration of speculative claims, event handling, uncategorized work and tracing overhead.
- `outside` includes shorter replays and other work outside the measured attempt. `full` includes accepted zero or roster-changing endpoints. `floor` is the pre-sweep rejection above. `sweep` includes a changed-roster half-step retry. `prefix` covers the original attempt for a hit before its endpoint. `restart` counts discarded work inside an advance that finds an earlier epoch. A restart moves its work and any pending attempt counter there. A timer that crosses a restart, including the enclosing `trial`, is credited to the outcome when the timer closes. Filter on `all` to get each total just once.
- `pieces` counts calls, `loaded` explicit contact loads, `parts` instance counts at entry, `intervals` loop iterations, `structures` entries to structural response and `shortened` structural rewinds. `sum_ns` adds the twelve disjoint marks from `setup` through `finish`. Torque includes initial air, fluid and thrust loads. Ablation includes pressure checks. Thermal includes trial prediction, possible shorter prediction and commitment. Changes include gear, feed and geometry updates. The exported rows also show step limits, recovery, boundary and terminal handling. `rk_force` and `terrain` are additional nested timers. A zero count may have no row in a subgroup.

## What changed

Motion was the largest phase. It includes the ground solver, which already has separate investigations. Across 500 and 250 the last workers spent 29.873 and 17.192 ms respectively in the thermal phase. Those sums exceeded the corresponding torque (25.922 and 15.000) and RK force (23.848 and 13.188) sums. Even eliminating the entire thermal phase would leave most of the spike. We tested a smaller change because the current hot path returns a 2,088-byte value for even a single eight-zone store.

The [archived source delta](records.zip) changes only `src/thermal.rs`, the two prediction sites and local storage in `src/debris.rs`, and tests. A `step_piece` call owns one workspace. Up to four stores use a 256-byte array. Larger predictions lazily initialize the existing 32-store scratch buffer, which uses a vector above 32. Repeated predictions in that call can reuse its capacity. The inverse heat capacities still use separate scratch on every active prediction, with the same spill threshold. No storage survives a piece call. Only the storage is reused. Every evaluation writes the committed temperatures first, then runs the same ordered forward link exchange, material and source updates and reverse exchange. The trial still refines the first failure on absolute epochs and recomputes at an earlier accepted boundary. No contact, mass, momentum, orbital propagation or recording code changes.

On this arm64 build the borrowed record uses 40 bytes plus a 2,320-byte workspace. The compiled `step_piece` stack frame falls from 7,728 to 5,936 bytes in both driver pairs. The text span to the next symbol grows from 16,324 to 17,276 bytes. The measured frame excludes nested calls. Mach-O `__thread_data` remains 85,696 bytes. At 32 stores the buffer stays local. At 33 the test observed a heap buffer and verified its pointer is reused at 33 and then 5 stores. No process memory peak or allocator timing was measured.

The three focused tests compare trial temperatures, exact endpoint bits, unmodified rejected state, committed state and failure slots to the owned path. They exercise 1/2/4/5/31/32/33/40 stores, unequal fuel, zoned air power, direct heat, light, zero and tiny intervals, a 100 s coast, separation after loss of a failed store, and a failure near 12.5 s interrupted by a shorter accepted step. The wider selection passed 62 including those three, thermal gradients, torn stacks, moving seams, dry and wet contacts, release, rewind, breakup and guided landing. One heat timing test stayed ignored.

The test-only rebuild from the corrected export passed the same 62 checks. A separate untimed test on mixed assemblies matched after two rejected endpoints, a shortened interval and a coast with the light removed. It covered the first lunar stack, an assembly with a parallel column and a tapered adapter. The first test export was missing compile-time fixtures and failed before testing. The scripts now extract those from the pinned base in the test directories.

### How often the small buffer was used

An independent count-only trial export with four workers matched the stock digest at every primary tick. These include all workers, discarded predictions and replays. Speculative claims can change counts between runs. The last column counts allocations of temperature vectors only.

| Case | Predictions | One store | Two to four | Five to 32 | More than 32 | Vector allocations |
|---|---:|---:|---:|---:|---:|---:|
| 500 | 305,163 | 238,067 | 63,559 | 3,537 | 0 | 0 |
| 250 | 159,826 | 142,982 | 13,670 | 3,174 | 0 | 0 |
| Fly | 95,206 | 78,312 | 9,741 | 7,153 | 0 | 0 |

All 12,224 predictions at 500 tick 32 and 8,903 at tick 33 used one to four stores. Both implementations already keep these on the stack. The potential saving here comes from moving less data when creating and returning a trial. The heap boundary matters for larger custom craft and is covered by tests.

## Verification and reproduction

Use the repository root, Python 3.15.2 and Rust 1.101.0. The archive reader requires only Python and the tracked high-speed controls. The Mach-O identity check also needs Xcode command line tools. Build offline from the pinned source object with a populated local Cargo registry. The [records](records.zip) contain the runtime delta against `745014cf`, test logs, identities, live preflight, three diagnostic runs per primary case, all cold traces and untraced primary workload rows, order log and raw pilot series. The report applies without the runtime commit. To check these files and regenerate the tables without running a clock trial, use

```sh
d=benchmarks/encounters/strike/loads
t=target/load-review
python3 -B "$d/compare.py" "$d/records.zip" "$t/check"
```

To rebuild, give each export a fresh directory. The stock and trial Saturn executables use the unmodified `examples/saturn_crash.rs`. The separate `fast_work` builds expose the existing pair and ground test initializers in private exports with the [same fixture adapter](../../high-speed/work/fixture.py). Builds use one job, a private target for each driver and arm, release, no default features, no wrapper or incremental builds. The stock small-driver compilation paused for another team's timing slot and finished before trace checks. None of the release sources contain the diagnostic hooks.

```sh
export RUSTC_WRAPPER= CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0
bash "$d/profile.sh" "$t"
bash "$d/build.sh" "$t" stock
bash "$d/build.sh" "$t" trial
bash "$d/fixtures.sh" "$t/trial-saturn"
bash "$d/mixed.sh" "$t"
run_tests="$PWD/$d/verify.sh"
(cd "$t/trial-saturn" && bash "$run_tests")
python3 -B "$d/driver.py" trace "$t/cold" "$t/bin"
bash "$d/storage.sh" "$t"
python3 -B "$d/preflight.py" "$t" > "$t/identity.csv"
python3 -B "$d/preflight.py" "$t" skip | cmp - "$t/identity.csv"
```

The release identity check compares the executable to its build output and records SHA-256 for the executable, fragment method, thermal and debris sources. It checks dependencies, system libraries, fixture and thermal method symbols, and derives the frame from the arm64 prologue. All four release source exports and both observer exports reproduced identical source and example files. The mixed-test source tree and its additional fixtures also reproduced. The archived identities apply to the binaries measured here. Paths or toolchains can change fresh build hashes.

Fresh processes at 1, 2, 4 and 5 workers matched for stock and trial. We checked all 181 + 181 + 1,200 primary and 63 short rows per configuration. Saturn time reached was 3.017016420 s at 500 and 3.026520141 s at 250. Fly reached 19.994958610 s. Impacts can shorten a game tick. Stock and trial ended with 29/25/12 debris records, 1,594/466/316 hits and terrain revisions 454/875/468 for 500/250/fly. The Saturn digest covers every serialized ship and its debris, transient contact history and encoded terrain. Short runs also record time, totals, status and limits. The earlier combined reference matched for all its cases. The additional grazing ridge is compared to fresh stock. The companion untraced Saturn check compares all fields except `step_ms`. Work counters must match even when the physical digest matches. The hashes test regression at published boundaries. They do not establish continuous nonpenetration or tighten the earlier overlap bounds.

Run the next commands **only in a reserved window** after checking competing jobs, available CPU and the unchanged executable identities. No renders, other builds, profile or capture run alongside the pilot.

```sh
{ date -u; uptime; ps -Acro pid,pcpu,comm | head -22; } > "$t/preflight.txt"
# Inspect the host before starting.
python3 -B "$d/driver.py" pilot "$t/pilot" "$t/bin"
# Analyze after releasing the host.
python3 -B "$d/compare.py" "$t" "$t/tables"
```

`blocks.csv` retains warmups, both arms, totals, nearest-rank p95/p99, peaks, actual worst ticks, fixed ticks and miss counts. `summary.csv` reports arm medians, total misses, the absolute slowest step with its block and tick, and the frequency of worst ticks. `effects.csv` gives paired savings, order splits, wins and intervals. For count metrics savings are tick differences. Diagnostic summaries live separately in `pieces.csv`, `scopes.csv` and `storage.csv`. Raw trial clocks do not enter the diagnostic breakdown.

### Follow-up on a combined branch

Use the integration commit you want to measure. On a checkout with the evidence scripts installed, pass that commit or an unambiguous local ref explicitly. The example below resolves the current checkout once. Run only outside timing reservations. The command creates two private archives, each with its own one-job target. It leaves the checkout untouched and never applies the thermal change.

```sh
d=benchmarks/encounters/strike/loads
rev=$(git rev-parse --verify 'HEAD^{commit}')
out="target/loads-profile-$rev"
test ! -e "$out" && bash "$d/profile.sh" "$out" "$rev"
```

The first export uses the unmodified commit. It captures `control/{500,250,fly}.csv` with four workers. The other inserts only the [probe](probe.rs) and [private hooks](observe.py). The script checks the replacement and timer markers before inserting each hook. A missing or ambiguous hook stops the export. Check the affected hook against its new caller before repeating in a fresh directory. All nine observed trajectories must match that exact commit's control digests, even if the reference model has changed since this report. This mode writes `revision.txt`, raw `counts/{run}-{case}.log` and the two phase tables at **every** tick as well as whole-run totals. It does not reuse the original times, combine results across models or compare speeds between builds.

For a floor investigation filter `phase/pieces.csv` on the chosen case, run, tick, `shape=all`, `outcome=floor` and `lane=last` or `serial`. Compare with `full`, `sweep`, `prefix` and `restart`. For `phase/scopes.csv` use the same run/tick and `outcome=all` for full-step and enclosing costs. The grouped floor entries measure work on attempts that stopped before the first sweep. They include any rebound rejection and exclude restarts already charged to their own bucket. For an exact classification of what interrupted an individual piece, add a separate reason counter at that return site before drawing conclusions. To regenerate the tables from a retained combined-branch capture, run

```sh
python3 -B "$d/phase.py" "$out" "$out/recheck" "$out/control"
diff -qr "$out/phase" "$out/recheck"
```

The two-export command was exercised on `745014cf` separately from the historical captures and the release pilot. All nine observed traces matched its own three clean controls, which matched the original release digests. Regenerating the two tables produced identical files. Marker placement also succeeded in private source exports of `969b1b7d`, `4348c9c2` and `96b37d05`. Those placement checks did not execute their physics. The final integrated model requires its own comparison.

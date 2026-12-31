# How far does the next chord reach?

`23-crash-horizon` · Offline experiment on the model-457 Saturn V impact. Game sources match `e786fb05` at the assigned `de8926f6`. No installed solver, orbital, model or recording change. All counts come from clock-disabled examples or tests.

**Keep the stock horizon.** After two accepted intervals that each needed floor retries, shortening only the next motion proposal raised the total paired trial count by 32.7% at 500 m/s and 2.0% at 250 m/s. The shorter trial still triggered a floor rejection on 101 of 127 actual cuts at 500 and 51 of 62 at 250. Both impacts changed later contact and terrain outcomes. Neither arm merits a timing run on these traces.

## Stock path first

[The observer](observer.patch) records each visit to the paired trial in [Workspace::propagate](../../../src/intercraft.rs), including its proposed absolute end and the actual trial clock after pilot and companion advances. A floor rejection is **only** the duration error from `probe_floor`. The separate `Ok(Some(t))` restarts the inner fleet trial at an earlier absolute time. A ground onset found by `first_sweep`, any other sweep rejection, a roster retry and a rebound invalidation have their own classifications. A prediction replayed to an earlier pair hit is a prefix, even though the longer prediction is discarded.

| Stock case | Trials | Floor errors | Inner earlier probes | Sweep ground | Other sweep | Full | Prefix | Zero-time solve |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Parked 500 m/s | 3,340 | 881 | 27 | 152 | 17 | 2,032 | 195 | 63 |
| Parked 250 m/s | 2,204 | 370 | 6 | 103 | 21 | 1,544 | 122 | 44 |
| Fly 120 | 4,379 | 377 | 5 | 403 | 10 | 3,267 | 124 | 198 |

Inner earlier probes are nested in those trials. No roster or rebound rejection occurred here. Both one- and four-worker stock traces and all work rows matched the [comparison controls](../crash-records/) for all 1,562 calls. Pitch is at tick 120. The 181, 181 and 1,200 requests use the natural 60 Hz game clock, including the original interrupted calls. Tick indices start at zero.

### Next actual sweep

A span runs from one accepted epoch through retries to the next positive advance. Multiple errors at one start count once for this history. Two consecutive floor spans are stable here if neither changes the debris count, collision count or terrain revision. A new propagation, compression, simultaneous solve or zero-time response breaks adjacency. Count the very next paired trial in that call. The final reach check compares its trial clock with the new start plus twice the previous accepted duration. It does not assume that the previous nominal limit ever governed the next sweep.

| Stock | Floor spans | Two in a row | Stable | Next trial | Beyond 2× | Floor again | Retry within 2× |
|---|---:|---:|---:|---:|---:|---:|---:|
| 500 | 695 | 312 | 203 | 183 | 125 | 93 | 60 |
| 500 tick 32 | 60 | 25 | 6 | 1 | 1 | 1 | 1 |
| 250 | 325 | 178 | 168 | 162 | 68 | 59 | 56 |
| 250 tick 45 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| Fly | 322 | 51 | 40 | 39 | 5 | 1 | 0 |

[Reach by tick](reach.csv) shows the successive filters. A retry already within 2× can still interrupt a shorter chord. Conversely, a successful long sweep may need extra accepted intervals after a cap. Neither count predicts savings.

### Trial rule

[The second patch](trial.patch) tests a rolling history of two consecutive positive full endpoints after floor-only retries. Each rejection must come from a multi-ship fleet of at least 16 fragments, with the stopping fragment moving at least 10 m/s relative to the rotating surface at the start. These are experimental density and speed filters. The gate uses translational speed at the fragment center. It does not infer normal closing speed. Multi-ship probes select the newest interrupted slot after parallel claims join. Older speculative changes have been restored. The observer independently records the selected source's speed inside `probe_floor`.

The history is local to an ordinary short propagation. Exclude warp, reserved-pilot motion, links, inner refinements and mixed retries. Reset on clean progress, a prefix, a new collision count, a changed fragment count or surface revision, and the discontinuities above. In the normal 4× branch only, replace 4× with 2× for the next proposal. Retain the existing lower bound of a quarter of the prior limit clamped to [1/96, 1/12] control tick. The tiny-step and confirmed-prefix branches are untouched. Each later cap requires another qualified span. All ordinary pair selection, casts, retries and validation still run. The screen on the stock paths found 104 and 59 next trials that crossed this candidate bound. Of these, 83 and 56 had another floor error, with 56 and 53 already requesting a duration inside the new bound.

## What the nominal cap also changed

The first arm (`trial`) modifies the stored growth limit. Pair selection runs **before** the other bounds on a sweep. A later proposal also inherits a quarter of the stored limit, subject to its existing clamps. Resetting the new history flags leaves this dependency in place.

[The first affected attempts](first.csv) illustrate both effects. At 500 tick 30 the ordinary next trial was a successful 1.041667 ms advance. The cap made it 0.559991 ms. At 250 tick 61 the cap reduced 47 candidate pairs to 36 but both sweeps ran to the same 1.736287 ms trial endpoint and replayed the same 0.225529 ms prefix. The following limit was 1.388889 ms in stock and 0.902116 ms with the cap, producing different accepted end times.

[The correction](chord.patch) places the bound on just one actual proposal **after** candidate selection and the turn, material and drag limits, keeping the original stored horizon. It consumes the bound even if another constraint already wins. Both versions re-integrate every shortened trial and allow earlier events to interrupt.

## Observed cost and motion

| Case | Rule | Trials | Accepted spans | Floor errors | Casts | Trial p95 / p99 | Peak at tick |
|---|---|---:|---:|---:|---:|---:|---:|
| 500 | Stock | 3,340 | 2,227 | 881 | 31,394 | 55 / 147 | 177 at 32 |
| 500 | Stored limit | 3,901 | 2,471 | 1,207 | 36,181 | 73 / 145 | 186 at 32 |
| 500 | Next chord only | 4,431 | 2,718 | 1,478 | 34,398 | 79 / 140 | 186 at 32 |
| 250 | Stock | 2,204 | 1,666 | 370 | 10,295 | 32 / 44 | 57 at 45 |
| 250 | Stored limit | 2,221 | 1,677 | 380 | 10,469 | 32 / 46 | 57 at 45 |
| 250 | Next chord only | 2,249 | 1,694 | 385 | 10,460 | 33 / 57 | 67 at 118 |

Percentiles use nearest-rank **counts per tick** in one 181-call history per arm. Each total includes additional positive advances after the trajectories diverge. The corrected arm retained the 47 original pairs and both subsequent endpoints at 250 tick 61. Its new peak at tick 118 occurred **without any local cap**. A later change cannot be assigned to a single bound in isolation.

| Case | Rule | Serial debris jobs | Jobs in floor errors | Serial segments | Four-worker jobs | Four-worker segments |
|---|---|---:|---:|---:|---:|---:|
| 500 | Stock | 74,291 | 8,851 | 198,561 | 78,971 | 212,526 |
| 500 | Stored limit | 85,538 | 12,670 | 202,795 | 93,707 | 227,555 |
| 500 | Next chord only | 99,334 | 16,866 | 221,720 | 109,290 | 249,500 |
| 250 | Stock | 41,438 | 1,685 | 101,460 | 43,012 | 106,849 |
| 250 | Stored limit | 41,641 | 1,638 | 100,504 | 43,337 | 106,128 |
| 250 | Next chord only | 42,620 | 1,755 | 102,192 | 44,337 | 107,639 |

At 250 the first arm reduced serial segments and jobs in floor errors slightly, but increased overall jobs, accepted intervals, trials and casts. At 500 the corrected arm added 491 accepted spans and 597 floor errors. Each of the 127 direct cuts was observed at the next actual proposal. Only 24 went through to the full endpoint, two replayed to a prefix, and 101 rejected at the floor. At 250, 51 cuts still ended in a floor error and 11 reached full endpoints. Such counts describe the modified trajectory, so they need not agree with the stock screen.

### Chronology and controls

Each arm retained the same per-call epochs, including the shortened parked calls at 20 and 39 and fly call 632. Clocks advanced, the ship and debris epochs agreed, starts stayed ordered and in range, and no call reported a limit. Cumulative starts agreed with the collision counter in each run. The parked outcomes kept the pilot status `Crashed`, 29 and 25 fragments and 20 and 19 parts lost, respectively. The state digests and solver counters agreed between one and four workers **within each arm**.

The [stored-limit differences](trial-changes.csv) and [next-chord differences](chord-changes.csv) show that the state still differs after removing the integer encounter counters. Both arms first diverge at 500 tick 30, with a changed contact batch at 31. At 250 the first divergence moves from tick 61 to tick 66 with the correction, and the first changed contact batch moves from 61 to 67. In stock, stored-limit and next-chord order, final collision counts were 1,594 / 1,672 / 1,663 at 500 and 466 / 465 / 467 at 250. Final terrain revisions were 454 / 837 / 1,077 and 875 / 888 / 893. These are different published breakups. The logs provide no independent proof that a differing collision is a miss.

Fly and the 101-tick parked 160 m/s projection regression never triggered the cap and kept the original digests and work. Both candidates at both worker counts passed 12 focused tests, including floor ordering, parallel stop selection, conic epochs, warp and fast-collar separation through two ticks. All 620 pair and tank calls and 147 ground calls matched the independent natural-clock controls, including 8 km/s, opposed, slow, landing and clear cases. All 147 ground snapshots and the 22 control CSVs matched the archived bytes for each worker count. No cap fired in these controls. They cover unchanged published outputs and existing recovery tests. This study does not bound internal penetration in the changed Saturn histories or validate a different terrain model.

## Reading the evidence

[Work](work.csv) includes one complete sum per case and selected individual ticks, separately for each configured worker count. `caps` counts nominal changes or scheduled caps, `caps_with_next` counts those with a next paired attempt in the same continuous history, and `direct_cuts` counts actual proposal reductions in the corrected arm. `accepted` counts paired positive advances, including shorter replays. A zero-time solve consumes work without adding positive motion. `early` is a probe returning an earlier absolute time. `ground` is an interrupted sweep with a ground onset. `floor` is an outer trial rejected by the floor probe.

A job enters `Debris::step_piece` with a positive requested duration. A segment is one iteration of its free-motion loop. Parked jobs may use no segments. The two counters span the entire tick. Per-attempt buckets cover the advance through the joined trial result, including any inner retries. A long prediction subsequently replayed to a prefix goes in `replay_or_zero`. Outside work includes the actual shorter replay, isolated ground refinement and any other work outside those calls. Do not sum segments with jobs, casts or attempts. These measure different work with unequal cost. One worker removes scheduling variation from the debris counts. Four workers can finish different amounts of discarded work past a stop. No wall time, performance gain or budget qualification follows from these diagnostics.

## Reproduce on the frozen sources

Use an isolated checkout with game sources at `e786fb05`, this directory and the `23-crash-records` tools from `4e203e94` beside it. The case archive `stock.csv.gz` has SHA-256 `efafcd8240107a168eae1d10d2e83e61a1e767c3674360a311a12a83db98063c`. The marker helper has SHA-256 `1056768b11b52abc89fce5827196f2f9e73a55de92792b4060f2ad1ccea6ff4b`. Start in the project root with a fresh evidence path. Use ordinary Python with assertions enabled. The build wrapper uses the primary Cargo target, serializes builds and pins under its lock, and checks the source paths in the generated dependencies. This run used Rust 1.101.0 on arm64 macOS.

```sh
set -eu
b=benchmarks/encounters/horizon
r=benchmarks/encounters/crash-records
d=dist/23-crash-horizon
mkdir -p dist
mkdir "$d"
printf '*\n' > "$d/.gitignore"
cp "$r/markers.rs" "$d/markers.rs"
python3 -B "$b/test_reduce.py"
for arm in stock trial chord; do
    case "$arm" in
        stock) git apply "$b/observer.patch" ;;
        trial) git apply "$b/trial.patch" ;;
        chord) git apply "$b/chord.patch" ;;
    esac
    bash "$b/build.sh" "$arm"
    for workers in 4 1; do python3 -B "$b/run.py" "$arm" "$workers"; done
    if [ "$arm" != stock ]; then
        python3 -B "$b/controls.py" "$d" "$arm"
        python3 -B "$b/compare.py" "$d" "$r" "$arm"
    fi
done
python3 -B "$b/reduce.py" "$d" "$d/summary" stock trial chord
cmp "$d/trial/controls.csv" "$d/chord/controls.csv"
for patch in chord trial observer; do git apply -R "$b/$patch.patch"; done
git diff --exit-code -- src examples
```

`controls.py` optionally takes the original `verification/parity` directory as a final argument for direct byte comparison to the archived `one` and `four` exports. The published run used the `flight-a867a39d` archive in `wt-cfd75277-b8e`. Without that directory, compare both worker counts, check the [control file digests](controls.csv), and use `compare.py` to compare every result to the frozen stock dataset. Work and trace equality across worker counts is enforced separately from agreement with stock. The [reducer tests](test_reduce.py) include a shortened actual clock, mixed retry signals, breaks in adjacency, invalid chronology and incorrect caps.

## Local evidence

The ignored `wt-2ee83b94-066/dist/23-crash-horizon/` contains the clock-free `stock`, `trial` and `chord` executables, raw per-worker logs, digests, counters, marker files, natural controls, build and source identities, and the reduced report. The two patched test executables are pinned separately. Keep these private diagnostic binaries out of release packages. The game is unchanged.

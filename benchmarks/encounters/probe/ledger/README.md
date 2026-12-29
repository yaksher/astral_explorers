# Which fragment stops a floor probe?

`23-probe-ledger` records private fragment work in the stock [two-Saturn fixture](../../../../examples/saturn_crash.rs).
All hooks live in separate exports. The data describe the existing traversal and do not change dispatch, eligibility, physics, the mission, or the recording format.

## What ran

The base is `745014cfc0dc218d7e23eb528278aedfe56a8138` (451/452).
Four workers ran both parked collisions for 181 ticks apiece and the flyby for 1,200.
Each case has a clean state trace and a separate clean work run. Both full traces from the observer and its separate work run matched every clean tick.
The base also matched the prior [1,562-row record](../../high-speed/work/ticks.csv).
Only the simulation fields are compared. The clean example's step clock is discarded and the private examples omit that measurement.
The separate 8 km/s controls remain in the [runtime suite](../../high-speed/README.md).
No scheduling or speedup conclusion follows from the diagnostic clocks here.

### Floor probes and outer trials

A trial can bypass the floor probe, run once, or repeat a probe from the same epoch.
An early return asks the trial to replay to a shorter **absolute time**.
A rejection returns a shorter **duration** to the sweep.
Completing the roster still leaves the sweep, possible rebound invalidation, and motion decision.
For example, both an early return and a completed roster can belong to one trial that ultimately replays to another contact.

| Case and tick | Trials | Bypass | Extra probes | Roster completed | Early | Rejected | Ground refinements |
|---|---:|---:|---:|---:|---:|---:|---:|
| Parked 500, all | 3340 | 547 | 27 | 1912 | 27 | 881 | 47 |
| 32 | 177 | 1 | 3 | 79 | 3 | 97 | 6 |
| 33 | 147 | 1 | 0 | 68 | 0 | 78 | 1 |
| Parked 250, all | 2204 | 848 | 6 | 986 | 6 | 370 | 10 |
| 45 | 57 | 57 | 0 | 0 | 0 | 0 | 0 |
| 101 | 44 | 1 | 0 | 21 | 0 | 22 | 0 |
| 102 | 40 | 1 | 0 | 18 | 0 | 21 | 0 |
| Fly 120, all | 4379 | 1121 | 5 | 2881 | 5 | 377 | 30 |
| 760 | 108 | 108 | 0 | 0 | 0 | 0 | 0 |

[Outer dispositions](base/trials.csv) count each attempted sweep once.
Ground refinements count the extra `step_to` calls in `refine_ground` separately from floor jobs.
Neither the 250 m/s tick 45 nor flyby tick 760 stall is attributable to `probe_floor`.
The flyby uses the one-ship passes. It has 38,083 jobs and 30 skipped slots over 3,263 probes, with no parallel floor joins or explicit selected index.

### Rejected multi-ship probes

At four workers, claims run from high to low slot. All outstanding claims finish before the solver restores the slots below the highest stopping slot.
Each row here is from the first trace. Required means the higher-priority slots preceding the winning stop. Restored jobs include pieces that interrupted and pieces that reached their target.

| Parked case | Required completions | Selected stops | Restored (completed) | Unclaimed | Joins | First signal differs | Last job restored |
|---|---:|---:|---:|---:|---:|---:|---:|
| 500, all | 7947 | 881 | 4919 (4811) | 9031 | 877 | 29 | 513 |
| 500, tick 32 | 946 | 97 | 540 (510) | 993 | 97 | 7 | 71 |
| 500, tick 33 | 922 | 78 | 360 (333) | 746 | 78 | 3 | 42 |
| 250, all | 1315 | 370 | 1541 (1509) | 5054 | 368 | 26 | 265 |
| 250, tick 101 | 93 | 22 | 66 (66) | 369 | 22 | 0 | 22 |
| 250, tick 102 | 108 | 21 | 81 (81) | 315 | 21 | 0 | 21 |

The difference between stops and joins is serial fleet traversal outside the pool.
Of the 946 higher-priority jobs on tick 32, 624 started as frame-free singletons and 322 carried a frame.
Across the 946, 65 had a ground onset after the common start and 81 encountered a ground boundary.
Finishing in full does not establish an absence of impulses or future interactions.
At 250 m/s the corresponding singleton counts were 62 of 93 and 72 of 108 on ticks 101 and 102.
The [role breakdown](base/roles.csv) separates source properties from observed results and leaves unclaimed outcomes blank.

**Material work.** On the first 500 run, 16 jobs shortened a material segment and recomputed its trajectory, while 54 exited at the failure check. Only 21 of those 54 were selected for an earlier return. Another 29 occurred in rosters that completed.
The 250 run had 4 shortenings by job and 21 failure exits, and fly had 7 and 16.
These counts can overlap. A failure at the endpoint need not shorten the job.
The 16 linked jobs in fly are members found by `supports.involves` (sleeping or watched), a separate test from frame membership. There were no such members in the two parked traces.

### Three different jobs

In the [retained batch](base/example.csv) from parked 500, tick 4, trial 174, probe 177, workers claimed slots 12 through 8.
Slot 8 signalled first. Slot 10 had already been claimed and shortened its material step.
It won with 0.08844161052982115 s, earlier than slot 8's 0.08976250219727618 s.
Slot 9 finished last. Slots 8 and 9 were restored, slots 0–7 were never claimed, and the two higher-priority slots completed.
Probe 178 completed at the new target. The sweep still chose a shorter replay to 0.08782467324567263 s.
Construction 20 occupied source slot 10, corresponding to body 12 in that source roster. Its identity at the end of the tick is unknown.
[Raw test input](base/contest.raw) also includes a serial rejection and the first five ticks of cut and publication records.

## Ordering and limits of observation

* A single process owns one case. Monotonic integer nanoseconds have a common origin within it. Simulation times in the raw streams are exact f64 bits as unsigned decimals. The reader reconstructs order by trial, batch, actual serial traversal, and claim priority. File line order across threads has no meaning.
* Job start and end bracket the call, excluding the final event write. Claim is sampled inside the existing mutex, as is the first stop report. Join follows Rayon scope exit and precedes restoration. `join_tail_ns` spans last job end to join. `after_signal_ns` and `after_stop_ns` span first report and winning report to join. `exposed_restored_ns` measures the part from the later of first report and last required/selected job end to last job end, clamped at zero. Per-job intersections clip the call to the report-to-join interval. Their sums are worker-ns and may overlap. Missing join or signal fields yield no contribution. Equal last timestamps have no unique last finisher. No interval measures a counterfactual saving.
* On tick 32's 97 rejections, 208 restored calls intersected the first-report-to-join windows. The 2,818,709 ns of wall intervals include the 290,508 ns after the last job ended. Restored calls overlapped those windows for 3,375,749 worker-ns. The exposed suffix summed to 1,787,290 ns. Logs include scheduling noise and observer overhead.
* [Construction records](base/cuts.csv) follow each physical mask in ascending local slot order. Each source-map entry gives parent physical slot / logical part / radial column / shared cut member. Initial sources record the tick's ship ordinal (pilot 1) and physical row. Parent tags identify debris split again. New children are recorded in release traversal order, the retained piece keeps its earlier birth clock and gets a fresh tag. The observer copies tags with private snapshots and excludes them from serialization. Construction order alone cannot tell which pieces survive staging, gathering or subsequent cuts.
* The only external observations are the actual debris rosters immediately before and after each game tick. A tag found there can identify the roster position **at that boundary**. Construction 7, for example, first appeared in debris slot 1, body 3. A body number is local to that roster. Neither a worker finish, a source slot, nor a trial endpoint proves publication. There were 9 of 51, 7 of 41 and 2 of 18 constructions without a same-tag end-of-tick observation for 500, 250 and fly respectively. Their intervening published identity stays unknown.

## Coverage and the combined input

The [three captures](base/coverage.csv) per case preserve the [same logical work](base/logical.csv).
That fingerprint includes all input rosters, attempt outcomes, cuts, end rosters, refinement calls and required work up to and including the selected stop. It omits worker and clock fields and restored jobs. Trace 1 and trace 2 use `--trace`. Work uses the ordinary output. The [worker totals](base/workers.csv) include the serial caller as 0 outside the pool.
In summaries `probe=any` combines return types and `probe=all` means the roster completed.

[Join-only counts](base/census.csv) independently read the pending iterator length after the existing scope and mutex finish. There is no per-job hook in this export. Each repeated case matched the same clean trace or work, and each parallel batch matched the target, roster length and returned stop. Compared with the detailed ledger, restored claims on **rejected** probes varied as follows.

| Original source | Detailed, three captures | Join only, three captures |
|---|---:|---:|
| 500, all | 4919–4930 | 4919–5003 |
| 500, tick 32 | 540–546 | 534–549 |
| 500, tick 33 | 360–362 | 362–369 |
| 250, all | 1515–1541 | 1525–1612 |
| 250, tick 101 | 63–66 | 65–69 |
| 250, tick 102 | 78–81 | 74–81 |

The range shows sensitivity to worker scheduling. Even the lighter check runs extra code. Small changes in claim counts within a case should not be interpreted as work saved.

For the [second input](combined/inputs.json) the collector was rebuilt on `25136534195e54fc415ea2ce9c08ab4260d4bd85` (453/454). The combined `ground.rs` hash is `74ba1b71f0008d1e219147a08c5adc5722d716caf5d96f492bb086dd129f47ec` in both exports. The Moon guard and rim fallback remain intact.
All three output comparisons per case passed against that revision's own clean control. The controls CSV is identical across revisions, SHA-256 `03286531cdd2af9aabc598bc07d089fcfb3d8c9b4dfa2ea29e7a3e215b7b82d9`.
[Logical work](combined/logical.csv), [decisions](combined/trials.csv) and physical cut maps also matched. [Speculative coverage](combined/coverage.csv) can differ.
The reader and both build checks reject each crossed revision. These are input checks only. A net scheduling bound and any additional proof of eligibility belong to `23-probe-screen`.

## Reproduce

Run from the repository root on the arm64 Mac with the Rust 1.101.0 toolchain, Python 3.10+ and locked dependencies cached. Keep builds sequential, set aside fresh private directories and respect shared-host holds. Each role uses its own source export, build directory and target. The observer runs only in the private example and requires a new `PROBE_ROWS` path, supplied by the driver.

```sh
set -eu
d=benchmarks/encounters/probe/ledger
base=745014cfc0dc218d7e23eb528278aedfe56a8138
combined=25136534195e54fc415ea2ce9c08ab4260d4bd85
mkdir -p target
run=$(mktemp -d "$PWD/target/probe.XXXXXX")
for rev in "$base" "$combined"; do
    out="$run/$rev"
    mkdir "$out"
    bash "$d/build.sh" "$rev" "$out/control" control
    bash "$d/build.sh" "$rev" "$out/probe" probe
    python3 -B "$d/capture.py" "$out" "$rev" "$out/run"
    python3 -B "$d/reduce.py" "$out/run" "$rev" "$out/reduced"
    cmp "$out/reduced/logical.csv" "$d/base/logical.csv"
    cmp "$out/reduced/trials.csv" "$d/base/trials.csv"
    cmp "$out/reduced/cuts.csv" "$d/base/cuts.csv"
done
out="$run/$base"
bash "$d/build.sh" "$base" "$out/count" count
python3 -B "$d/census.py" "$out" "$base" "$out/run" "$out/census"
python3 -B "$d/recheck.py" "$out" "$base" "$run/$combined" "$combined"
python3 -B -m unittest discover -s "$d" -v
```

The nine tests use the preserved contest rather than depending on worker races reproducing it. They check the observed window, reject selecting the first reporter or last finisher, suppressed stops and retries, missing evidence, late claims, fabricated publication, altered cut masks or release order, and bad revision and control input.
The original slice is all `C M W P` rows through tick 4, `T R D` for trials 37 and 174, and `B E S J H Q I` for probes 36, 177 and 178 of base `trace1-500.raw`.
Fresh runs need not reproduce the selected speculative jobs.

### Reading the retained records

The primary capture root is `/private/tmp/astral-23-probe-ledger-745014cf-267/target/ledger`, with `control`, `probe`, `count`, `run`, `final` and `census`. The separate `target/combined` root has `control`, `probe`, `run` and `reduced`. Keep manifests, sources, binaries, controls and raw streams with the reductions. [Base input digests](base/inputs.json) and [census digests](base/counts.json) identify this capture. No profiling data go into a shipped build.

1. [Export](export.py) accepts only a full commit ID and starts from `git archive`. [Injection](inject.py) requires unique source anchors. [Capture](capture.py) verifies manifests, distinct binary hashes, worker settings, immutable fixture and all expected source differences. It removes `step_ms` from ordinary output. Validation never consumes the private clocks as a physics reference.
2. [The observer](observer.rs) buffers integers per thread, drains the pool after the run and writes one tagged CSV stream. [The reader](reader.py) defines the schema. `T R D` identify outer trials, pre-rebound returns and subsequent decisions. `X` identifies an additional ground refinement by trial. On these rows the current batch counter can be from a previous attempt. `B E` frame the actual probe, `S` lists source slots, `J` records a call, `H` reports an interruption, `I` records the returned slot, and `Q` records the parallel join. `C M` describe construction and masks, `W P` record boundary rosters.
3. [Reduction](reduce.py) writes per-slot `jobs-CASE.csv` and `batches-CASE.csv` for trace 1. Source and private body offsets can differ when a quiet companion suffix is absent. Rank is zero-based. Phase 0 is the fleet order, 1 and 2 the solo forward and reverse passes. The scalar solo limit has no authoritative stop slot. Flags in ascending bit order mean frame, natural, parked, rupturable, thrust, thermal activity, forming, gear, solid, failed and pending earthwork. A zero-segment ordinary call can simply follow support. Ground onset is the observed end marker, with negative infinity denoting none. It is distinct from counting ground boundaries within a job.
4. The private step reason records the exit branch. For simultaneous earthwork, failure or release checks it records the first satisfied condition. `shortened` counts material re-integrations, and `material` counts changed segments. A full interval, a new onset, an explicit stop, and later acceptance are different facts. The ledger cannot certify that a fragment can coast over an unobserved interval.

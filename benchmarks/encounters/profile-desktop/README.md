# Compiler profiles in Metal replay

**Keep the default build unchanged.** On this exact release the compiler
profile is worth using for an opt-in collision performance build. It
cleared the 10% target for stepping and publishing both Saturn V collisions.
At the whole-frame level the p95 savings fell to **4.12% at 500 m/s and
6.20% at 250 m/s**. Frame 32 at 500 still exceeded 33.33 ms in all 12
pairs. The independent Moon launch showed no clear full-frame gain.

## Step and publication time

Median process statistics in milliseconds, stock → profiled. The last
column is the largest individual observation in each arm. Positive savings
mean faster with the profile. The two orders use six pairs apiece.

| Case | p95 | Paired p95 saving [95% interval] | Stock first / profile first | p99 | Total | Actual max |
|---|---:|---:|---:|---:|---:|---:|
| 500 | 6.868 → 6.055 | 12.02% [10.94, 13.74] | 11.96% / 12.04% | 15.155 → 13.449 | 456.975 → 406.842 | 23.324 → 21.849 |
| 250 | 3.421 → 3.017 | 11.62% [10.28, 12.47] | 11.85% / 11.49% | 7.083 → 6.155 | 253.249 → 223.360 | 7.894 → 7.257 |
| lune | 0.072 → 0.066 | 8.64% [4.41, 9.79] | 9.11% / 6.74% | 0.084 → 0.074 | 10.503 → 9.859 | 0.120 → 0.102 |

Both primary p95 intervals clear 10% overall. Each order has a similar
point estimate, though their separate intervals are wider. Eleven of
twelve pairs improved at 500. In block two the profile cost 0.333 µs
at p95. All twelve improved at 250. Compare the earlier
[isolated physics study](../profile-confirm/README.md) with 11.14% and
12.45% p95 savings. These are separate runs and endpoints.

| Speed · frame → tick | Step ms | Paired step saving [95% interval] | Stock first / profile first | Full frame ms |
|---|---:|---:|---:|---:|
| 500 · 32 → 33 | 22.727 → 20.392 | 10.23% [9.61, 10.67] | 10.39% / 10.19% | 37.083 → 34.451 |
| 500 · 33 → 34 | 15.155 → 13.449 | 11.55% [10.87, 12.02] | 10.87% / 11.72% | 29.930 → 27.897 |
| 250 · 0 → 1 | 7.646 → 6.979 | 8.65% [8.02, 10.16] | 8.60% / 9.08% | 21.338 → 20.813 |
| 250 · 45 → 46 | 7.083 → 6.155 | 13.26% [12.69, 13.56] | 12.69% / 13.56% | 20.779 → 19.712 |
| 250 · 101 → 102 | 3.942 → 3.425 | 12.97% [12.63, 13.55] | 12.87% / 12.97% | 21.511 → 20.709 |
| 250 · 102 → 103 | 3.671 → 3.168 | 13.21% [12.89, 14.86] | 13.11% / 14.06% | 20.641 → 19.759 |

Every fixed step and corresponding full-frame duration improved in each
of the 12 pairs. The slowest step was always frame 32 at 500 and frame 0
at 250. The slowest full frame was always 32 and 169 respectively.

## Rendering and budget misses

| Case · span | p95 ms | Paired p95 saving [95% interval] | Stock first / profile first | p99 ms |
|---|---:|---:|---:|---:|
| 500 · Step CPU | 0.026 → 0.025 | 1.19% [-3.99, 6.19] | 2.74% / 1.13% | 0.102 → 0.098 |
| 500 · Callback | 12.472 → 11.574 | 6.97% [6.36, 8.14] | 6.91% / 8.06% | 20.865 → 18.935 |
| 500 · Callback CPU | 7.140 → 6.861 | 3.42% [2.31, 4.42] | 3.71% / 2.95% | 7.572 → 7.200 |
| 500 · GPU | 8.171 → 8.175 | 0.10% [-0.40, 0.40] | 0.20% / -0.01% | 8.329 → 8.352 |
| 500 · Full frame | 22.350 → 21.422 | 4.12% [3.45, 4.88] | 4.40% / 3.85% | 29.930 → 27.897 |
| 250 · Step CPU | 0.024 → 0.023 | 3.98% [3.00, 7.66] | 6.50% / 3.56% | 0.105 → 0.103 |
| 250 · Callback | 13.161 → 11.712 | 10.93% [10.49, 12.12] | 11.22% / 10.67% | 14.507 → 12.809 |
| 250 · Callback CPU | 12.280 → 10.934 | 10.72% [10.11, 11.59] | 10.71% / 11.02% | 13.399 → 11.793 |
| 250 · GPU | 7.728 → 7.724 | ≈0% [-0.16, 0.20] | -0.13% / 0.17% | 7.988 → 7.973 |
| 250 · Full frame | 22.194 → 20.800 | 6.20% [6.02, 6.59] | 6.16% / 6.31% | 23.576 → 21.926 |
| lune · Step CPU | 0.069 → 0.065 | 6.35% [5.91, 8.75] | 7.45% / 6.20% | 0.084 → 0.073 |
| lune · Callback | 0.882 → 0.835 | 5.24% [1.96, 9.73] | 9.50% / 4.49% | 0.957 → 0.884 |
| lune · Callback CPU | 0.881 → 0.835 | 5.25% [1.96, 9.48] | 9.42% / 4.50% | 0.957 → 0.884 |
| lune · GPU | 7.037 → 7.048 | -0.08% [-0.28, 0.06] | -0.09% / -0.08% | 7.134 → 7.162 |
| lune · Full frame | 8.367 → 8.354 | 0.25% [-0.59, 0.72] | 0.25% / -0.06% | 8.491 → 8.469 |

Calling-thread CPU can be tiny while waiting for parallel work. For
example 500 frame 32 spent a median 25 → 24 µs of calling-thread CPU
in step and publication. This clock cannot measure total CPU work.
GPU results straddle zero for every p95, with opposite order signs on
both collisions. At 250 frame 0, GPU and submit wall time worsened by
1.30% and 1.27% respectively, with intervals including zero. No span
showed a >5% paired median p99 regression overall or by order. The
lunar full-frame p95 order estimates differ in sign.

| 2,172 calls per case per arm | Step >16.67 / >33.33 | Frame >16.67 | Frame >33.33 | Actual worst frame ms |
|---|---:|---:|---:|---:|
| 500 | 12 / 0 → 12 / 0 | 829 → 741 | 12 → 12 | 37.469 → 36.378 |
| 250 | 0 / 0 → 0 / 0 | 1,086 → 1,015 | 0 → 0 | 24.926 → 22.843 |
| lune | 0 / 0 → 0 / 0 | 0 → 0 | 0 → 0 | 9.326 → 9.146 |

The [paired results](summary.csv) include p99, total, maximum, fixed
frames, misses and both order splits with intervals. See also
[per launch](process.csv), [pooled calls](pooled.csv) and
[worst-frame indices](maxima.csv). Span names retain the original CSV
headers. Reduced durations are **all milliseconds**, including
`step_ns` and `step_cpu_ns`. Miss savings are differences in counts.
The [reducer](reduce.py) uses nearest-rank tails and median paired
percentage savings with percentile limits over 10,000 whole-pair
bootstrap samples, seed 9959. The small samples, correlated calls within
each launch, multiple endpoints and single machine limit inference.

## Execution and cost

All 72 processes completed in frozen order from 08:41:00 to 08:44:42 UTC
on December 29, 2026. No substitutions or repeats. The last preflight
CPU sample was 94.1% idle, with 8.9 GiB available and no competing
project jobs observed. Both releases and helper inputs passed the
before and after identity checks. All 13,032 measured rows and 2,160
held views matched the reference fields. Every timed final KFR and PNG
matched its corresponding untimed reference byte for byte before linking
the duplicate file to that local copy. CSVs and hashes remain separate.

The earlier single-job Cargo logs show 156 s stock, 81 s instrumented
and 160 s profile-use builds. The training build had different targets,
so these logs cannot isolate the overhead of compiler profiling. Producing a
fresh profile also requires two training replays, matching LLVM 23.1.8
tools, profile merging, coverage review and validation. The 1,362,512-byte
profile led to a desktop executable 38,512 bytes smaller and a library
4,162,544 bytes larger. The [coverage report](../profile-confirm/README.md)
accounts for 1,051 missing definitions and no hash mismatches. New source,
compiler or flag changes need a fresh profile and revalidation before
use. No package, game or default setting changed.

## What ran

This [preregistered screen](PLAN.md) uses the unchanged [default desktop releases](../profile-confirm/README.md) at
04ffed92 (models 453/454). The earlier experiment trained once on
parked 350 and 450 m/s runs. Only the library received the compiler
profile. Neither game was rebuilt, relinked, packaged or instrumented for
this study. [SHA-256 and byte sizes](inputs.csv) pin the two applications,
their linked libraries, the profile, input parts, recordings and helper outputs.
There are no lunar-practice feature changes here.

Each application uses a new private home, working directory and temporary
directory per launch, stock parts without KSP content, and
`ASTRAL_PHYSICS_THREADS=4`. The latter configures the debris pool. It does
not force parallel work on every call or count threads actually running.
The native logs identify Apple M3 Max, macOS 27.2.1, 36 GiB, 3456×2234
offscreen scene, depth and output, 4× MSAA, nominal thermal state, low
power off. Each measured frame had one command buffer in flight and no
display presentation. CPU counters were enabled in both arms.

### Correctness before timing

The standalone [Rust helper](neutral.rs) uses the retained release library
of each arm and the original crash digest. [Generator](generate.py) starts
each practice paused and checks the two-vessel setup. Each independent
394-byte KMR decodes to a 60 Hz, model 453 run with **one** command,
Pause at tick zero to unpause, no further input. Origins 13 and 14 select
500 and 250. Same-speed recordings are identical across arms. Both live
and replayed trajectories agree through 181 actual steps with no limited
encounter, stalled clock or desynchronised ship or debris. At every reached
step the two helper histories agree with [reference rows](../high-speed/work/ticks.csv)
on the full ship, contact and terrain digest, status, debris, edits,
contact count and time at the reference precision. Setup already advanced
1/60 s. Final clocks were 3.01701642038465678 and 3.02652014103075517 s.
Neither clock is reconstructed from an ideal tick rate.

The [desktop timeline](../../../src/mission_profile.rs) with start zero
holds tape tick zero for frames −30 through −1. Frames 0 through 180
advance once each and reach ticks 1 through 181. A zero-based example
row i therefore corresponds to frame i and tick i+1, including the first
call. Fixed frames 32/33 reach 33/34, and 0/45/101/102 reach 1/46/102/103.
Every desktop trace matches the independent helper on frame mapping, tick,
seconds to all printed digits, body, status, stages, thrust, parts, debris,
revision, contacts and starts. We check the host patch count too. The
desktop exports no per-frame full state digest, so that check belongs to
the separate helper histories.

The transfer control uses the first 181 steps of the independent guided
Moon launch `lune.kmr`. Both helpers also completed all 123,469 ticks
to a 0.350 m/s landing with 8.54% fuel. Both original applications'
`--mission` reports matched at 0.35 m/s, 8.5% fuel and 4.69 g peak.
The 68-tick `impact.kmr` rendezvous is a separate untimed replay check.

All 20 untimed full-panel captures (two builds × four recordings × two
modes, plus two direct practice speeds per build) produced matching final KFR
and PNG bytes **across builds within each mode**. Replaying each KFR with
its original binary reproduced its PNG exactly. Cross-mode checks matter.

- Both Saturn recordings and impact produce identical endpoint pixels via
  direct recording and timeline. Their KFRs differ only in the resident
  mesh revision and trailing checksum.
- Direct `--capture saturn` ends paused with different HUD shapes and
  glyphs. Both speeds have identical frame headers and identical encoded
  sections after those two batches through the last data byte compared
  with direct recording capture. The HUD and checksum differ.
- Lune's single-frame recording capture differs from the timeline final
  frame including scene parameters in both builds. Direct seek and
  sequential rendering have different view histories. We make no claim
  of pixel equivalence between those modes. The same-mode and every-row
  checks still pass.

### Timing interpretation

[Publication](../../../src/mission.rs) copies the reached run and updates
chart and effects. Step wall includes playback advance and publication,
before collecting trace fields and drawing. Step CPU is calling-thread
time and excludes other workers. [Native counters](../../../native/host.m)
cover callback through encoding, submission, GPU execution and offscreen
begin to completion. These intervals overlap. The end-to-end number is for
a serialized offscreen frame. It excludes application startup and the final
KFR and PNG file writes. None of these numbers measures live display FPS,
input latency, a paced interactive worker or the newer lunar build.

## Reproduction

Use the local worktree `/private/tmp/astral-23-profile-desktop-59aff610-99b`.
All originals remain in `target/desktop`, including the failed sandbox
probe in `parity` (Metal unavailable there), the successful Metal controls
in `checks` and `scene`, both helpers, every launch and all comparison
logs. [Raw evidence](evidence.zip) includes controls, helper source and
compiler arguments, tapes, identity and per-launch proofs, raw CSVs, logs,
preflight summary and run ledger. The archive SHA-256 is
`0a6006923b6819f316123af995641606cecef8e5b09452ab9451a7625a7f2433`. The large KFRs, PNGs and executables stay local.
For example, see `checks/base/500/timeline/frame.png`,
`checks/trial/250/timeline/frame.kfr` and `series/runs/01/steps.csv`
under that directory.
To reduce existing captures without recapturing, from the worktree root
use a new output name for the last argument.

```sh
d=benchmarks/encounters/profile-desktop
c=/private/tmp/astral-23-profile-confirm-04ffed92-99b/target/confirm
x=target/desktop
python3 -B "$d/verify.py" "$c" "$x"
python3 -B "$d/series.py" "$c" "$x" check
python3 -B "$d/series.py" "$c" "$x" plan | cmp - "$d/order.csv"
python3 -B "$d/reduce.py" "$c" "$x" independent
```

The raw CSVs can also be reduced without the binaries. Extract
`evidence.zip` in a fresh directory and use the archive-only mode
below. This checks the CSV hashes, frame counts and nonclock rows.
The Python scripts require Python 3.15 with assertions enabled.
Full identity, image and replay verification requires the retained files.

```sh
python3 -B "$d/reduce.py" "$c" path/to/extracted independent archive
```

For a **new study**, supply a fresh output path. Keep the old confirmation
root read-only. The generator uses only `rustc` for the separate helper
and imports the original compile arguments. It does not invoke Cargo.
Use an environment with offscreen Metal access. Private paths in the new
helper arguments, binaries and compilation logs change their hashes, so
audit new identities before freezing a new input manifest in a separate
study. Do not overwrite these inputs.

```sh
mkdir -p "$new/series"
python3 -B "$d/generate.py" "$c" "$new/helper" > "$new/helper.log"
python3 -B "$d/capture.py" "$c" "$new" checks > "$new/checks.log"
python3 -B "$d/scene.py" "$c" "$new" > "$new/scene.log"
python3 -B "$d/verify.py" "$c" "$new" > "$new/frozen.log"
python3 -B "$d/inputs.py" "$c" "$new" > "$new/inputs.csv"
```

The original run used an exclusive grant after peer clearance and live
preflight (`pmset -g therm`, disk space, three `top` samples and a
process check for competing workloads). The following documents the
original command, which needs a fresh grant, a future UTC start, a
matching manifest and a new preflight for any future experiment.

```sh
python3 -Bu "$d/series.py" "$c" "$x" reserved 2026-12-29T08:41:00+00:00 350 > "$x/series/run.log" 2>&1
python3 -B "$d/evidence.py" "$c" "$x" archive.zip
```

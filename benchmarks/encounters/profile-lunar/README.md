# Moon practice compiler profile on Apple silicon

**Hold the optional package.** The initial screen for `23-profile-lunar`
cleared both replay-step targets and improved offscreen frame times,
but 250 m/s submission p99 crossed the 5% regression limit. Keep the
isolated tool for experiments. The ordinary release, previous packages
and physics remain unchanged. No repeat, retraining or deployment.

## Measured transfer

All 72 launches completed in the exclusive Dec 29 2026 window from
09:12:00 to 09:15:43 UTC. The [plan](PLAN.md) was frozen at
`a6b751db` after parity. Both binaries and all 295 input paths passed
pre/post checks. Every launch matched its reference on step and host
nonclock fields and final KFR and PNG bytes. The test used Apple M3 Max
offscreen Metal, 3456 × 2234, 4× MSAA, four configured physics workers
and one frame in flight. No pilot or previous version contributes data.

Times are milliseconds, stock → trial. Each estimate is the median
of 12 within-pair percentage savings with a 95% whole-pair bootstrap
interval (10,000 resamples). Order columns give six pairs each, stock
first / trial first. The savings need not equal ratios of arm medians.
Process p95 and p99 are nearest-rank over 181 measured frames, after
30 held views of tape tick zero. The process totals sum step durations
only. Worst observations span all 2,172 measured frames per arm and case.

| Replay + publication | p95 | Saving [95% interval] | By order | p99 | Total | Worst |
|---|---:|---:|---:|---:|---:|---:|
| 500 | 6.843 → 6.078 | 11.16% [10.12, 12.14] | 11.54% / 10.83% | 15.158 → 13.471 | 458.577 → 406.208 | 27.179 → 21.017 |
| 250 | 3.441 → 3.012 | 12.21% [10.99, 14.11] | 12.23% / 11.96% | 6.986 → 6.155 | 253.024 → 223.605 | 7.823 → 7.101 |
| lune | 0.072 → 0.067 | 5.76% [5.10, 7.85] | 5.12% / 6.62% | 0.086 → 0.082 | 10.601 → 9.983 | 0.110 → 0.121 |

The two collisions improved step p99 by 11.24% [10.25, 11.57]
and 12.08% [10.76, 13.00]. Full-frame p99 improved by 6.09%
[5.65, 6.46] and 7.53% [7.16, 8.51]. Both launch orders favored
the trial on all four endpoints. The independent `lune` control uses
only the first 181 launch frames. Its worst single step increased by
11.9 µs and pooled p99 by 0.875 µs, despite favorable process medians.

### Submission exception at 250 m/s

| Span p99 | Arm medians | Paired saving [95% interval] | Stock first [95%] | Trial first [95%] |
|---|---:|---:|---:|---:|
| Submit wall | 1.426 → 1.494 | −5.61% [−7.34, 0.65] | −5.61% [−9.32, 0.55] | −3.36% [−12.79, 2.19] |
| Submit CPU | 1.426 → 1.493 | −5.62% [−7.05, 0.66] | −5.62% [−6.93, 0.55] | −3.35% [−12.78, 2.19] |

Both clocks lost in eight pairs, five stock-first and three trial-first.
These clocks cover the same submission and are correlated. Intervals
include zero. The point estimates breach the guard even though the
underlying effect is uncertain. Pooled submit wall p99 was 1.415 → 1.465.
The pooled figure cannot replace the paired statistic. In a descriptive
check of [raw rows](evidence.zip), frame 0 was the slowest submission
in all 24 launches. Frame 47 supplied the second slowest (process p99)
in eight of twelve launches per arm on both clocks. Full-frame maxima
instead occurred at frame 169 in all 24 launches. Any further test
needs a separate plan and clearance.

### Remaining stalls

| Case | Step >16.67 / >33.33 | Full >16.67 | Full >33.33 | Worst full frame |
|---|---:|---:|---:|---:|
| 500 | 12 / 0 → 12 / 0 | 855 → 739 | 12 → 12 | 42.487 → 35.644 |
| 250 | 0 / 0 → 0 / 0 | 1,088 → 1,018 | 0 → 0 | 24.903 → 22.850 |
| lune | 0 / 0 → 0 / 0 | 0 → 0 | 0 → 0 | 9.282 → 8.740 |

The 500 m/s frame 32 still exceeded 33.33 ms in every run. All fixed
step and frame medians improved. At 250, frame 0 was always the most
expensive step, while frame 169 improved 8.59% [7.85, 9.29] end to end.

| Speed · frame → reached tick | Step | Saving [95% interval] | By order | Full frame |
|---|---:|---:|---:|---:|
| 500 · 32 → 33 | 22.734 → 20.490 | 9.81% [9.39, 10.39] | 9.99% / 9.59% | 36.927 → 34.619 |
| 500 · 33 → 34 | 15.158 → 13.471 | 11.24% [10.25, 11.57] | 11.24% / 11.14% | 29.875 → 28.069 |
| 250 · 0 → 1 | 7.622 → 6.952 | 8.98% [8.48, 9.35] | 9.08% / 8.79% | 21.450 → 20.824 |
| 250 · 45 → 46 | 6.986 → 6.155 | 12.08% [10.76, 13.00] | 11.26% / 12.20% | 20.744 → 19.613 |
| 250 · 101 → 102 | 3.928 → 3.425 | 12.79% [11.90, 13.07] | 12.91% / 12.66% | 21.444 → 20.716 |
| 250 · 102 → 103 | 3.656 → 3.152 | 13.60% [12.07, 14.49] | 13.73% / 13.60% | 20.466 → 19.678 |
| 250 · 169 → 170 | 1.739 → 1.555 | 10.63% [9.07, 12.34] | 11.35% / 10.21% | 24.447 → 22.376 |

### Other clocks

| Case · span | p95 | Saving [95% interval] | By order | p99 |
|---|---:|---:|---:|---:|
| 500 · Step CPU | 0.026 → 0.025 | 7.34% [2.63, 9.67] | 7.34% / 6.02% | 0.115 → 0.104 |
| 500 · Callback | 12.375 → 11.575 | 6.50% [5.59, 7.52] | 6.38% / 6.58% | 20.859 → 19.044 |
| 500 · Callback CPU | 7.134 → 6.866 | 3.93% [3.60, 4.71] | 3.91% / 4.10% | 7.416 → 7.135 |
| 500 · GPU | 8.168 → 8.159 | 0.12% [-0.27, 0.41] | 0.20% / -0.04% | 8.312 → 8.323 |
| 500 · Full frame | 22.182 → 21.407 | 3.91% [3.24, 4.35] | 4.35% / 3.56% | 29.875 → 28.069 |
| 250 · Step CPU | 0.024 → 0.023 | 2.97% [-0.45, 4.47] | 2.47% / 3.59% | 0.106 → 0.104 |
| 250 · Callback | 13.156 → 11.659 | 11.50% [10.78, 12.28] | 11.04% / 12.13% | 14.597 → 12.703 |
| 250 · Callback CPU | 12.279 → 10.872 | 11.67% [10.92, 12.24] | 11.39% / 11.94% | 13.443 → 11.756 |
| 250 · GPU | 7.697 → 7.718 | -0.30% [-0.52, 0.52] | -0.44% / 0.17% | 7.995 → 7.964 |
| 250 · Full frame | 22.132 → 20.711 | 6.40% [6.29, 6.95] | 6.38% / 6.53% | 23.508 → 21.659 |
| lune · Step CPU | 0.069 → 0.065 | 5.27% [3.88, 7.15] | 4.48% / 6.55% | 0.086 → 0.081 |
| lune · Callback | 0.870 → 0.831 | 4.46% [1.98, 5.48] | 4.46% / 4.65% | 0.947 → 0.872 |
| lune · Callback CPU | 0.869 → 0.831 | 4.60% [2.03, 5.58] | 4.60% / 4.66% | 0.947 → 0.871 |
| lune · GPU | 7.042 → 7.048 | -0.10% [-0.21, 0.04] | -0.05% / -0.13% | 7.111 → 7.119 |
| lune · Full frame | 8.388 → 8.343 | 0.51% [0.25, 0.69] | 0.37% / 0.59% | 8.492 → 8.442 |

[Replay advance and publication](../../../src/mission.rs) include copying
the reached run and updating chart and effects. CPU measures just the
calling thread, e.g. only 26 → 24 µs median at 500 frame 32. It omits
work on other threads. [Native counters](../../../native/host.m) cover
callback through encoding, submission, GPU execution and serialized
offscreen start to completion. These spans overlap. GPU p95 estimates
are small and all three intervals include zero. Application launch,
final disk writes, visible presentation, pacing and interactive input
are outside the endpoints. These results cannot predict live FPS.

See [all paired estimates](summary.csv) for both order intervals,
[per-launch data](process.csv), [peak locations](maxima.csv) and
[pooled observations](pooled.csv). The intervals describe a small sample
on one host, with no correction for inspecting multiple endpoints.

## What changed

[Optional build tool](../../../tools/collision_pgo/README.md) at `a3ede067`.
All three arms use commit `b7be68861df16804e8f021db398f20d0155891eb`,
models 453/454, 1,178 pinned inputs and default Apple silicon desktop
features. One offline frozen Cargo job per build, sequentially, with
unchanged release codegen and ThinLTO. The compiler is rustc 1.101.0,
host aarch64-apple-darwin, LLVM 23.1.8 with matching private Rust tools.
The [identity ledger](identity.csv) records linked library hashes, sizes,
native objects and normalized arguments. The wrapper affects crate
identity, so both scored arms use it. The independent ordinary binary
(025d49cc) and signed game (03684987) are parity references only.

Training used two separate 181-call parked 350 and 450 m/s runs at four
workers. A tiny ThinLTO probe distinguished front-end from IR profile
formats. Rust's supported generation flag enabled both library and
training-only driver. The merge included exactly the two
[fresh files](profile.json) without rewriting counts. Only the trial
game library received the merged profile. Neither scored app entry point
nor example received profiling flags. The game and application share
the normalized Rust name, so the wrapper checks source path and crate
type. The [coverage audit](coverage.txt) found 2,934 name and control-flow
hash matches of 3,988 library definitions and 138 driver-only profile
records. Diagnostics for the 1,054 library definitions missing profile
data reported zero counts discarded. The audit found no profile mismatch.
There were 2,827 annotated trial functions including 858 with positive
counts, versus zero annotated on stock. Entry counts were 173,153 for
`Debris::step_piece`, 989,908 for `Sweep::measure` and 432,700 for
`Hull::solve_from`.

The three stages took 92.4 seconds for the trainer including training
and merge, 132.8 for trial and 130.0 for stock, plus export and final
audit. Both releases used optimization level 3 and one codegen unit.
The existing atomic fetch_update warning was common to all three. Budget around
1.8 GiB for the resulting build directory, more for validation. Five
guard tests covered exclusive output, stale counts, input drift, tool
version and wrapper identity. No binary or generated profile goes into
the source tree. Every revision, feature set or compiler change needs a
fresh profile and a repeat of the correctness and performance checks.

## Parity before measurement

* [History checks](history.py) compared both arms at 1/2/4/5 configured
  workers with the ordinary lunar release. All 1,562 rows per run
  matched on both parked collisions and the 1,200-step flight, including
  work, stops and full fleet/terrain digests with collision impulses.
  A separate helper linked against each actual release library checked
  serialization before each call, stepped the original and restored
  worlds, and compared reached clocks, ship and debris synchronization,
  digest and serialized result. Helpers never supplied timings.
* Each worker reproduced five reference mission tapes and the contact
  log. The 123,469-tick Moon mission included 24 restores. Both desktop
  mission logs matched the ordinary and signed references with a
  0.35 m/s landing, 8.5% fuel and 633 m/s remaining.
* [Practice and event checks](extra.rs) preserved clocks even when an
  event interrupted a step. Both Saturn practices matched through all
  181 ticks including 54 and 58 event returns respectively. The 8 km/s
  vertical and angled Moon cases stopped on the first call at
  4.531606 and 2.247596 ms. They matched ordinary work, entire serialized
  pilot states and replay for the first four ticks, conserving 1,050 kg.
  The 8 km/s rendezvous matched the 490-call direct history, with a
  session checkpoint just before call 479 (zero-based), then exact
  through contact and playback. No new collision bound is implied.
* The initial comparison between a pristine pilot and a suspended
  checkpoint failed. Suspension sends neutral steering, storing negative
  zero yaw. Steering alone reproduced exactly the single 0 → 128 byte
  change at zero-based pilot byte offset 1679 for either Saturn and 486 for either
  lunar approach. Supplying −0 yaw reproduced the pristine state.
  Likewise direct stepping versus session input produced a one-byte
  difference (offset 758 on the first call) during the 479 precontact
  rendezvous calls. Steering alone reproduced the session state throughout
  that interval. The untouched direct history remained the ordinary
  reference. No state or digest was normalized. Saved bytes survived
  reload exactly. Suspended and restored states matched ship by ship,
  including terrain and separate transient collision starts. Subsequent
  practice comparisons used unmodified steps and event histories.
* Twenty Metal controls compared timeline and direct frames for both
  collisions, Moon launch and 68-step impact, plus both direct Saturn
  scenes. Every same-mode cross-build KFR and PNG matched, and KFR
  playback reproduced the captured PNG. Comparing modes *within* an
  arm, timeline versus recording in Saturn and impact differed only
  in resident mesh revision and checksum, with identical PNG. The
  paused practice and recording differed in HUD data with matching
  scene geometry. The Moon launch view depends on camera history, so
  only same-mode equality was required.
* [Signed checks](compare.py) verified the installed executable hash
  read-only and matched the saved verification manifest for 26 further
  captures and four saves across both arms, all 56 hashes. These include
  hidden-flash Saturn at reached ticks 33 and 46, replay to tick 181
  with final saves, hidden-flash rendezvous at 480, and both Moon
  approaches at ticks 1 and 4 with flashes visible and hidden. Each
  visible/hidden pair was distinct and all KFR replays matched. Large
  outputs are local. [Identical new images](share.py) share storage
  after byte comparison. These checks do not certify every rendered
  frame, other hardware, Vulkan or live input.

## Reproduction

The retained worktree is
`/private/tmp/astral-23-profile-lunar-b7be6886-99b`.
Keep `target/lunar` there intact, including `probe`, `opening-probe`,
`suspension-probe`, `helper`, `checks`, `scene`, `signed`, `build` and
`series`. The respective executable paths under `target/lunar/build`
are `base/target/release/astral-explorers` and
`trial/target/release/astral-explorers`. The comparison scripts load
the earlier method from Git object `24966e1539181072dca76c82cb2978dc3ac1ba19`
and apply [the recorded edits](prepare.py) for the new profile, hashes,
helper, seed and frame 169. Use Python 3.15 with assertions enabled.

For the existing worktree, recheck the complete local evidence without
new launches. Use a new destination for reduction.

```sh
d=benchmarks/encounters/profile-lunar
x=target/lunar
m="$x/method"
python3 -B "$m/verify.py" "$x/build" "$x"
python3 -B "$m/series.py" "$x/build" "$x" plan | cmp - "$d/order.csv"
python3 -B "$m/series.py" "$x/build" "$x" check
python3 -B "$m/reduce.py" "$x/build" "$x" independent
```

For a **new study**, set `x` to a fresh private path and `LLVM_BIN`
to the matching Rust LLVM tools. Set `u` to the ordinary lunar control
directory and `app` to the original verified bundle with sibling
`verification/`. Here these were
`/private/tmp/astral-23-lunar-check-04ffed92-7a4/target/lunar-check`
and `wt-9f737e81-096/dist/lunar-flight-b7be6886/Astral Explorers.app`.
Keep them read-only. Use an offscreen Metal session with private homes.

```sh
set -eu
d=benchmarks/encounters/profile-lunar
mkdir "$x"
m="$x/method"
python3 -B tools/collision_pgo/test_build.py -v > "$x/test.log" 2>&1
python3 -Bu tools/collision_pgo/build.py \
  --revision b7be68861df16804e8f021db398f20d0155891eb \
  --output "$x/build" --rustc "$(rustc --print sysroot)/bin/rustc" \
  --llvm-bin "$LLVM_BIN" > "$x/build.log" 2>&1
python3 -B "$d/prepare.py" "$x"
python3 -B "$d/history.py" "$x" "$u" > "$x/history-3.log" 2>&1
python3 -B "$m/capture.py" "$x/build" "$x" checks > "$x/checks.log" 2>&1
python3 -B "$m/scene.py" "$x/build" "$x" > "$x/scene.log" 2>&1
python3 -B "$m/verify.py" "$x/build" "$x" > "$x/frozen.log" 2>&1
python3 -B "$d/compare.py" "$x" "$u" "$app" > "$x/signed.log" 2>&1
python3 -B "$d/share.py" "$x" > "$x/all.sha256"
python3 -B "$m/inputs.py" "$x/build" "$x" > "$m/inputs.csv"
python3 -B "$m/series.py" "$x/build" "$x" plan > "$m/order.csv"
python3 -B "$m/series.py" "$x/build" "$x" check
mkdir "$x/series"
```

A fresh experiment requires a new audit and reservation. Paths, compiler
identity, counts and input hashes may differ. The original run used
`pmset -g therm`, power settings, three `top` samples (last 90.36%
idle), 6.4 GiB free and a process list without competing builds or games.
The first native log and each successive launch reported thermal state
and low-power flags both zero. After a separate live preflight, save its
log to `$x/series/preflight.log`. The original command used
`start=2026-12-29T09:12:00+00:00` under a 350-second cap. The following
commands require a newly approved future start and a fresh directory.

```sh
python3 -Bu "$m/series.py" "$x/build" "$x" reserved "$start" 350 > "$x/series/run.log" 2>&1
python3 -B "$m/evidence.py" "$x/build" "$x" archive.zip
python3 -B "$d/proof.py" "$x"
python3 -B "$d/compact.py" "$x"
python3 -B "$m/reduce.py" "$x/build" "$x" results
```

[Build audit](audit.zip) includes source and tool manifests, compile
arguments, warnings, probes, controls and hashes. [Raw series](evidence.zip)
includes all launch CSVs, logs, per-launch hashes, order, method, controls,
helper source, tapes and event records. Identical helper files have one
copy plus a path and hash index. Large binaries, generated profiles,
images and saves stay in the retained worktree. The SHA-256 values are

* `audit.zip` — `86db8ca16d0688015172ca19a9a47a6da5a95037d0131f8313e00535f192ae57`
* `evidence.zip` — `ac82c1422d2dab883416d7a17ae4194de205fbd60a2b5c99b6aabff86f5c84d3`

The extracted archive independently reproduced all four result tables
byte for byte. This checks timing row hashes, frame mapping and nonclock
rows. Full image and game identity checks need the local originals.

```sh
d=benchmarks/encounters/profile-lunar
out=$(mktemp -d)
unzip -q "$d/evidence.zip" -d "$out"
python3 -B "$out/method/reduce.py" unused "$out" reduced archive
for name in summary pooled process maxima; do
    cmp "$d/$name.csv" "$out/reduced/$name.csv"
done
```

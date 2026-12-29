# Compiler profiles for the unmodified Saturn V release

**23-profile-confirm** · Frozen source `04ffed92d58354c07bd4daaa8f0612dd26bc92c1`,
models 453/454. [Preregistered plan](PLAN.md) and launch order in
`ea62d62a`. No game, desktop, package or default flag changes.

## Result

**The 95th percentile of physics step time improved by more than 10%
on both held-out collisions.** The 500 m/s crash still exceeded 16.67 ms
at tick 32 in all 60 blocks, even with the profile. Keep the default
build and evaluate the retained Metal executables independently.
These measurements exclude application publication, rendering,
startup and presentation.

| Original 60 Hz example | Per-process p95 ms, stock → PGO | Paired saving [95% interval] | Stock first / PGO first | p99 ms | Total ms | Peak ms | Actual maximum ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| Parked 500 m/s | 6.781 → 6.033 | 11.14% [10.93, 11.50] | 11.12% / 11.33% | 15.288 → 13.675 | 445.30 → 396.83 | 22.908 → 20.782 | 25.658 → 21.224 |
| Parked 250 m/s | 3.414 → 2.986 | 12.45% [12.04, 12.74] | 12.35% / 12.47% | 6.875 → 6.085 | 238.52 → 211.10 | 7.622 → 6.943 | 8.085 → 7.313 |
| Solo, pitch tick 120 | 1.261 → 1.094 | 13.23% [12.81, 13.81] | 13.77% / 12.97% | 2.106 → 1.840 | 425.96 → 375.14 | 9.684 → 9.031 | 10.362 → 9.402 |

All times except the actual maximum are medians of 60 process
statistics. Percentages are medians of paired percentage savings.
Process p99 savings were 10.78%, 11.58% and 12.43% respectively.
Both collision p95 intervals lie wholly above the target, with
consistent signs in the two launch orders.

| Fixed tick | Median ms, stock → PGO | Paired saving [95% interval] | Stock first / PGO first |
|---|---:|---:|---:|
| 500 · 32 | 22.908 → 20.782 | 9.28% [9.14, 9.52] | 9.24% / 9.36% |
| 500 · 33 | 15.288 → 13.675 | 10.78% [10.23, 11.19] | 10.99% / 10.25% |
| 250 · 0 | 7.622 → 6.943 | 8.96% [8.68, 9.71] | 8.05% / 9.70% |
| 250 · 45 | 6.875 → 6.085 | 11.58% [11.20, 11.89] | 11.55% / 11.67% |
| 250 · 101 | 3.922 → 3.400 | 12.83% [12.33, 13.39] | 12.98% / 12.51% |
| 250 · 102 | 3.600 → 3.140 | 12.71% [12.30, 13.44] | 13.04% / 12.51% |
| Fly · 633 | 9.474 → 9.031 | 4.67% [4.53, 4.85] | 4.65% / 4.69% |
| Fly · 760 | 9.669 → 8.112 | 16.17% [16.01, 16.31] | 16.40% / 16.05% |

Every primary fixed median and absolute maximum fell. The worst
500 and 250 steps were always 32 and 0 respectively. The slowest
flight step moved from tick 760 in 54/60 stock runs (633 in six)
to 633 in every profiled run.

| Pooled calls per arm | p95 ms | p99 ms | >16.67 ms, stock → PGO | >33.33 ms |
|---|---:|---:|---:|---:|
| 500 · 10,860 | 6.900 → 6.086 | 15.127 → 13.533 | 60 → 60 | 0 → 0 |
| 250 · 10,860 | 3.432 → 3.003 | 6.803 → 6.020 | 0 → 0 | 0 → 0 |
| Fly · 72,000 | 1.269 → 1.099 | 2.226 → 1.927 | 0 → 0 | 0 → 0 |

### Separate supplemental series using the pilot binaries

The 16 **headless pilot fixtures** had no paired or pooled p99
regression above 5%. Their short 3–5 step histories make per-process
p95 and p99 both equal the maximum. The oblique ground peak dropped
from 41.030 to 39.350 ms (3.89% paired saving), with 180 calls
above 16.67 ms and 60 above 33.33 ms on each arm. Ridge fell from
15.737 to 15.160 ms (3.68%). No other supplemental case crossed either
deadline. The 8 km/s head-on small pair improved 10.29% and the
glancing pair 8.28% at p99.

Two microsecond cases changed sign by order. Ground-slow peak
went from 32.688 to 32.917 μs with a paired saving of +0.316%
[−0.895, +0.999], +0.792% / −0.464% by first arm. Ground-landing
went from 47.605 to 48.500 μs with +0.042% [−1.840, +2.736],
−0.132% / +0.401%. Neither establishes a gain. Tank-slow, previously
order-sensitive, improved 6.04% [3.71, 8.23] across the 60 new pairs.
Pooled p99 rose on ground-earth (219.625 → 220.375 μs, +0.34% cost)
and ground-earth-intact (354.250 → 359.666 μs, +1.53%). These checks
cannot exclude regressions of the new desktop-feature profile in
different workloads.

### Method and evidence

The exclusive run on 2026-12-29 lasted from 08:24:30 to 08:27:07 UTC.
[Preflight](preflight.txt) showed 91.56% and 85.87% idle after the first
sample, no competing project jobs and a transient Conductor spike to
86.5% of one core. Normal background services remained. All 488
launches matched the frozen order. Eight unscored warmups preceded
60 paired blocks for each input, with four workers and 30 stock-first
pairs per input. No dropped or replacement runs. All timed nonclock
rows, library and binary identities passed. Each block uses a new
process per arm per input, with the 16 supplemental cases sharing a
single process in fixed order. [Intervals](PLAN.md) use 10,000 block
resamples. They describe this host, profile and build. Pooled ticks
are correlated within a run and do not increase the number of
independent pairs.

* [Summary and worst ticks](summary.csv), [paired estimates, intervals
  and order splits](effects.csv), [fixed ticks and deadline misses](deadlines.csv),
  [pooled distributions](pooled.csv), [all blocks](blocks.csv).
* [Raw clock and reference data](raw.zip) and [build, training, profile,
  IR, verification logs and checksums](proof.zip) from [evidence.py](evidence.py).
  Home paths are redacted as `$HOME` in compiler arguments and Cargo
  messages. The archive contains the experiment's profile inputs for
  audit only. No build reads the archive.
* Run `python3 -B benchmarks/encounters/profile-confirm/verify.py`
  from the repository root. It checks the Git export, build records,
  profile and IR, 80 control file hashes, the launch sequence and
  all five tables without running the game. Re-merging the two raw
  inputs with the pinned LLVM reproduced the exact profile.

## Scope and repeatability

Default Cargo features (`default`, `desktop`) on the shared 14-core
Apple M3 Max, macOS 27.2.1 arm64, stable rustc 1.101.0 with LLVM 23.1.8.
Each arm uses a fresh target outside the shared source export. All
2,696 input files match Git, including all native and game sources,
examples, content, build script and Cargo inputs. The production sources
and examples match signed-source `e7f8db9b`. No pilot fixture generation
or extra method is present in this export.

[wrapper.sh](wrapper.sh) distinguishes `astral_explorers` library
(`src/lib.rs`) from `astral_explorers` binary (`src/main.rs`) using the
source path and crate type. Instrument only the library and original
Saturn harness for training. Use the new profile only when compiling
the trial library. Keep dependencies, build script, original example
executables and app free of PGO flags in scored builds. Release,
optimization level 3, one codegen unit, ThinLTO, default target,
native objects, precision and dependency options are matched.
No instrumented process supplies timing data.

The original [pilot tools](../profile-crash/tools.sh) were read
in place. [tools.sh](tools.sh) rechecks the pinned archive and the
three executables and LLVM library against its contents. Training
consisted of exactly `parked 350 181` then `parked 450 181` on four
workers. Both runs reached their 181st calls and matched the unscored
pilot training trajectories on all CSV fields after removing elapsed
time. The raw profiles differ from the pilot and were merged into
one new profile, SHA-256
`bf2f98389af69ad41413a16a2fdc0086278b6a6c86b7c7d99583e01d25e5209e`.

The **supplemental series** uses the two [pilot](../profile-crash/)
`fast_work` executables, their own earlier library builds and pilot
profile, solely to retain the 16 small-craft and ground controls. No
pilot observations enter the new sample. The supplemental measurements
cannot establish performance of the new game library in those cases.

## Compiler and replay controls

[Artifact identities](identity.csv) include each library, executable,
actual dependency path checks and normalized argument hashes. In each
arm the stock Saturn example, mission replay and Metal application link
one library. Recheck with [verify_build.py](verify_build.py). It also
compares the dependency build records and detects any extra profile
flags or unexpected instrumentation on measured binaries. The host
and audio objects match byte for byte in all three builds.

| Artifact | Stock bytes | Profiled bytes | Stock SHA-256 prefix | Profiled prefix |
|---|---:|---:|---|---|
| Library | 144,714,360 | 148,876,904 | `4d7dbc21` | `c69b660e` |
| Saturn example | 56,859,568 | 57,108,528 | `38fc8b06` | `b733e38d` |
| Metal desktop | 128,597,488 | 128,558,976 | `48229a78` | `6e6dd1e9` |
| Mission replay | 57,078,224 | 57,294,608 | `a2dc1868` | `02f811d7` |

The matching private LLVM 23.1.8 tool merged 3,073 records. [Coverage
checks](../profile-crash/coverage.py) matched 2,935 of 3,986 training
library definitions by full name and hash. The other 1,051 definitions
were absent and correspond one for one with the missing-profile warnings.
All reported zero counts discarded. No hash mismatches. The preexisting
`fetch_update` deprecation appeared in every library build. The actual
profiled ThinLTO input has 2,828 entry annotations (865 positive), versus
none in stock. Entry counts are 172,019 for `Debris::step_piece`,
991,232 for `Sweep::measure` and 433,018 for `Hull::solve_from`.
The compiler counts describe training. They are independent of the
simulation work counters used for parity.

Both untouched Saturn binaries ran with 1/2/4/5 physics workers. Each
matched all 1,562 [recorded ticks](../high-speed/work/ticks.csv) and
the [signed-source histories](../strike/combined/raw.zip). The trace
hash covers every serialized ship with debris, transient contacts and
encoded terrain. Independent plain calls also matched every nonclock
column, including time reached, collision and work counters, losses,
altitude, speed, edits and status. The original driver asserts positive
advance and shared ship and debris epochs. The supplemental pair
matched all 71 pilot and signed-source rows per worker count and
every nonclock column, with no limited advance.

[replay.py](replay.py) builds an external **untimed** driver using each
actual release library. It takes the original mission record and
checkpoint assertions, fixes playback to 60 Hz per worker setting,
and adds a separate per-call Saturn restore test using the original
parked setup and digest. For each primary step the restored fleet
(including companions and terrain) and uninterrupted fleet receive the
same input. Check identical resulting serialized state and digest,
positive advance, common epochs, no work limit and every recorded hash.
The external harness uses only selected imports and no usage banner
at runtime, so its separate compiler log includes unused externs and
an unused usage string. No code is injected into either release.

Across both arms and 1/2/4/5 workers, all 12,496 paired step restores
matched. Each of the eight runs reproduced all five [mission
recordings](../../mission/), all contact groups and 32 pre-transition
restores. The guided Moon landing used 123,469 ticks, touched down at
0.349581 m/s and retained 8.54% fuel. The other recordings were
formation (145 ticks), closing (91), impact (68) and avoidance (234).

## Desktop handoff

Keep both executables for `23-profile-desktop` under
`/private/tmp/astral-23-profile-confirm-04ffed92-99b/target/confirm`.
Paths relative to that root are `base/target/release/astral-explorers`
and `trial/target/release/astral-explorers`. Check these against
[identity.csv](identity.csv) and use the same `source/content` and
`source/native`. The library paths are the `astral_explorers=` lines
of the respective `desktop.args`. Keep the entire root, including
`tool`, `raw`, `train.profdata`, `replay` and `series`. The executables
are regular Cargo artifacts. Neither has been launched or packaged
by this experiment.

## Reproduce from the repository root

Use Python 3.11+, GNU timeout, Bash, the matching compiler and Xcode,
and cached dependencies. Set `old` to the retained pilot root. Its tool,
binaries, game libraries, parts and baseline rows are read-only inputs.
Use a new private `x` path. Each Cargo build is single-job,
nonincremental and offline. Check the actual hashes for this study
before using these binaries elsewhere. A fresh build may differ in
binary layout, host paths and concurrent profile counts.

```sh
set -eu
d=benchmarks/encounters/profile-confirm
pilot=benchmarks/encounters/profile-crash
old=/private/tmp/astral-23-profile-crash-04ffed92-99b/target/pgo
x=target/confirm-new
mkdir "$x"
bash "$d/tools.sh" "$x" "$old"
bash "$d/build.sh" "$x" train
bash "$d/ir.sh" "$x" train
bash "$pilot/train.sh" "$x"
for arm in trial base; do
    bash "$d/build.sh" "$x" "$arm"
    bash "$d/ir.sh" "$x" "$arm"
    ln -s "$old/$arm" "$x/$arm-small"
    ln -s "$arm" "$x/$arm-saturn"
done
python3 -B "$pilot/coverage.py" "$x" > "$x/coverage.txt"
bash "$d/check.sh" "$x" > "$x/check.log" 2>&1
python3 -B "$d/replay.py" "$x" > "$x/replay.log" 2>&1
```

Require an exclusive CPU window and inspect live idle share and
competing jobs before dispatch. Never repeat a partial block.

```sh
mkdir "$x/series"
top -l 3 -s 1 -o cpu -n 14 -stats pid,command,cpu > "$x/series/preflight.log"
tail -50 "$x/series/preflight.log"
# Only after clean preflight and at the granted start
bash "$d/time.sh" "$x" 270
# After release
python3 -B "$d/plan.py" pack "$x"
python3 -B "$d/plan.py" read "$x/series/raw.zip" "$x/series/summary"
python3 -B "$d/evidence.py" "$x"
```

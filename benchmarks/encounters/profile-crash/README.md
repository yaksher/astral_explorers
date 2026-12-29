# Compiler profile pilot for two Saturn Vs

**23-profile-crash** · Offline, headless build experiment on
`04ffed92d58354c07bd4daaa8f0612dd26bc92c1`, models 453/454. The game
sources, examples, content, build script and Cargo inputs match the
signed `e7f8db9b` strike source. No physics, default build, packaging
or toolchain settings changed.

## Decision

**Keep stock.** Both primary paired estimates warrant a separate
confirmation study. Six blocks cannot establish the tail or rule out
a stress regression. The lower end of the exploratory 500 m/s p95
interval is below 10%. The slow tank case changes sign with run order.
No compiler flag, profile or build recommendation is being adopted.

| 60 Hz workload | Total ms, stock → PGO | p95 ms | Paired p95 saved, exploratory 95% interval | Stock first / PGO first | p99 ms | Peak ms | >16.67 / >33.33 ms per arm |
|---|---:|---:|---:|---:|---:|---:|---:|
| Parked 500 m/s | 446.25 → 396.07 | 6.745 → 6.022 | 10.69% [8.82, 11.27] | 11.13% / 10.43% | 15.377 → 13.738 | 23.017 → 20.772 | 6 / 0 |
| Parked 250 m/s | 240.21 → 210.15 | 3.425 → 2.977 | 14.56% [11.59, 18.13] | 15.99% / 13.13% | 6.963 → 6.070 | 7.348 → 6.774 | 0 / 0 |
| Fly, pitch at tick 120 | 418.25 → 368.50 | 1.244 → 1.080 | 13.49% [12.31, 14.38] | 13.13% / 13.85% | 2.071 → 1.819 | 9.671 → 8.899 | 0 / 0 |

At 500 the slowest step was tick 32 in every run. It still missed
16.67 ms every time. Tick 33 was the p99 step. Worst observations
across the six blocks were 23.107 → 21.100 ms. At 250, tick 0
was always worst (maximum 7.445 → 7.214 ms), tick 45 the p99.
Medians for 101 and 102 were 3.924 → 3.455 and 3.679 → 3.175 ms.
Fly tick 760 fell from 9.664 to 8.128 ms. Tick 633 was slowest in
one stock and all six PGO runs (absolute worst 10.022 → 9.040 ms).
Pooling the 1,086 calls per arm at 500 gives 6.795 → 6.163 ms p95,
a smaller 9.31% change. Pooled calls are correlated within runs.

None of the 16 supplemental median paired p99 estimates regressed
more than 5%. The weakest, tank-slow, worsened 1.03% at roughly
15 μs. Its three-pair order splits were +6.91% and −11.88% savings,
with the full six-pair interval [−12.80%, +12.56%]. Its total and
the ground-slow total also changed sign by order. The oblique peak
improved only 2.05% (39.506 → 38.695 ms), with 18 calls over 16.67 ms
and six over 33.33 ms in each arm. Ridge peak savings were 2.30%
(15.368 → 14.979 ms). Every other supplemental case stayed below
both deadlines. With only 3–5 calls in each short case, nearest-rank
p95 and p99 are both its maximum.

### Measurement and limits

[Live preflight](preflight.txt) on 2026-12-29 at 08:02:20–23 UTC
showed 89.82% and 89.17% idle after the initial sample and no competing
project jobs. Background desktop processes remained active. The exclusive
pilot ran at 08:02:31–49 UTC. The [schedule](../strike/spin/run.py) uses
seed 230457, fresh processes, four physics workers, no tracing, and one
unscored full warmup per binary and input. Each block shuffled four
inputs and ran adjacent pairs balanced 3+3 per input. Saturn cases were
`parked 500 181`, `parked 250 181` and `fly 120 1200`. The fourth input
ran the same ordered list of 16 short cases in one process. The measured
cost is elapsed simulation step time, excluding process launch,
presentation and setup. Both series use the stock natural clock and
unchanged event order. Every plain row matched its nonclock reference.

All 8 warmups and 48 scored launches completed. The shell then stopped
on a string comparison of the space-padded macOS `wc -l` output with
`56`. Verified 56 logs and all data rows and ran the post-identity
check separately at 08:02:53–54 UTC. All binary and library hashes
matched. [pilot.sh](pilot.sh) now compares that count numerically.
No retry, dropped block or replacement.

Times above are medians of the six per-process statistics, misses
are counts across the six scored blocks. Savings use the median of
paired percentages, positive for faster. The [reducer](../strike/spin/reduce.py)
uses nearest ranks and 10,000 paired block bootstrap draws, seed
230451. Intervals describe a small pilot. A decision needs fresh
order-balanced blocks, at least 30 pairs and 10,000 warm frames per
core workload under [validation](../../../design/validation.md), plus
a separate unmodified desktop confirmation and coverage of stress tails.
At 181 steps per parked run even 30 blocks fall short of 10,000.

* [Every case and worst tick](summary.csv), [order splits and intervals](effects.csv),
  [deadlines and fixed steps](deadlines.csv), [pooled calls](pooled.csv),
  [every block including warmups](blocks.csv).
* [Raw clocks, order and reference rows](raw.zip) and
  [training inputs, profile, compiler arguments, diagnostics, IR extracts and control hashes](proof.zip).
  [archive.py](archive.py) replaces the user home directory in compiler arguments with
  `$HOME`. The identity hashes use the original arguments.
  Re-merging the two archived inputs with the matching tool reproduced
  the exact profile and counts. Run `python3 -B benchmarks/encounters/profile-crash/verify.py`
  from the root to check all 1,256 control hashes against frozen references,
  recheck the profile and regenerate the tables offline.

## Builds and training

All three builds used **one common test export** created by
[fixture.py](../high-speed/work/fixture.py). It exposes two test scene
constructors and the test reach helper, then generates the small and
ground case driver from the Saturn digest. The actual Saturn driver
is unchanged. Thus even the baseline is a release of this fixture
export. A positive screen would require independent confirmation with
unmodified game and desktop builds.

* Same 1,332-file source manifest, SHA-256
  `b7bba59d158893f2ac5a4d62a4cf2ab6a25b583160363052c1943e8aaec8c30a`.
  14-core Apple M3 Max, macOS 27.2.1 arm64, stable rustc 1.101.0, LLVM 23.1.8. Separate fresh
  Cargo targets, one job, frozen offline release, default features
  disabled, optimization 3, one codegen unit and ThinLTO. Compare
  [identities](identity.csv) and [wrapper](wrap.sh). The arguments match
  after normalizing each target directory and removing only the explicit
  profile switches. No precision, fast math, target CPU or scheduling edits.
* On a tiny program Xcode and Homebrew LLVM 21 rejected the version 11
  raw profile (they expected 10). [tools.sh](tools.sh) verifies the
  official arm64 archive against the installed Rust manifest and extracts
  only matching tools and their library inside the experiment. A probe
  instrumenting only the library produced a front-end profile, which
  rustc rejected for IR use. Instrumenting both training library and
  harness fixed this. [probe.sh](probe.sh) verifies the IR entry count
  of 16,384, the same output and branch counts of 16,368 and 16.
* Exactly one training run per speed, in order, with four physics workers,
  `parked 350 181` then `parked 450 181`. Both crashed, reaching
  3.031376356 and 3.023730017 simulation seconds. Discard driver clocks.
  The wrapper instruments only the game library and its Saturn training
  executable. Merge only the two explicit raw inputs into one profile,
  SHA-256 `c35995b5f78fe382f63ebbb858fe9cf5e35e9795b6d68bfb85f601ef73a630a4`.
  No holdout, warmup or replay entered the profile.
* Only the trial **game library** consumes this profile. Neither scored
  executable contains instrumentation counters. The 3,071 merged records
  include 2,933 matches by full name and CFG hash to 3,990 library
  definitions. The 1,057 missing-function warnings account exactly for
  the other definitions, all absent from the profile and all reporting
  zero counts discarded. No mismatched hash or discarded nonzero count.
  The existing `fetch_update` deprecation appears in all builds.
* [coverage.py](coverage.py) verifies 2,827 entry annotations (865
  positive) in the actual library bitcode supplied to ThinLTO, versus
  none in stock. Entry counts for `Debris::step_piece`, `Sweep::measure`
  and `Hull::solve_from` are 173,653, 986,986 and 432,990. These are compiler
  counts from training. They do not measure independent simulation calls.
  The Saturn executable grew from 56,733,024 to 56,998,496 bytes and
  the supplemental driver from 56,800,864 to 57,068,688 bytes.

## Correctness before timing

Both releases at each of 1, 2, 4 and 5 workers matched 1,633 rows each
against [integrated strike](../strike/combined/) and the primary
[Saturn histories](../high-speed/work/ticks.csv). This includes per-tick
state digests, epochs reached, stops, impacts, debris, terrain edits,
and work fields with clocks excluded in independent plain executions.
All 71 supplemental rows were unlimited. [replay.sh](replay.sh) links
the same game libraries to the existing ground and mission replay code.
Each run matched all 147 ground checkpoints including restore versus
continuous motion, all five committed mission tapes byte for byte and
the complete [contact log](../../mission/contacts.txt). The guided run
landed on the Moon in 123,469 ticks at 0.349581 m/s with 8.54% fuel
remaining. The five 60 Hz playbacks also restored and checked 32
phase transitions per run. These are correctness runs only.

## Reproduction

Use the repository root on the matching arm64 host with the locked
dependencies cached, Python 3.11+, Bash and GNU timeout. Supply a fresh
private path. The tool step can use a cached pinned `llvm-tools.tar.xz`
in that directory. Otherwise it downloads only that archive.

```sh
set -eu
d=benchmarks/encounters/profile-crash
s=benchmarks/encounters/strike/spin
x=target/pgo-repro
mkdir "$x"
bash "$d/tools.sh" "$x"
bash "$d/probe.sh" "$x"
bash "$d/build.sh" "$x" train
bash "$d/train.sh" "$x"
bash "$d/ir.sh" "$x" train
for a in trial base; do
    bash "$d/build.sh" "$x" "$a"
    bash "$d/ir.sh" "$x" "$a"
done
python3 -B "$d/coverage.py" "$x" > "$x/coverage.txt"
bash "$d/check.sh" "$x" > "$x/check.log"
bash "$d/replay.sh" "$x" > "$x/replay.log" 2>&1
```

Only in an exclusive timing window after the checks pass, inspect the
live preflight for competing jobs and high idle share. Abort on conflict.
Keep the complete order and both identity checks.

```sh
mkdir "$x/pilot"
top -l 3 -s 1 -o cpu -n 14 -stats pid,command,cpu > "$x/pilot/preflight.log"
tail -50 "$x/pilot/preflight.log"
# After reviewing idle CPU and confirming the host is clear
bash "$d/pilot.sh" "$x"
# Release the host before reducing
python3 -B "$s/reduce.py" pack "$x" pilot 6
python3 -B "$s/reduce.py" read "$x/pilot/raw.zip" 6 "$x/pilot/summary"
python3 -B "$d/archive.py" "$x"
```

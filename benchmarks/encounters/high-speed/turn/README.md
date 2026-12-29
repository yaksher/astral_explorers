# 23-fast-turn · Why the ground solver keeps stepping

**Keep the existing solver.** A conservative test saved a ground query on
many spinning fragments. It barely changed either Saturn V crash. The
oblique lunar strike improved, but still needed three of four calls over
33.33 ms. An independent check found **no** opportunity to take longer
steps with the existing analytic symmetric-top solution on these lunar
fragments. This directory contains a disposable experiment only.

## Where the visits came from

[Accepted movement counts](reports/accepted.csv) on `2866491c` (ground
fixtures on `4d371a11`) distinguish the turn limit from a terrain search
retry. For each advance, [the observer](prepare.py) saves the epoch
requested by the caller, the epoch returned by
[`Sweep::limit`](../../../../src/ground.rs), and the epoch the body actually
reached. It charges a turn only when 0.01 / angular speed beat the other
caps **and** the requested duration, and the body reached that limit. For
example, the oblique peak of 9,181.9 rad/s allows just 1.089 µs.

| Case | Accepted movements | Median duration µs | Turn limited | Of those, loose debris | Of those turns, both endpoint gaps >1 cm | First / repeated retries |
|---|---:|---:|---:|---:|---:|---:|
| Parked 500 | 159,299 | 267.27 | 74,439 | 61,188 | 72,599 | 31 / 21 |
| 500 tick 32 | 3,251 | 103.20 | 364 | 308 | 360 | 2 / 0 |
| 500 tick 33 | 2,948 | 136.00 | 539 | 485 | 539 | 0 / 0 |
| Parked 250 | 85,366 | 445.27 | 40,865 | 40,132 | 40,007 | 22 / 14 |
| Fly | 50,417 | 1,041.67 | 8,758 | 8,755 | 8,407 | 46 / 41 |
| Normal | 3,727 | 21.68 | 3,248 | 2,284 | 3,243 | 0 / 0 |
| Oblique | 46,983 | 1.79 | 46,501 | 13,859 | 46,491 | 0 / 0 |
| Ridge | 20,087 | 2.59 | 19,789 | 15,192 | 19,785 | 0 / 0 |

The surviving pilot body accounted for 32,642 of the oblique turns.
The final two oblique calls alone made 34,469 accepted turns without
a single interior search evaluation. At 500 m/s ticks 32 and 33,
2,873 and 2,408 movements just reached the caller's requested epoch.
Only 11% and 18% were cut by angular speed. Those ticks recorded 415 and
134 ground boundaries plus 626 and 566 interior search evaluations.
This explains why the turn cap predicts work much better on the oblique
strike than on the two most expensive Saturn V ticks.

Each row in the [private journal](stamp.rs) belongs to a body. Durations
on different bodies overlap. The observer resets at each motion proposal,
retains the final evaluation if a structural response shortens it and
records at arrival before the contact update. Trial clones carry their
own logs. A discarded prediction cannot increment accepted counts.
The export covers bodies present at publication. Slots are local to a
tick. All observations use natural advance boundaries. In the CSV,
`near` means the endpoint query ran,
`shorter` means arrival before the sweep limit, `interior` counts the
gap callback of the front-to-back search and `retry` and `repeated`
are the two explicit contact recheck branches. SI epochs and durations
include tiny remainders from floating point. `max_omega` is sampled at
the near-ground cap. Endpoint gaps alone cannot rule out an interior hit.

## What the experiment changes

[free.patch](free.patch) keeps the same angular, translational, gear and
attachment limits. Moving a boundary can reorder a fracture or lose a
fold, as [the previous rotation trial](../../../../tracker/15.md#rapid-rotation-during-collapse)
found. The candidate retains just the previous centre distance to the
translated solid sphere and its exact body, epoch, position and immutable
terrain snapshot for the next iteration of the same advance. Pilot
contact and wear paths discard it. Debris needs an unablated measured
bed with a positive gap above the skin and more time left to simulate.
A changed terrain pointer (including substrate selection) or pose
origin invalidates it. No hull, radius, orientation, contact force or
site is carried forward.

For an eligible start take the smaller of the solid centre gap and
visible radial height, subtract the **current** enclosing hull radius
and a 10 µm numerical margin. This uses the reverse triangle inequality
against the translated sphere and accounts for an earlier water entry.
Measure the true end gap. Both must exceed the original 0.18 mm skin.
Use the same [search envelope](../../../../src/ground/trace.rs) as stock
for endpoints outside the skin. At fraction u each site stays above
its clearance chord minus `e u (1 − u)`, where
`e = dt (2 rate + 0.5 dt curvature)`. If e is no larger than the lower
of these two endpoint gaps, the entire interval clears. Only then omit
the full start query. This stricter sufficient condition also implies
the original search's immediate clear branch. Otherwise run the original
checks, with the end measured first. Building and radial searches,
structure, contact response, edits and event arbitration still run.
The cost includes terrain handle clones, validation, extra radial
samples, duplicate bounds on fallback and all failed attempts.

An untimed audit recomputed each omitted start with the stock gap
function and asserted it was at least the proposed lower bound.
It counted all attempts, **including rejected predictions**, in
`audit_all_attempts`. There were 76,175 such queries in parked 500,
34,147 in parked 250, 9,901 in fly, 132 in normal, 45,020 in oblique
and 18,485 in ridge. All assertions held. This is empirical coverage
of the existing hull and envelope assumptions on these inputs.
It does not establish a universal roundoff bound or qualify the patch.

### Could a free fragment turn farther?

The separate [eligibility observer](spin.py) starts from stock. It
requires a singleton, no thrust or air during the sweep, exactly zero
torque, and [the actual inertia check](../../../../src/inertia.rs) used by
[`FreeSpin::new`](../../../../src/rotation.rs). All 2,284 normal, 46,481
oblique and 19,772 ridge singleton turns passed the first three filters.
**Zero** had both equal transverse diagonal moments and a zero
off-diagonal tensor. See [eligibility.csv](reports/eligibility.csv).
Even this upper bound, before excluding loaded, transitioning or damaged
states, is empty. The observer matched all 12 native tick hashes.
No turn was lengthened, tensor rounded or orbital integration changed.

## Matched 60 Hz pilot

M3 Max arm64, macOS 27.2.1, rustc 1.101.0 (4fe83d837), frozen offline
release, no default features, one physics worker. The two clean
[executables](reports/builds.csv) both add a ground input mode to
[saturn_crash](../../../../examples/saturn_crash.rs). Only the trial
carries the proposed patch. The original example without that input mode
also reproduced both parked traces and fly. No diagnostic binary supplied
timings. Each run begins from the same fresh state. The 181 parked
calls follow one untimed landing step. Fly uses 1,200 calls and pitches
at 120. Each 8 km/s Moon case uses four ordinary 1× calls, including the
early crash interruption. Reported times sum only the native step or
`Run::tick`, with no forced wait or shortened sampling call.

The exclusive project window ran on 2026-12-29 UTC. Timed calls ran
04:25:34–04:26:20. No competing project builds were observed. The host
was **partly loaded**. PerfPowerServicesSignpostReader used 95% of one
CPU at 04:25:09 and 74.7% / 74.9% at the immediate 04:25:31 / 04:26:29
checks. Total idle CPU was 81.60% / 86.7%. We did not stop the service.
[Drift checks](reports/drift.csv) compare first and last six runs and
each arm when run first or second. For example parked 500 stock moved
from 814.05 to 811.18 ms, a shift larger than the observed difference
between arm medians.

Medians across 12 fresh processes per arm, **stock → trial** in ms.
Worst tick is zero-based. The last column gives median counts above
1/60 and 2/60 s, identical between arms.

| Input | Total | p95 | p99 | Peak | Worst tick | >1 / >2 |
|---|---:|---:|---:|---:|---:|---:|
| Parked 500 | 811.46 → 811.12 | 10.297 → 10.314 | 24.692 → 24.701 | 34.275 → 34.378 | 32 | 3 / 1 |
| Parked 250 | 380.42 → 378.99 | 4.373 → 4.372 | 7.686 → 7.694 | 8.300 → 8.277 | 118 | 0 / 0 |
| Fly | 465.11 → 466.67 | 1.449 → 1.457 | 2.237 → 2.247 | 9.794 → 9.801 | 760 | 0 / 0 |
| Normal | 13.92 → 14.08 | 5.362 → 5.440 | 5.362 → 5.440 | 5.362 → 5.440 | 1 | 0 / 0 |
| Oblique | 166.49 → 154.66 | 61.006 → 57.683 | 61.006 → 57.683 | 61.006 → 57.683 | 3 | 3 / 3 |
| Ridge | 48.17 → 44.01 | 20.866 → 18.856 | 20.866 → 18.856 | 20.866 → 18.856 | 3 | 2 / 0 |

At 500, tick 32 was always worst and tick 33 took 24.692 → 24.701 ms.
Two stock runs and one trial had a fourth call over budget. The largest
single stall was 35.447 → 36.140 ms. One trial fly peak fell at tick 633.
Nearest-rank percentiles are per process. Four-call percentiles both
reduce to the largest call. [Raw costs](reports/series.csv) use block
numbers from the [balanced order](reports/order.csv), six stock-first
and six trial-first for each input. [Per-process records](reports/blocks.csv)
include every peak and threshold count.

[Paired gains and intervals](reports/summary.csv) use the median of
100 × (1 − trial / stock) within blocks, or simple stock minus trial
for counts. Uncertainty is a 95% percentile interval over 5,000 whole-pair
resamples. The median paired p95 gain was −0.11% [−1.04, +0.84] at 500
and +0.12% [−0.62, +1.06] at 250. Oblique and ridge paired total gains
were 6.49% [6.10, 7.42] and 8.41% [8.07, 9.72]. This is a cold-start
pilot. It falls short of the [adoption protocol](../../../../design/validation.md#when-to-adopt-a-faster-path)
of 30 pairs and 10,000 warm frames per core case. The primary p95 gains
also fall well short of 10%. No tail qualification or rollout.

## Correctness and remaining risk

[Two runs per clean arm](reports/traces.csv) agreed byte for byte with
the stock observer and the independent bound audit across all 1,574
published ticks. Compare the trace CSV only. The original example also
prints an elapsed-time summary on stderr, which varies on rerun and
is excluded. Each tick hashes serialized ships and debris, contact
starts and [additional state](../../../../examples/common/crash_trace.rs)
along with the encoded terrain. Work telemetry is checked independently
by removing only `step_ms` from the clock rows and matching every other
field, including reached epochs, debris, hits and edits, across every
pair and repeat. [Final states](reports/final.csv) are a compact index.
The digest checks detect changes on this toolchain. They do not prove
identity of all intermediate iterations.

Sixteen focused tests on the candidate passed, including guided lunar
landing, first contacts inside the response tolerance, clear endpoints
with a crossing between them, edited ground, buildings, excavation,
rocking and rest. All 147 serialized ticks and eight work logs matched
the [original 8 km/s controls](../ground/README.md), including both
Earth cases, slow landing and the swept miss. A second disposable mirror
added only the two test files from `79a9288a`. Both pair tests passed.
All 620 requests across 14 small-craft cases had unchanged step-file
hashes, including head, clear, opposed and preset. These are separate
untimed checks. They preserve known failures. The prior oblique peak
of 130.473 mm on the local ground patch misses the 100 mm aim. The
normal strike reached 210.796 mm against a sampled point on the edited
terrain. The opposed 16 km/s pair exceeded 300 mm. Identical publications
cannot certify depth within unobserved intervals or fix those results.

## Reproduce

Use the source at this experiment's commit and a fresh output directory
on the same host. Use only frozen dependencies. From the repository root
these commands generate independent binaries and records. Keep the build
sequential. The example trace driver uses single-worker physics and
bounds each process externally. The paths below also identify the raw
captures under `/private/tmp/astral-23-fast-turn-4d371a11-08b`.

```sh
set -eu
P=benchmarks/encounters/high-speed/turn
D="$PWD/target/turn"
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER=
export CARGO_TARGET_DIR="$D/build" ASTRAL_PHYSICS_THREADS=1
mkdir -p "$D/baseline"
build_crash_example() {
  cargo build --frozen --offline --release --no-default-features --example saturn_crash
  cp "$CARGO_TARGET_DIR/release/examples/saturn_crash" "$D/$1/saturn_crash"
}
build_crash_example baseline
python3 -B "$P/record.py" "$D/baseline" 500 250 fly
python3 -B "$P/prepare.py" "$D/probe/source" --probe
python3 -B "$P/prepare.py" "$D/stock/source"
python3 -B "$P/prepare.py" "$D/trial/source" --patch "$P/free.patch"
python3 -B "$P/prepare.py" "$D/audit/source" --patch "$P/free.patch" --audit
for arm in probe trial stock audit; do
  (cd "$D/$arm/source" && build_crash_example "$arm")
done
mkdir "$D/probe/all"
ln -s ../saturn_crash "$D/probe/all/saturn_crash"
python3 -B "$P/record.py" "$D/probe/all" 500 250 fly normal oblique ridge
python3 -B "$P/record.py" "$D/audit"
python3 -B "$P/spin.py" "$D/spin/source"
(cd "$D/spin/source" && CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_OPT_LEVEL=0 \
  cargo build --frozen --offline --no-default-features --example saturn_crash)
cp "$CARGO_TARGET_DIR/debug/examples/saturn_crash" "$D/spin/saturn_crash"
python3 -B "$P/record.py" "$D/spin" oblique normal ridge
python3 -B "$P/compare.py" "$D" "$D/check" --blocks 2
```

Use the `plain/` output from [23-fast-ground](../ground/README.md#reproduce).
The isolated small-craft comparison additionally needs the local
`79a9288a` commit. The driver reads the two test sources, original
exporter and SHA table from that commit without switching branches.
It builds single-job test binaries at opt-level 0, with timeouts.

```sh
python3 -B "$P/controls.py" "$D" target/fast-ground/verify1/plain
```

The verification here used the retained sibling
`/private/tmp/astral-23-fast-ground-4d371a11-08b/target/fast-ground/verify1/plain`
and a second identical trial source under `$D/recheck/trial/source` with
`$D/recheck` as the controls root. The full observer used
`$D/probe/all`. Earlier partial captures in `$D/probe` are excluded.

Before timing verify different hashes in `$D/check/builds.csv`, wait
for a separate reserved window and check idle CPU and competing work.
Use `top -l 2 -n 10 -s 1 -stats pid,command,cpu` before and after.
Only the first command below collects timings. Run the analysis outside
the window.

```sh
python3 -B "$P/compare.py" "$D" "$D/clock" --blocks 12 --timing
python3 -B "$P/analyze.py" "$D/reports" --root "$D"
```

To recompute only the paired statistics from the committed raw records
without builds, new timing or access to the worktree captures, use a new
directory and run the following from the repository root.

```sh
P=benchmarks/encounters/high-speed/turn
OUT=target/turn-reduce
mkdir -p "$OUT"
cp "$P/reports/order.csv" "$P/reports/series.csv" "$OUT"
python3 -B "$P/analyze.py" "$OUT"
for table in blocks drift summary; do
  cmp "$OUT/$table.csv" "$P/reports/$table.csv"
done
```

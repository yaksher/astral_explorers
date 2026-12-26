# Replacing one thermal calculation in development

This macOS experiment compares hot replacement of a pure batch with a
clean process restoring a checkpoint. It uses the game's
[heat exchange](../../../src/thermal/exchange.rs) for 512 independent
stores. A source edit changes the fraction of incident power absorbed.
The [host](compare.rs) checks every temperature bit, accepted tick,
generation and 950 K crossing for the first frame and 20 continuation
frames. The test checkpoint has its own little-endian version, HEAT0001.
A frame here is thermal state. There is no renderer, conduction graph,
flight clock or multiplayer session in this test.

## Decision

Keep checkpoint restart in the game. Leave live physics replacement in
this experiment. With [distinct binaries](distinct.csv.gz), the typical
host cleared the [20% p95 target](../../../design/validation.md#t09--replay-transactions-and-live-changes).
Across all 600 edits the gain was 20.27%, with a 95% interval from 16.37%
to 26.19%. The pooled result leaves that target uncertain. A full flight
would also need a safe handover while the simulation advances.

These are wall times on an M3 Max, macOS 27.2.1, Rust 1.95.0, opt-level 1,
panic abort. Times per host are medians of the host percentiles. Paired
changes are medians of the percentage differences, so they can differ
from the ratio of the two time columns. Negative values mean less time.

| Measurement | Clean restart (ms) | Replacement (ms) | Change [95% interval] |
|---|---:|---:|---:|
| Build and signature check, p95 per host | 193.87 | 122.43 | −36.16% [−37.09, −35.06] |
| Edit to correct frame, p50 per host | 279.22 | 206.07 | −26.01% [−26.27, −25.70] |
| Edit to correct frame, p95 per host | 296.48 | 220.10 | −25.76% [−26.69, −24.75] |
| Edit to correct frame, p95 pooled | 353.10 | 281.51 | −20.27% [−26.19, −16.37] |
| Edit to correct frame, p95 per host with [repeated IDs](repeated.csv.gz) | 259.79 | 234.08 | −4.53% [−5.69, −2.01] |

Publication took 0.121 ms at p99 and 0.246 ms at worst over the 600 edits.
The separate 100-edit run matched 2,100 frames with 107 threshold crossings
on the accepted steps. Resident memory grew from 2.23 MiB to 3.09 MiB by
edit 31 and stayed there through edit 100. The loader observed every
valid retired image disappear from dyld. During fault testing, one library
with a thread-local destructor stayed mapped after a successful close.
The disposable probe stopped it before publication.

## Run

Use Rust 1.95.0 with Clippy, rustfmt and the macOS SDK. Run from the
repository root. Use only trusted local sources. The probe process can
reject a bad result or a retained library, but it cannot make arbitrary
native code safe to load.

```sh
set -eu
work="$(mktemp -d)"
sh benchmarks/restart/thermal/check.sh "$work/tool"
"$work/tool/compare" --measure "$work/edits" 100 1517 > "$work/thermal.csv"
```

The output directory must be new. The numeric arguments are the even
edit count and order seed. An optional third number sets the starting
generation. Multiples of 1,250 repeat the same coefficient sequence
with distinct generation IDs. The directory keeps every generated source
and binary so that a rejected build can be inspected. The test programs
are outside the Cargo targets. Release builds link the heat calculation directly.

## Paired measurement

The [collector](collect.py) uses 30 independent processes, each with 20
edits in balanced random order. Both methods evaluate 12,600 frames. A
separate host does 100 successive edits for the residency check. Each host
gets a distinct starting generation on the same coefficient cycle. The
collector checks the contents of all 1,400 binaries after timing and rejects
any duplicate. The `--repeat` diagnostic deliberately reuses IDs across
hosts. On this Mac, the same restart source built in two different directories
produced byte-identical programs. The library files differed because the
linker embedded their absolute install names. That asymmetry could affect
first-use costs. Keep the repeated series separate from the decision.

The [report](report.py) computes nearest-rank times per host and the median
of the paired percentage changes. A second estimate pools all 600 edits per
method before taking p95. This gives every slow edit its full weight even
when several occur within a single busy process. Both 95% intervals use
10,000 resamples of whole paired hosts. The 100-edit memory run is excluded
from both estimates. Publication times include unloading and the dyld check.

To analyse the recordings or collect new ones, run from the checkout root.
The two capture commands compile 2,800 timed programs and libraries in total.
Each process uses a private temporary directory.

```sh
set -eu
src=benchmarks/restart/thermal
python3 -B "$src/test_report.py"
python3 -B "$src/report.py" "$src/distinct.csv.gz"
python3 -B "$src/report.py" "$src/repeated.csv.gz"
work="$(mktemp -d)"
sh "$src/check.sh" "$work/tool"
python3 -B "$src/collect.py" "$work/tool/compare" "$work/distinct.csv.gz"
python3 -B "$src/collect.py" "$work/tool/compare" "$work/repeated.csv.gz" --repeat
python3 -B "$src/report.py" "$work/distinct.csv.gz"
python3 -B "$src/report.py" "$work/repeated.csv.gz"
```

## What a pair measures

The two builds use the same source constant, compiler, optimisation level
and panic mode. The host shuffles a balanced restart-first and swap-first
sequence. Each clock starts before writing the source edit and includes
compilation, linking, ad hoc signing, signature verification and startup.
The first correct time stops after comparison with the direct calculation.
A mismatch on **any** of the next 20 steps invalidates the run.

* For the [restart](worker.rs), the host writes a checkpoint to a new
  child's standard input, decodes its first returned frame and checks
  the continuation.
* The [replacement](module.rs) builds a uniquely named Rust `cdylib` and
  probes it in a disposable process. The resident loader verifies the
  versioned C entry, architecture, field offsets, types, units, sizes,
  alignment, generation and required batch pointer. The host supplies
  disjoint input and output arrays. The candidate runs synchronously,
  with no callbacks, saved pointers or ownership transfer.
* The publication pause includes the exclusive generation check, changing
  code and accepted state together, closing the old library and checking
  its disappearance from dyld. Preparation, including computing the
  candidate frame, happens before the pause. The old generation stays
  active if a worker or callback holds a lease or the tick changed.
  A retained image fails the trial. Resident memory is sampled after
  each pair, outside the timed calls.

The source edit happens at a fixed boundary. This isolates one small
restart from a live change at exactly the same tick. It excludes compilation
of the full game, display warmup, replay to catch a moving authority and
the cost of refreshing dependent flight systems.

## Rejection checks

[Fault injection](checks.rs) compiles nine bad libraries. They cover a
missing symbol, absent batch pointer, changed temperature units, swapped
same-size fields, wrong state version, old generation, a wrong value,
nonfinite output and a library with a live per-thread destructor. That last
case deliberately runs in a child process. The supervisor also tests a
timeout, incorrect shadow answer, active worker, active callback, late
callback and changed tick. After each rejected edit the old state and
the next result must still match. Three retained frame snapshots stay
readable across later publications.

The [Metal checks](../../frame/README.md#live-shader-replacement) cover
shader compilation failure and outstanding GPU submissions separately.
The test above holds CPU snapshots only.

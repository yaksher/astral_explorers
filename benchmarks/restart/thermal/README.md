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

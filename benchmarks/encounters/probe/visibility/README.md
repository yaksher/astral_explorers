# Does a lower-priority fragment see a stop in time?

**23-probe-prepare · preparation only.** The [earlier replay](../cancel/README.md)
had segment counts but no observation of a stop at a loop boundary. This
[protocol](plan.md) tests that missing condition. No Rust compilation,
simulation, capture, live cancellation, timing result or performance claim.
The [later checklist](later.md) remains open, including full scratch equality.

## Reproduce the preparation

From the repository root, using an unused private output name and the original
read-only inputs. These commands only generate text, verify inputs and run
Python checks. The generated overlay alone is intentionally incomplete as a
build tree.

```sh
d=benchmarks/encounters/probe/visibility
o=target/visibility/reproduce
r=/private/tmp/astral-23-probe-ledger-745014cf-267/target/combined/run
mkdir -p target/visibility
python3 -B "$d/generate.py" "$o"
cmp "$o/overlay.json" "$d/overlay.json"
python3 -B "$d/test_visibility.py" "$o" "$r" -v
python3 -B "$d/inventory.py" | cmp - "$d/dependencies.json"
```

The [generator](generate.py) reads Git objects at `cf31ab1f`. The five hooked
modules, Saturn V example and digest helper match `11aca617` byte for byte.
Mission and instrument source elsewhere differs. The generator verifies the
[ledger](../ledger/) injector and requires unique source anchors. See
[output hashes](overlay.json). With the observation statements and wrappers
removed, the tests compare the queue advance, piece loop and floor traversal
against stock, including the serial and Oldest paths. This checks text and
control flow only. The patched closures still execute the original calls to
completion. No stop, time, motion, ownership or restoration change is injected.

Nine Python tests checked those paths, all nine archived input hashes,
the older contested fixture and combined 500/32 batch 1162. Synthetic
observations exercise first and later winners, both tied report orders,
stale generation, tie and terminal handling, a zero-time replan, a suppressed
report retaining its endpoint, missing and partial rows, bias and mode
mismatches. Two entire archived 250 histories were re-encoded **in memory**
with synthetic no-hit markers. The 1,362 probes, including 1,319 pool
batches per history, matched private identities and earned zero. No generated
marker is evidence. Old raw files fail the new schema directly.

## Hooks and schema

One process owns one fleet and runs one case. [Observer additions](visibility.rs)
extend [ledger rows](../ledger/reader.py). Lines are CSV unsigned integers
after a one-letter code. Each ordinary prefix is tick, trial, batch.
Simulation times are exact f64 bits. Diagnostic clocks share a process epoch
in ns plus one, with zero reserved for count mode or a missing optional stamp.
No cross-process clock subtraction.

* `H slot when first token` follows the real stop update under the claim lock.
  Timestamp immediately before a release store. The packed u64 has batch
  in the high 32 bits, one-based publication ordinal in the next 16 and
  the current highest reported slot plus one in the low 16. Reset before
  dispatch after the prior scope joined. Overflow or a foreign batch fails.
  The first report closes claims. Later, higher reports still win.
* `V slot entries zero at token seen` occurs once per claimed Newest job.
  The watch arms only on a Newest claim. Count each actual loop entry and
  zero-time replan continuation. Starting at entry 2, acquire the token
  until the first strictly higher observed slot. Store one-based entry,
  word and timestamp immediately after that load. All three fields are
  zero for no hit. Count mode leaves only the timestamp zero for a hit.
  Actual polls for bias and every role count through the first hit even
  if tied, max(0, (at or entries) − 1). Potential boundaries count all
  additional iterations separately. In the early-hit test the batch makes
  three polls across nine potential boundaries, whether the hit ties or
  earns credit. Even entry to the final segment qualifies. No poll after return, inside
  a shortened trajectory retry or before the first segment. Job-local
  counters live in thread-local storage. No shared per-poll log or timer.
  A fixed 64 MiB vector per participating thread is allocated before job
  entry. Overflow aborts. File output starts after the case.
* Existing `J` brackets the call. `Q joined untouched` follows scope join
  before restoration. `K cleaned` follows the parallel call, after any
  original-slot restoration and before examining the winner or finishing
  the roster. `E` includes the remaining probe work. The sole footer is
  `Z,1,stamp_mode,batches,preceding_row_count` without the usual prefix.
  Zero clocks in count mode cannot establish time ordering or exposure.
  Thread log order is immaterial across workers.

[Reader](observe.py) checks every source, claim, segment count, publication
ordinal, stop, unclaimed prefix and return convention. It compares the
[serial projection](../cancel/cancel.py) after poisoning and restoring
discarded jobs. An observation tied with job begin, report or end earns
zero. A hit relying on a publication removed by a prior discard earns zero.
Stale same-batch values can miss opportunities. No unobserved value earns
credit. The operator never changes a real job.

For each stamped scope retain all claims, starts and the original gaps. Only
the last claim per lane can qualify. Replace eligible job ends by their
observed stamps and keep **every** original report endpoint, even suppressed
ones. Take the reduction in the maximum endpoint, capped by the reduction
in last job end alone. Keep the full join tail, cleanup and return times.
The last-job gap overlaps the tail. Never sum them. The worker sum includes
overlap and is separate. An absent probe adds zero exposure and leaves
whole-step cost unknown. Count and stamp compare selection, common jobs
including speculative overlaps, refinements and published identities.
The [reducer](reduce_visibility.py) always leaves review pending.

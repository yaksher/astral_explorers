# 20-probe-restore · Newest floor restoration

**Offline preparation only. The Rust fragments are uncompiled. Live equivalence
is unresolved.** No game or worker was run. No production or observer change,
cancellation, timing result or scheduling recommendation follows.

This is the independent state check required by the [frozen protocol](../visibility/plan.md)
and [future checks](../visibility/later.md#independent-untimed-restoration-check).
Its expected winner and traversal have no dependency on visibility rows.
The scratch test is separate from every measurement arm.

## Reproduce

Run from the repository root with Python 3.10+ and local Git objects. Use a
new alphanumeric output name per generation. The script never applies output.

```sh
q=benchmarks/encounters/probe/restore
python3 -B "$q/check.py"
python3 -B "$q/generate.py" review1
python3 -B "$q/generate.py" review2
diff -qr target/restore/review1 target/restore/review2
shasum -a 256 target/restore/review1/pins.txt
```

The 11 static and symbolic test groups passed. The two final exports
`target/restore/{final,rechecked}` in
`/private/tmp/astral-20-probe-restore-4078fbfc-155` were byte-identical, 58 files,
170,417 logical bytes each. SHA-256 of `pins.txt` was
`750ab1202ac50337a559a63e46e4639198bdf0f403ac12839f07ba82ba2cafa1`.
Earlier `first` and `repeat` are retained. Those two incorrectly labeled
`first_push` as an ordinary obligation. Both `first_push` and `stage_balance`
are test-only, leaving 26 ordinary [Workspace](../../../../src/intercraft.rs#L1890)
fields out of 28 declarations. The test checks both names and counts.

[Schema](schema.py) reads commit `4078fbfcd03e6b4f4e0fced4ee103f73a124cc91`
directly, independent of checkout contents. It requires src tree
`555781314adf91e255c6d3046e7fbaf99765d6ff` and protocol SHA-256
`31f3925a71636216f538e054e9ced043fb52ef585266c67d8503b6423e5c6831`.
[Generation](generate.py) additionally checks the ordered names and texts of
all 451 Rust inputs, including changes that leave declarations unchanged,
and compares the inventory to [fields.tsv](fields.tsv). A changed base needs
a fresh review. This source-specific declaration reader uses explicit links
for ambiguous imports and the `system!` expansion for Body. It found no
unresolved type names on this graph. Rust name resolution, conditional build
behavior and the exact emitted patterns still need compiler verification.

`inputs.sha256` identifies the entire original source set. Future authorized
integration must verify an untouched private copy against it and the tree
before applying any other instrumentation. In that copy only, create
`new/src/restore.rs` at `src/restore.rs` and append each `append/src/...`
fragment to the corresponding existing file, once. Verify fragment hashes
against `pins.txt` after its four header lines. The output provides helpers
and open obligations. It contains no installed hooks or top-level runner.

## State and identity

* Starting at [Debris](../../../../src/debris.rs#L85), the inventory covers
  23 root fields and recursively 110 structs, 25 enums with 134 variants,
  and three array aliases (`V`, `Zones`, `Row`). The 732 named or positional
  fields include variant payloads and exclude aliases. Generated implementations
  destructure both values by field in their defining modules. Every variant
  has its own match arm. The array aliases use the element visitor.
* The 16 `!` fields are serializer skips. They include delayed earthworks
  (both crater and trough), four attitude targets, sample and incident fields
  collectively, two contact-point fields, the shape latch, both pressure
  factors, four airframe/fin/panel hints and two catalog flags. The traversal
  also includes free coast and parked motion, meteor state, released feed,
  hull stamps, gear, thermal stores, structural impulses and damage,
  crush state, recovery and event history. The immutable static catalog
  reference must have the same identity and equal contents. All Arc payloads,
  including thermal networks, airframe geometry, wake cones and engine curves,
  are visited even if shared.
* [Exact](exact.rs) compares float bits (including signed zero and NaN payload),
  option/result tags, ordered members, lengths and values. It reports the
  path of a mismatch, with visit and leaf counts on completion. Never use
  serialization, a hash, Debug text or allocation bytes for equality.
  The two sides have separate identity tables. Corresponding strong and weak
  references must produce the same first-visit ordinals. This tests the
  [pressure key](../../../../src/transient.rs) owner relation within each
  graph, even for equal-valued arrays. A live weak target without a visited
  owner fails. The check rejects shared latches, structural stack storage
  and prepared trees across replays.
* When the world is quiescent, keep the original alive and use **one** fresh
  [shape pool](shape.rs) and [factor pool](owners.rs) per fork across both
  original-world and private-trial copies. Visit each copied root once.
  Detach each fragment hull and structure with `isolate_roster`, reusing
  the pools for every other owning root. Preserve same-fork aliases, cached
  rows, fuel, factors and weak associations, including stale keys. Drop
  both pools before checking or stepping. Compare the actual latch with
  `OnceLock::get` without warming it. Exclude concurrent initialization,
  expired-to-live changes, owner deletion or address reuse while copying.
  The pools alone cannot establish that all roots have been visited.

## Required live checks, still open

1. At each [fleet gate](../../../../src/intercraft.rs) before
   [probe_floor](../../../../src/debris.rs#L1600), require an active parallel
   Newest floor call with original companions, no docks, equal original and
   trial debris counts and pilot/companion arrival at the requested target
   strictly after start. Snapshot the real source and trial, current external
   Workspace, private companion offset, participant mask, ordered pairs,
   original order, terrain and requested times. Fork two isolated replays.
   Check input equality across all three and that untouched trial debris
   starts at original values. Reject any missing scope or unverified clone.
2. On one fork use [reference_floor](serial.rs). Visit high slots first,
   using `1 + world.companions.len() + slot` for participation, even if the
   private quiet suffix is shorter. Run the stock piece function once per
   visited slot with trial terrain and only paired limits. First interruption
   wins. Paired onset above start returns `Err(piece.time - start)`, otherwise
   `Ok(Some(piece.time))` is absolute. Success is `Ok(None)`. Read no queue,
   marker or winner data for this expectation.
3. The ordinary call runs unchanged. In a separate scratch branch reproduce
   each real claim from its original input. For the first eligible observed
   higher report in the same generation, compare the complete ordinary prefix
   and the boundary at entry to that additional [loop](../../../../src/debris.rs#L1080)
   iteration, including zero-time re-entry. Also compare local arc, open
   releases, contact limit and pending scratch. Mark the partial slot invalid
   for all reads regardless of its clock. No stop from a partial job.
   Preserve all original reports, including suppressed ones. Complete the
   remaining claims, join, then restore **every** lower claimed slot from
   its source. Include completed speculation, hidden stops and unpaired work.
   Compare untouched low slots and required high slots as well. Reject late,
   stale or missing reports and reads of poison. The scratch replay and
   prefix hooks are not implemented here.
4. At [join and restore](../../../../src/debris_parallel.rs#L96), before any
   refinement or publication, run `check_floor_pair` on all three pairings.
   Check the observed winner, typed result, mask and both complete rosters.
   Collect the full-success pre-finish snapshot before any call to
   `finish_pieces`. For success only, compare again after ordinary finish
   on each branch, including dock sync and gathered releases. The references
   deliberately return before finish. Never call finish on an interrupted
   trial. Require the envelope gate below at every comparison.
5. On the corresponding ground rejection use [reference_refine](refine.rs)
   and a future independent consumer of `RestoreReads`. Reconstruct retry
   from start plus duration, check progress and the original FLEX interval.
   Record each pair side in order, including skipped pilots. For every
   debris read compare original slot, actual translated private index,
   full source and trial values and onset bits. Even restored slots must be
   checked. The first exact numerical onset match selects the source.
   Compare every clone, requested epoch, post-step piece, onset, branch
   and final duration for up to 12 tries using world terrain. Reject extra
   or missing reads, an altered return, or any later trial mismatch. The
   helper targets the floor rejection path only. Check other sweeps and
   refinement entries separately without reusing stale floor results.
6. Count expected and visited scopes, slots, prefixes, reports, outcomes,
   aliases, fields and refinement reads. Require a one-to-one match through
   every intermediate trial and both public tick boundaries. Include complete
   probes, competing interruptions, serial, Oldest and solo controls. Keep the
   frozen parked 500 and 250 and fly 120 cases distinct. Check every off
   state and nonclock work row under the original protocol. A missing check
   blocks review even if the observer's ledger looks identical.

**Envelope gate remains blocked.** Generated `envelope.tsv` lists all 60
Flight declarations. Only time and roster have full value visitors, with
companion count alone checked for the third. `obligations.tsv` names 55
additional direct declarations to audit, including the two test-only fields.
[Workspace clone](../../../../src/intercraft.rs#L1953) copies clearance and
clears starts. It cannot preserve nested trials, spare bodies, local buffers,
pressure factors, pair data, fold scratch or the active external workspace.
The [quiet companion identity](../../../../src/companion.rs), recursive terrain
journals, substrate and hash grids, manifold warm starts, sleeping links,
unpublished releases and all other open fields still need complete copying,
alias isolation and comparison. COW strong counts, unvisited external owners,
thread-local scratch, static inputs and side effects outside these graphs
are unverified. No whole-world success flag is emitted.

[Tests](check.py) use [symbolic values](scenarios.py), independent of live
outputs. They reject added fields and unrelated source changes, every removed
skip comparison, miswired fields, reordered slots, missing restores, changed
transients, wrong equal-value owners, shared latches, invalid partial results,
late or missing reports, wrong absolute/duration conventions, missing reads
and bad remaps. They include success, paired, unpaired and old-onset outcomes,
a restored-slot read, no selection, progress limits and the 12-pass bound.
These cases exercise the check design only. They do not test actual Rust
execution, lock visibility, prefix snapshots, post-finish publication or a
live queue.

# Checks requiring a separate decision

**None of these builds, live checks or recordings has run for this observer.**
This checklist is a prerequisite for interpreting a future reduction. Any
unknown or skipped check leaves review blocked.

## Space and build feasibility

* [Dependency inventory](dependencies.json) pins the read-only profile-lunar
  base, five direct dependencies and the available library files in the
  referenced dependency directories. The ordinary [profile-lunar example](../../profile-lunar/identity.csv)
  there has SHA-256 `0effed0f6ba80f2bbb35d711adf19cab1bf49b319829da95c278efccdc8b1716`.
  The different [pool control](../../pool-small/identity.json) at
  `/private/tmp/astral-23-lunar-check-04ffed92-7a4/target/lunar-check/build/release/examples/saturn_crash`
  hashes to `cba058522acc96dd1d19233b260d01d4274fb8ea30bd8c9954ea5621ce9eb5b0`.
  Do not interchange either binary's evidence. Use the former for prospective
  off checks after verifying its original provenance. Recheck source and all
  inputs before and after use. Confirm the toolchain, target and sysroot
  independently. The inventory hashes files, without loading code.
* A possible single-crate build would start from a fresh private copy of
  `src` and the fixture. Keep the original library module root, add
  `extern crate self as astral_explorers`, import the private example as a
  path module and expose only its entry function to the root. Forward main
  to it. Verify the nested trace helper still resolves. Overlay the generated
  files only in that private copy. Verify the retained read-only content tree
  for compile-time includes and catalog loading. No terrain substitution.
  All 451 source, 76 example and 486 content files (69 terrain) plus Cargo
  manifests and build script in the retained source matched the Git blobs.
* Treat `saturn_crash.args` as data. Construct fresh arguments for a single
  optimized bin with the direct externs and dependency search paths pinned
  above. Omit the old game rlib, Cargo output paths, host/audio objects and
  PGO flags. Check whether ThinLTO is required for linker-plugin bitcode.
  Keep the original target, features and optimization semantics or stop and
  document any change. No incremental, debug data, saved temporaries or
  intermediate game rlib. Keep cwd, output, dep-info, TMPDIR, OUT_DIR,
  CARGO_MANIFEST_DIR, linker scratch and caches private. Never write into a
  dependency tree. Module paths, linking and exact numerical parity remain
  untested. Do not claim identity from matching dependency names.
* **Disk.** A private source copy is roughly 10 MiB. Read-only content avoids
  copying 236,227,820 bytes. The retained example occupies 56,859,504 bytes.
  Allow roughly 60 MiB per retained executable for planning only. Count and
  stamp could share one executable. Census and scratch checks may each need
  another. Compiler, LTO and linker peak scratch are unknown, potentially
  several times the final binary. Require a new space assessment, bounded
  private temporary storage and at least 1 GiB free throughout. The roughly
  300 MiB above reserve during preparation is insufficient assurance.
* **Capture storage.** Main's prior in-memory check reported 110,226,261 raw
  bytes across nine historical files, 11,955,798 after zlib level 6 and
  17,850,245 bytes for the largest raw file. At those job counts, budgeting
  191 bytes per V, 21 per H extension, 107 per Q extension plus K and 86 per
  footer adds up to about 49.2 MB per nine files. Across count and stamp,
  allow about 319 MB raw total at these counts. This projection assumes
  unchanged ordinary row widths and counts. No measured compression ratio for
  new markers. Allow a separate few MiB for controls, census and provenance.
  A later writer could send buffered rows to RAM after simulation, wait for
  process exit, then compress each file, hash both forms and verify exact
  decompression before admitting it. No compression during observations.
  The present generator uses a create-new file. RAM storage, transport and a
  verified decoding adapter for the reader require separate work.
* **Memory.** Five 64 MiB TLS reservations allow 320 MiB virtual buffer
  capacity (four workers and caller). At historical counts the largest
  combined payload in u64 buffers projects to about 27 MB before allocator
  overhead. Leave headroom for application state, a roughly 30 MB text export,
  post-exit compression and decode copies, Python row objects, OS paging and
  the independent scratch clones. Scratch and compiler memory peaks are
  unknown. Keep the separate untimed scratch check streaming comparisons and
  retaining only compact mismatches and coverage, with no full state dump.

## Independent untimed restoration check

1. In a separate, privately instrumented copy fork the complete original
   world and private trial immediately before each parallel fleet floor call.
   Verify copies field by field and isolate shared mutable caches. Capture
   participant masks, companion offsets, terrain, start, requested target and
   original order before the first job. Keep the real run unchanged.
2. Independently walk original slots from highest to lowest on private copies,
   executing the stock piece call once at the same target and paired limit.
   Do not consult worker markers, winner or restore range. Stop at the first
   piece strictly before target. Return the paired ground rejection duration
   if its onset exceeds start, otherwise the absolute earlier time. On full
   completion compare all jobs before and after normal finish processing.
3. In a separate scratch copy reproduce each observed prefix, including
   zero-time re-entry, up to its first marked additional iteration. Check
   the input, prefix and boundary against the corresponding ordinary call.
   Mark it invalid for readers regardless of its partial time. It must
   never enter the stop reduction. Finish all other claims. Join before
   restoring every claimed lower slot from the original. Include hidden
   interruptions and complete speculative jobs. Check untouched slots too.
   No exception for lower jobs with no paired onset.
4. Compare all three complete rosters before any downstream reader and the
   rest of the private fleet, including unpublished releases and scratch.
   Use an exhaustive field visitor with compile errors on added fields,
   exact float bits, enum variants, list order and shared state checks.
   Include both earthwork variants, attitude targets, samples, incident
   loads, hull geometry and contact caches, warm starts, support links,
   airframe hints, feed, thermal, crush and structural history. Serialization
   alone omits fields in [debris](../../../../src/debris.rs#L108),
   [rotation](../../../../src/rotation.rs#L254), [contact](../../../../src/contact.rs#L398)
   and [airframe](../../../../src/airframe.rs#L40). A digest or Debug string
   alone cannot prove equality. Poison, unknown fields, alias effects,
   incomplete comparisons or differing values fail.
5. For every refinement compare actual pair traversal and each translated
   source/private body, onset read, selected source, follow-up clone,
   step result, retry limit and return against the independent reference.
   Check all intermediate trials and both public tick boundaries. Include
   competing reports, complete probes, serial, Oldest and solo controls.
   Log expected and visited counts per scope, require no skipped reads or
   partial markers and demonstrate detection of a deliberately missed
   restore and a changed transient field. Never infer this from ledger rows.

## Collection and decision

* After explicit clearance, follow the [frozen plan](plan.md). Keep one
  process per case and repetition. Compare separate off state and work runs.
  For census use the no-worker-hook [ledger census](../ledger/inject.py) and
  merge its paired state/work outputs. Do not count the separate state run as
  a second census sample. Observer modes use `VIS_MODE=count` or `stamp`,
  `PROBE_ROWS` fresh, four workers and ordinary work output with appended
  digest. No --trace for that combined output. Exclude step_ms throughout.
  Record distinct process identities, binary hashes, invocations, role and
  exit codes. Check no other timing workload overlaps. Assess changes in
  counts, never compare elapsed times between observer modes.
* [Reducer](reduce_visibility.py) expects a directory with `inputs.json`
  containing `revision`, `threads`, SHA-256 strings `plan` and `overlay`,
  `binary` hashes keyed off/census/observer and `files` hashes for
  `controls.csv` and each `{500,250,fly}-{census,count,stamp}-{1,2,3}.{raw,csv}`.
  Controls must exactly reproduce the archived canonical file. Census raw
  columns are target bits, length, untouched, stop (−1 if none). CSVs match
  controls for the case, excluding optional step_ms. Reject failed processes,
  duplicate stamp files, changed private results, chronology gaps, missing
  checks or unverified provenance. The reader cannot establish process
  independence or executable identity from a manifest alone.
* Report every [bias threshold](plan.md), minimum/median/maximum and each
  exposure separately. Require at least 1 ms at 500/32 in **all three**
  stamped captures and independent restoration success. Even a pass would
  justify review only. Marker cost, visibility and timing perturbation,
  changed scheduling under real cancellation and net gain remain open.

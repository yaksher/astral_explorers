# Compact visibility preparation · 23-probe-compact

**Dry only.** Two generations produced identical plans and private source
trees. All nine historical exports and the control file passed bounded
lossless round trips in memory. The build and collection preflights both
fail at 1,336,000 KiB free. No compiler or linker invocation, simulator run,
new observation, clock measurement or change to the game. No evidence here
of faster collisions or successful live restoration.

## Reproduce the offline checks

Use the isolated sparse checkout on the original host with the [retained
dependencies](../visibility/dependencies.json), [historical
inputs](../ledger/combined/inputs.json) and the two controls below. Include
the probe directory and tracker/23.md in the checkout. From the root, with
a real, private target/compact directory and unused names, run only Python
and file comparisons. Use a fresh checkout or recheck the existing final
plan when approaching the 20 MiB preparation allowance.

```sh
d=benchmarks/encounters/probe/compact
python3 -B "$d/plan.py" second
python3 -B "$d/plan.py" final
cmp target/compact/{second,final}/dry.json
python3 -B "$d/plan.py" final --check
python3 -B "$d/check.py" final negative
python3 -B "$d/archive.py" | cmp - "$d/histories.json"
```

The [dry generator](plan.py) reads Git and pinned files. It writes only
fresh private paths and emits data, with execution always disabled.
`dry.json` SHA-256 was
`9a49907ba23c64b9f958ebb6d4f8cb5c1e088d8806c0261817fc07e93271d83c`.
It records both role trees as hashes of private files and absolute input
links into a verified source inventory. No old command line is executed.
[Checks](check.py) compare the regenerated manifest, every materialized
file and link, module anchors, census, observer and off identities. They
exercise mutated source and program pins, missing or duplicated anchors,
path traversal, existing destinations, broken and live links, redirected
parents, nonempty output directories and a low-disk refusal. All passed.
Negative path fixtures remain isolated. Rechecks need a fresh negative
fixture name. These checks assume exclusive access to the new directory.
Require read-only inputs and enforce output containment during any later
build, since path checks alone cannot prevent concurrent replacement.

## Proposed single-crate builds

* Pin `4078fbfc`'s helpers and [schema 1 overlay](../visibility/overlay.json)
  (SHA-256 `2cb1965d5b132bf496c7e162e046816a1152ef0cfa7bd472c3976f7465110c4d`).
  Its game source is `cf31ab1f`. Reproduce the [inventory](../visibility/inventory.py)
  including 451 source files, 76 examples, 486 content files, 27 library
  artifacts and five explicit externs. No content copy. Keep the separately
  generated overlay intact. Apply the [census](../ledger/inject.py) only to
  its own fixture and queue copy. The two private roots include stock craft
  designs and the nested crash_trace helper. The original source has an
  unrelated src/observer.rs for the spatial renderer. Only the diagnostic
  debris module uses the overlay at that name in this library-root build.
* Use the library as a bin root, alias self as astral_explorers and import
  the patched example as a path module. Expose only its main to the wrapper.
  Check that normal module lookup, relative includes, alias and example
  helper resolve exactly as intended before use. No second game rlib.
  Explicit 2024 edition, aarch64-apple-darwin, default and desktop features,
  metal_host, level 3, one codegen unit, ThinLTO, stripped debuginfo and
  link-only output. The original game rlib used linker-plugin LTO. Folding
  it into the bin changes the optimization boundary and may change layout
  or arithmetic. All dependencies stay in their original read-only search
  directories. No PGO, incremental, dep-info or saved temporary outputs.
* The desktop main declares platform, spatial and sound. The library and
  fixture have no apparent dependency on host.o, audio.o, ObjC, generated
  shader files or Apple framework arguments from build.rs. Omit those,
  retain metal_host and set CARGO_MANIFEST_DIR for content/parts.toml.
  Verify the absence of unresolved native symbols and hidden generated
  inputs at a later build. Reject missing inputs, never substitute a cache.
  Verify compiler, driver libraries, bitcode, sysroot, target features,
  deployment target, SDK, proc macros and actual linker independently.
  The rustc file hash in the plan only identifies the current file.
* Treat @ROLE@ as the absolute checked observer or census directory.
  A future runner must use literal argument arrays, private cwd, empty
  output, temp, cache, home, generated and log directories, a clean
  environment and restricted writes. Verify tool caches, LTO scratch,
  linker output and any diagnostics are confined. No runner is included.
  Recheck hashes before and after use and pin resulting binaries separately.
  Run only after separate approval.

## Proposed eager terrain load

[Preload](preload.py) removes the embedded 21 DEMs (45,787,516 bytes) and two
Moon surveys (5,592,144) from those two private source roots. This removes
51,379,660 bytes of include payload from each source expansion. Actual
object, transient and executable sizes remain unknown. Titan's 1,398,116
byte titan.sea stays embedded, SHA-256
`3be7d82bd0f5026567e775d5c46f0a795b798af7b336804c1443ecce363a84f5`.

The fixed ordered manifest SHA-256 is
`ea68b719cd8cc421862969338f935c84d99e105abe71362a319e8fe4a8fe0d4d`.
A future feeder must use verified_blocks in order. It checks each
original file's length, SHA-256 and CRC before supplying that same memory
block through a dedicated pipe. Close stdin immediately after the tiles.
No shell redirections to concatenated disk data. The generated wrapper
calls preload before entering the example, hence before Craft::lunar,
Flight::try_new or any tick. Safe Rust reads an exact size and verifies
EOF, checks each slice using the existing IEEE CRC, and runs the original
Atlas and Tile constructors once. The feeder's SHA checks are mandatory.
CRC alone cannot establish identity. Missing data or early access fails.
No lazy I/O or fallback. Tests used an in-memory wire including swapped
equal-length Earth and Moon data, wrong manifest order, truncation and a
trailing byte. Repeat against the actual Rust reader before collection.

Preloading makes formerly mapped data resident, changes cache warmth and
alignment and adds OnceLock lookups to terrain access. Check all body
mappings, bounds, scales, coverage and survey samples against the embedded
control. Reject differences in any tick, nonclock work or private replay.
Even matching digests cannot rule out scheduling bias from layout, eager
paging, constructor timing, CRC or the remaining access cost.

## Historical archive evidence and future transport

[Archive code](archive.py) verified all pinned raw hashes, both stream
hashes and byte equality after bounded decoding. Repeated level-6 encoding
was deterministic on zlib 1.2.12. [Per-file records](histories.json) have
SHA-256 `262fd054f1444ca740a08130dbc05b5891366e0c16c3d046e69310aeb6faa66d`.
Nine files totaled 110,226,261 bytes raw and 11,955,798 compressed.
Controls added 125,403 and 40,465 bytes respectively. No archive copies
were retained. Tests rejected missing, empty, corrupt, truncated, trailing,
concatenated, mismatched and over-limit data, including recomputed outer
hashes. The decoder bounds decompression at declared length plus one,
requires exact EOF, no tails and matching raw length and digest. A future
archive needs its own trusted identity manifest and verified reader adapter.

For the old record counts, allow 191 bytes per V (250,216 claimed Newest
jobs), 21 per H extension (4,260), 21 per Q extension plus 86 per K
(12,195 each) and 86 per Z footer. At unchanged earlier widths and counts
this projects to 159,412,616 bytes per nine, maximum 29,533,194 per file.
Count plus stamp projects to 318,825,232 raw bytes. Extrapolating only the
old ratio gives roughly 35 MB compressed. The new fields, counts and
compression ratios are unobserved. These older rows cannot establish
visibility.

A later collector must wait for successful process exit before compressing,
with no other observation running. The recorder still uses create-new files.
Use separately verified bounded RAM staging, or provide room for all raw
files. No live pipe, RAM filesystem, cleanup or automatic reuse is supplied
here. Fail on overflow, missing footer or records, wrong process, invalid
schema or incomplete controls. Retain the original raw digest, size, archive
digest, size, codec and process provenance, decode, compare exactly and run
the frozen reader on verified bytes. Never infer application parity from a
successful round trip.

## Resource gates and remaining checks

* At least 1,024 MiB must remain free host-wide. Dry planning allows 24 MiB
  future private inputs/logs and 64 MiB for two retained compact executables.
  Reserve **another 512 MiB** for compiler, LTO and linker scratch, one
  build at a time. Build floor 1,624 MiB. This is a planning allowance,
  not a bound on tool behavior. Require an enforced quota and a fresh
  space review. Stop if the tools cannot be confined or sizes exceed plan.
* With compiler scratch absent, allow 40 MiB single-export staging,
  18 × 41 MiB packed caps, 32 MiB for controls, paired census dumps and
  provenance. Collection floor 1,922 MiB including binaries and inputs.
  Keeping every raw file alongside archives adds 680 MiB beyond the
  single-file allowance. Both gates remain disabled. Host pressure,
  filesystem overhead, failed attempts and independent restoration need
  extra space. The old compression ratio cannot substitute for capacity.
* Keep RAM separate. Terrain adds about 49 MiB plus a feeder block up to
  6 MiB. The five recorder buffers reserve up to 320 MiB virtually.
  Allow up to 40 MiB RAM staging plus game state. After exit budget raw,
  packed, decoded and repeated encoding copies (allow 256 MiB workspace
  before Python row expansion). Compiler, reducer, paging and independent
  scratch peaks are unresolved.
* Follow the [frozen plan](../visibility/plan.md) and [remaining checks](../visibility/later.md).
  Off uses only untouched profile-lunar `0effed0f`, distinct from excluded
  pool control `cba05852`. Pin stock parts, clear local overrides, use four
  workers. Pair separate work and --trace outputs for off and census.
  Each census invocation needs a fresh PROBE_ROWS, with only the work run
  contributing a census sample. Count and stamp share one observer binary
  and use the combined state/work output without --trace. Exclude step_ms.
  Keep three distinct repetitions per arm and scene, alternating count and
  stamp order. Keep parked 500 and 250 histories separate (181 ticks each),
  500/32,33 and 250/0,45,47,101,102,169 separate, and fly 120 for 1,200
  ticks. Preserve all original visibility markers, worker-local buffering,
  joins, cleanup and postwork. Require parity, frozen bias checks, independent
  complete scratch restoration and at least 1 ms conservative diagnostic
  exposure in each 500/32 stamp before later review. No live cancellation.

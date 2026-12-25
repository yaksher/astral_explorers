# Civilian editor CPU diagnostics

Run from a desktop checkout with the normal Rust and private local native
dependencies. The stock fixtures are generated locally, with no imported game
assets, network or saved world. Use a release build and a fixed CPU if available.
The archived results are from Linux. Omit `taskset -c 7` on macOS.

```sh
cargo test --release --locked --no-run --bin astral-explorers
# Copy the executable Cargo names, then run a fresh process:
taskset -c 7 <release-test-executable> civilian_assembly_frames --ignored --nocapture --test-threads=1
# For one case:
ASTRAL_EDITOR_PERF_CASE=vab-512-pick taskset -c 7 <release-test-executable> civilian_assembly_frames --ignored --nocapture --test-threads=1
```

The diagnostic drives the real `Game::render` assembly callback with resident
frame data, clearing the transient UI shapes and beginning/finishing thumbnail
pages on every frame as in the desktop host. It excludes native glyph expansion,
GPU calls and presentation. First 20 frames warm the caches; 180 subsequent
frames each report current-thread CPU and monotonic wall nanoseconds. The
benchmark retains the actual workbench and checks its design bytes. It hashes
the entire scene uniform, selected/hovered IDs, mesh/shape counts, frame
revision and thumbnail revision for every measured frame. `pick-end-states.csv`
records the identical end counters/digests for every process. For long stacks,
120 of 180 measured pointer locations are actual projected hull hits, the other
60 move outside the narrow stack. A held-part case moves a loose part over the
work area without clicking to commit it.

For an isolated held-part comparison, run every process with
`ASTRAL_EDITOR_PERF_CASE=vab-48-held` and pass `--case vab-48-held` to
`compare.py`. By default the comparison requires all eight workloads.

## Neutral assembly picking index

The Linux baseline used `a64eefc` plus the identical diagnostic module and test-only
module registration. For reproduction on the baseline, copy
`src/editor/performance.rs` into that checkout and add
`#[cfg(test)] mod performance;` to `src/editor.rs` (only the harness).
Build baseline and optimized separately and run three fresh paired processes
in alternating order, retaining the first process of pair 3 as baseline.
Compare the raw diagnostic logs:

```sh
python3 benchmarks/editor/compare.py base-1.log opt-1.log base-2.log opt-2.log base-3.log opt-3.log --raw samples.csv.gz
```

Linux x86-64 cloud VM, Rust 1.95.0 release (thin LTO, one codegen unit), test
font advances, 1340×850 logical viewport at 120% scale. Each measured process
was pinned to CPU 7, reserved during timing; other sprint workers used
different cores on the shared VM. Thread CPU is the primary metric. The
table reports the median of each run's median and nearest-rank p95. It is
not an end-to-end FPS or GPU bandwidth claim.

| Scenario | Baseline p50/p95 ms | Indexed p50/p95 ms | p50 speedup |
|---|---:|---:|---:|
| VAB stock idle | 0.060 / 0.093 | 0.060 / 0.099 | 1.00× |
| VAB stock pick | 0.557 / 0.633 | 0.091 / 0.139 | 6.13× |
| Hangar stock pick | 0.269 / 0.311 | 0.067 / 0.110 | 4.03× |
| Catalogue hover rotation | 0.078 / 0.920 | 0.072 / 0.910 | 1.07× |
| VAB 194-part pick | 9.110 / 11.097 | 0.088 / 0.126 | 102.95× |
| Hangar 194-part pick | 8.934 / 12.147 | 0.087 / 0.123 | 103.20× |
| VAB 514-part pick | 24.058 / 27.145 | 0.121 / 0.170 | 198.98× |

[Raw mixed pairs](pick-samples.csv.gz) and [end states](pick-end-states.csv).
The first exploratory 514-part moving-pointer profile (mostly misses) used
GNU gprofng at 1 ms and attributed 97.4% inclusive sampled CPU to
`Model::surface_hit` (94.4% self, 3.0% member transforms). This motivated the
neutral-mesh per-copy bounding index. The final hit-heavy cases preserve
every nearest positive triangle result and order; no screen-space or
silhouette approximation. A lazy first pick builds one bound per contiguous
slot run, using mesh coordinates; subsequent pointer movement uses the
same strict two-sided intersection and original triangle order inside
intersected boxes. The index tracks mesh revision and is bypassed for flex;
flight picking and the render packet are unchanged. Cold index construction
is not included in the table.

The mixed run's held-case control varied with run order: combined p50 was
1.302 ms baseline versus 2.029 ms indexed, despite the held path never
calling pick. The independently interleaved **held-only** control
([five pairs](held-pick-control.csv.gz)) yielded p50/p95 1.413/2.144 ms baseline
versus 1.412/2.127 ms indexed, so no held regression was established. Treat
the mixed held result as shared-VM/order-sensitive, not an improvement.

## Exact neutral held-member reuse

With the picking change already enabled, a separate short GNU gprofng
profile of the 48-tank held-part interaction attributed 87.8% inclusive
sampled CPU to `vehicle::generate`. The cache retains the prior neutral
hardware mesh's contiguous per-slot spans. It swaps two retained buffers,
copies only unchanged civilian members at the same physical slot, and
rebases their indices, preserving logical/physical tags and order. Moving
members and the global prefix are generated normally. Imported-model
revision, deployment, attachment geometry (including signed zero), and
slot identity are checked. Flight, flex, damaged meshes and excluded
payload categories never use this cache. Alternate vertex/index buffer
capacity is limited to 32 MiB. An oversized rebuild disables retention.
When a smaller design fits within half that budget the editor releases
excess capacity so later edits can reuse the smaller mesh.
The complete visible render packet is still contiguous, including the
ordinary workbench deck and brace reconstruction.

An independent exact mesh test compares all f32 vertex bit patterns,
colors, IDs, slots and triangle index arrays against a fresh generation
through held movement, rotation, member reorder, deployed configuration,
import revision and a changed plane panel. Both the direct test and the
unchanged actual-frame diagnostic passed.

The original Linux comparison used the picking-only build (`c4de07d`
in the profiling checkout) on CPU 7. To repeat it locally, compare the
mesh reuse commit with its parent, which already includes the picking
index and the same diagnostic. The release toolchain and viewport were
unchanged. Three mixed pairs and five held-only pairs alternated order.
The separate desktop capture ran on CPU 6. Every end digest and workload
count matched within its scenario.

- [Mixed pairs](mesh-samples.csv.gz)
- [Held-only pairs](mesh-held-samples.csv.gz)
- [End states](mesh-end-states.csv)

| Scenario | Pick only p50/p95 ms | Pick + mesh cache p50/p95 ms | p50 speedup |
|---|---:|---:|---:|
| VAB 50-part held motion, mixed runs | 2.074 / 2.593 | 0.395 / 0.662 | 5.25× |
| VAB 50-part held motion, isolated controls | 2.101 / 2.492 | 0.415 / 0.568 | 5.06× |

The mixed stock idle, catalogue and indexed pointer cases stayed within
0.02 ms at median. No independent timing improvement is claimed for those
cases. Held-only p95 improved 4.39×. The differing absolute controls in the
two experiments are why each cache is compared against its own freshly
interleaved baseline. These are CPU-only figures, not GPU or FPS results.

### Native render packet and image checks

Linux software Vulkan, SDL offscreen, 4× MSAA, 120% UI scale. The original
main release CLI (with test-only opt-in diagnostic code, no capture-path
changes) and final optimized CLI both ran the production capture entry
point, then the optimized CLI replayed each recorded frame in a fresh
process. All six PNGs and both corresponding KFR pairs equal byte-for-byte
within their scene. Reproduce with the documented desktop CLI:

```sh
ASTRAL_EXPLORERS_UI_SCALE=120 ASTRAL_EXPLORERS_RECORD_FRAME=bay.kfr \
  astral-explorers --capture bay.png bay --hover-preview 720 450 0
astral-explorers --replay-frame bay.kfr bay-replay.png
# Repeat with hangar instead of bay.
cmp bay.png bay-replay.png
```

| Scene | KFR SHA-256 | PNG SHA-256 |
|---|---|---|
| VAB | f8c58c9013958ba83f99633bf389d1211e17802215f8b29557adaeab93f3bd2b | 1f2d2530d026175664d881e2edefde16d7ab72217cdd07da9773ccb7fc94da5b |
| Hangar | 69accc23395e61718774ca202c3ec57a770e8c2f09c1de0106816c667966e7d1 | 9f41b07b5bb92402a2515e6a5a391ad0276c2bc07f32caf4bfb9093e72dea7c5 |

Stock captures check the production rendering stack; held interaction is
exercised and measured in the callback diagnostic, not captured via a
native pointer driver. Native Mac/Windows, discrete GPU, physical displays,
and real imported artwork were not tested.

## Retained exact catalogue phases

Baseline `fd0367d` (already includes both picking and held-member mesh
changes). Eight fresh 1 ms GNU gprofng profiles of
`catalogue_preview_cpu_cost` collected 127 ms sampled CPU during cold and
warm catalogue drawing; `Preview::render` accounted for 85 ms (67% self).
A four-lane coverage experiment did not improve the measured phase cost
and was discarded. The landed optimization does not change rasterization:
it retains previously generated RGBA pages keyed by the visible part and
its exact sampled phase. First-time phases are still rasterized normally,
without eagerly rendering any unseen phases. The current moving page is
unchanged; retired moving pages enter a bounded, least-recently-used
history. History holds at most 8 MiB of RGBA vector capacity, independently
of the existing 64 MiB preview geometry/texture budget. All history for a
part is discarded with its visible preview. When packet size stays the
same, only changed thumbnail pages are copied into the same contiguous
packet; page order, draw records and revision increments are unchanged.

The new opt-in diagnostic uses the actual desktop game callback and
thumbnail frame setup/finish, with 20 idle warmup frames, 60 Hz logical
input and 120% UI scale. It runs two continuous six-second turns on one tile
and a 300 ms dwell / 100 ms exit pattern moving among three visible tiles
in both buildings. The callback timing excludes glyph expansion and native
GPU submission; after each changed thumbnail revision the diagnostic hashes
the complete RGBA packet outside the timed section, as well as the scene
and visible draw counters. It checks the craft remains unchanged.

```sh
cargo test --release --locked --no-run --bin astral-explorers
taskset -c 3 <release-test-binary> civilian_catalogue_frames --ignored --nocapture --test-threads=1
python3 benchmarks/editor/catalogue_compare.py base1.log opt1.log base2.log opt2.log base3.log opt3.log --raw phase.csv.gz --ends phase-ends.csv
```

For the baseline, copy only the new `civilian_catalogue_frames` diagnostic
into `src/editor/performance.rs` at the stated base. The rest of the
baseline source is unmodified. Linux x86-64 cloud VM, Rust 1.95 release,
five fresh alternating process pairs pinned to CPU 3; the unrelated release
CLI build was pinned to CPU 2. Other workers used distinct assigned cores.
Report median of run medians and nearest-rank p95s, using current-thread
CPU nanoseconds. All 10 processes agreed on every thumbnail-update flag,
frame digest and update count: 239 / 90 / 90 respectively.

| Scenario | Baseline p50/p95 ms | History p50/p95 ms | p50 speedup |
|---|---:|---:|---:|
| First turn, changed packets only | 0.768 / 1.054 | 0.789 / 1.010 | 0.97× |
| Second turn, changed packets only | 0.759 / 1.036 | 0.063 / 0.094 | 11.95× |
| VAB short revisits, changed packets only | 0.621 / 1.010 | 0.052 / 0.811 | 11.97× |
| Hangar short revisits, changed packets only | 0.646 / 0.923 | 0.040 / 0.721 | 16.28× |
| VAB short revisits, all frames | 0.054 / 0.780 | 0.049 / 0.104 | 1.09× |
| Hangar short revisits, all frames | 0.040 / 0.779 | 0.037 / 0.143 | 1.09× |

Changed-packet rows include the unchanged-orientation reset on hover exit.
The first turn is not faster, and some initial cache misses remain in the
revisit p95. All-frame p95 through the second turn fell from 0.905 to
0.098 ms; through short revisits in the VAB and hangar it fell 7.49× and
5.44× respectively. These figures are warm callback CPU, not native FPS,
GPU bandwidth or renderer upload reductions.

[Raw phase frames](catalogue-phase-samples.csv.gz) ·
[exact end digests](catalogue-phase-ends.csv) ·
[ordinary editor control frames](catalogue-controls.csv.gz).

The ordinary mixed control series showed noisy 514-part pointer and held
medians despite neither interaction using phase history. Seven further
fresh, alternating, single-case pairs after the local CLI build completed
are linked here. The 514-part pick median stayed 0.091 vs 0.092 ms, with
p95 0.122 vs 0.164 ms (individual run tails ranged from 0.108 to 0.452 ms);
held motion was 0.272/0.409 vs 0.271/0.402 ms p50/p95. No median control
regression was established; the 514-part tail difference is not explained
by these measurements. No speedup is claimed for ordinary picking or
placement from this patch.

[Dedicated 514-part pick controls](catalogue-control-vab-512-pick.csv.gz) ·
[dedicated held controls](catalogue-control-vab-48-held.csv.gz).

The release desktop suite passed 321 tests, 18 ignored, zero failures.
New focused tests check exact phase pixels against fresh rasterization,
same-orientation defaults, history eviction and the 8 MiB bound, a
non-hovered neighbor, repeated hover/reset, unchanged revision on a repeated
phase and removal of history on tile retirement. The original hover-only
tests still pass in both hangars.

### Native capture qualification

SDL offscreen, Linux software Vulkan, 4× MSAA, 120% UI scale. Seven
baseline/optimized production CLI captures have byte-identical KFRs and
PNGs; each was replayed using the final CLI in a separate process and the
PNG again compared byte-for-byte. Stock Helio and Elevon visibly change
between 0 and 1.5 seconds. A generated synthetic local textured parcel
and malformed neighbor (the static fallback) are also checked. To reproduce:

```sh
ASTRAL_EXPLORERS_UI_SCALE=120 ASTRAL_EXPLORERS_RECORD_FRAME=helio.kfr \
  astral-explorers --capture helio.png bay --find Helio --hover-preview 82 150 1.5
astral-explorers --replay-frame helio.kfr replay.png
cmp helio.png replay.png
# Repeat with age 0, and with hangar --find Elevon.
python3 tools/preview_fixture.py target/preview-fixture
ASTRAL_KSP_PARTS="$PWD/target/preview-fixture/parts.toml" \
  ASTRAL_EXPLORERS_UI_SCALE=120 ASTRAL_EXPLORERS_RECORD_FRAME=parcel.kfr \
  astral-explorers --capture parcel.png bay --find Preview --hover-preview 82 150 1.5
# Repeat age 0; malformed neighbor is at 150 150.
```

[Native capture SHA-256 values](catalogue-native-sha256.txt). No real
owner-installed artwork or native macOS/Windows, discrete GPU, physical
pointer/display, GPU upload timing or presentation FPS was qualified.

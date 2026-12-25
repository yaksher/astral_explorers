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

# Reuse an unchanged terrain grid at its original admission

**A separate timed study is justified. Keep this candidate offline.** All 422
paired frame packets matched [the original stock capture](../shore-grid/README.md).
The renderer skipped 2,418 grid builds at 500 m/s and 5,434 at 250 m/s while
charging each miss in its original position. Actual terrain sampler calls fell
42.53% and 53.25% respectively. The additional journal scans, hash operations
and allocations still need to be timed. This experiment measured no latency,
used no GPU and made no change to the game or physics.

## What changed in the experiment

The [candidate](candidate.patch) applies to `3d6d5dc01038c3300313d3b7cdabfd8c3ce52dec`.
The [observer](observer.patch) applies **after** it. Neither is enabled.

1. Keep the existing history trim, zero-spacing grove invalidation and
   `Changes::affects_grid` decision for every tile. The Earth flight arm removes
   each affected tile with `extract_if`. Its second check examines both journal
   tails. It preserves the positive-spacing 8 m margin and arithmetic for every
   manual cut, the normal halo, the complete 1.5-radius impact rim, round-ended
   trough distance and spacing cutoff. A later real change vetoes reuse even
   if the first cut matches only the extra margin. Physical queries never call
   the new filter.
2. Only a grid evicted solely by that extra margin may move into a local
   table. Its old age, preparation mask, direction cache and grove are cleared.
   Positions, normals, materials and derived bounds remain in their original
   allocations. The 97th eligible grid drops the entire table and disables
   reuse for the rest of the draw, independent of cache iteration order.
3. Run the original breadth-first traversal. On a vacant entry, first apply
   the unchanged root exception, deferral test and budget decrement. Only
   then look up the exact tile in the local table. Reinsert a hit through the
   original vacant entry. Otherwise generate normally. There is no lookup
   on a resident entry. Unused data drops on every return, including a
   hidden body, below-ground eye or exhausted stream. No candidate field
   exists on the landscape, stream or persistent patch.
4. The path requires Earth, a non-map view and the full starting flight
   budget. Other bodies, maps, unstreamed views and already reduced budgets
   use ordinary eviction. An unchanged snapshot returns before table creation.
   Whole-view reuse bypasses the draw as before. The added guard is per body
   draw, and a vacant entry checks for a table even when there is none.

## Work over 181 advancing frames per speed

| Count | 500 m/s | 250 m/s |
|---|---:|---:|
| Logical grid charges in each arm | 5,130 | 9,342 |
| Physical builds, stock → trial | 5,130 → 2,712 | 9,342 → 3,908 |
| Eligible / recovered / discarded unused | 2,444 / 2,418 / 26 | 5,435 / 5,434 / 1 |
| Most recovered in one view (frame) | 78 (43) | 89 (156) |
| Stock calls on recovered grids | 201,828 | 461,941 |
| Additional samples on other grids | 28,245 | 62,793 |
| Actual mesh sampler calls, stock → trial | 408,174 → 234,591 | 749,523 → 350,375 |
| Net calls avoided | 173,583 | 399,148 |
| Neighbor copies, stock → trial | 212,556 → 93,561 | 380,859 → 122,493 |
| Point-cover grove queries, stock → trial | 29,384 → 26,382 | 29,173 → 20,140 |

Each generated grid needs 121 posts, some copied from overlapping ghost
rings. A recovered point array does not populate `GridScratch`. Later grids
may have fewer neighbors to copy. The observer counts calls at
`MeshSampler::sample` and copies from left, right, below and above. The
reducer recreates the available neighbors from the generation order, including
corner precedence, and checks all four counts on every generated tile.
Only left and below contributed in these traces. Cold verification and
synthetic fixtures are excluded. These are calls into the procedural sampler,
not counts of the underlying noise evaluations. The separately counted
`MeshSampler::grove` calls estimate another part of point generation.

## Streaming and difficult frames

Frame zero advances to tick 1. The counts use the displayed terrain after
flash delay. `Lost copies` are the extra calls on grids still generated.
`Distances` counts additional cut-distance evaluations only. A dash in the
cap column means all levels completed. The four former divergence frames
kept the stock cap of 20 and identical ordered leaves.

| m/s | Frame | Charged | Reused | Unused | Stock calls | Trial calls | Lost copies | Distances | Slots left | Cap | Patches |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 500 | 32 | 97 | 36 | 0 | 7645 | 5149 | 486 | 307 | 63 | — | 1194 |
| 500 | 33 | 129 | 46 | 0 | 10119 | 6902 | 711 | 1337 | 31 | — | 1215 |
| 500 | 37 | 160 | 51 | 12 | 12358 | 8977 | 873 | 7948 | 0 | 20 | 1218 |
| 500 | 38 | 160 | 45 | 11 | 12745 | 9790 | 852 | 9876 | 0 | 20 | 1252 |
| 500 | 39 | 160 | 37 | 0 | 12205 | 9645 | 639 | 6726 | 0 | 20 | 1253 |
| 500 | 40 | 136 | 56 | 0 | 10555 | 6701 | 810 | 6777 | 24 | — | 1340 |
| 250 | 0 | 60 | 4 | 0 | 4695 | 4358 | 81 | 16 | 100 | — | 1062 |
| 250 | 45 | 70 | 2 | 0 | 5332 | 5180 | 0 | 14 | 90 | — | 1166 |
| 250 | 47 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 160 | — | 1166 |
| 250 | 98 | 160 | 67 | 0 | 12688 | 7911 | 930 | 6062 | 0 | 20 | 1298 |
| 250 | 101 | 76 | 44 | 0 | 6007 | 2831 | 582 | 1888 | 84 | — | 1388 |
| 250 | 102 | 45 | 25 | 0 | 3702 | 1805 | 348 | 443 | 115 | — | 1388 |
| 250 | 169 | 127 | 76 | 0 | 10081 | 4596 | 1002 | 3760 | 33 | — | 1499 |

[All callbacks](frames.csv) include negative warmup indices, physical and
displayed journal lengths, admission counts, logical charges, generation,
remaining slots, first deferred tile, cap (255 for complete), residency and
operation counts. At 500 frame 32 the physical / displayed journals contain
30 / 17 cuts. At frame 33 they contain 42 / 28. Discarded candidates were
2, 1, 12 and 11 on 500 frames 35–38 and one on 250 frame 70. They earned
no credit on any subsequent callback.

## Extra work and storage

| Added operation or estimate | 500 m/s | 250 m/s |
|---|---:|---:|
| Second filter calls on evicted grids | 4,309 | 8,659 |
| Cut entries inspected across both tails | 111,795 | 155,881 |
| Rejected by body or spacing before distance | 8,473 | 783 |
| Cut distance evaluations | 103,322 | 155,098 |
| Temporary table insertions / removal attempts | 2,444 / 4,978 | 5,435 / 9,192 |
| Views allocating a table / capacity changes including first allocation | 89 / 371 | 111 / 553 |
| Estimated cumulative table allocation requests, bytes | 1,249,756 | 3,076,436 |

The second pass scans until the first real change or the end. Its worst
frame had 12,244 distance checks at 500 (frame 43) and 6,062 at 250 (98).
A large replacement history or an invalidation with few hits may cost more
than it saves. At 500 frame 100 four extra checks produced no table. All 70
and 37 advancing frames respectively with no charges had zero second checks,
table growth and lookups. The code does not bound the journal scan by 96.
That limit bounds temporary entries.

Each moved point box is 6,480 bytes (81 × 80). At most 622,080 bytes of
preexisting points stay alive temporarily, with observed peaks of 505,440
and 576,720 bytes. They are neither copied nor permanently retained. The
[standalone allocator probe](storage.rs) uses matching key/value size and
alignment (12/4 and 160/8 bytes, 176 bytes together) and a zero-sized hash
builder. The [six growth steps](storage.csv) on this toolchain reach capacity
112 at entry 57, with 22,664 live table bytes, 34,000 peak during growth
and 44,652 cumulative requests for a table growing to 96. Entry 97 does
not grow it. The reducer verifies the capacity sequence against every
observed insertion. These are layout-based allocator request estimates,
excluding allocator rounding, stack, existing cache capacity and diagnostic
overhead. They do not measure process memory.

## Correctness and limits

- The same binary with separate stock and trial processes consumed both
  [500](../shore-grid/strike-500.kmr) and [250](../shore-grid/strike-250.kmr)
  recordings. Each ran 30 held tick-zero callbacks then 181 advances at
  3456 × 2234 (1728 × 1117 points), stock pilot camera, 1/60 s input,
  four configured physics threads, stock quality and actual font advances.
  Both warmups built 2,649 grids with 190,911 sampler calls per arm and speed.
- The [events](streams.tar.xz) match the [frozen control](../shore-grid/streams.tar.xz)
  on every ordered KFR SHA-256, counts, native revisions, mouse flag, light
  digest, nonclock steps, serialized flight, physical and displayed terrain,
  input round trip and checkpoint digest. Each suspended save restored and
  re-encoded exactly at all 30 holds and ticks 33, 48, 103 and 181. Step
  clock fields are zero. The observer exits before creation of a Metal device.
- Both observed arms match all 600,906 and 569,360 admission records, including
  root order, child masks, remaining budget after each node, 19 and 17
  deferrals including warmup, exact eviction sequence, 360 and 448 grove
  invalidations, sorted cache metadata hashes and ordered leaves. Original
  stock admissions, generations, drops and levels provide independent
  controls. Every charged tile maps to exactly one build or one hit at
  its original rank. No history trim occurred. The observer checks all
  121 ghost-inclusive sample positions and surface fields against empty
  scratch, all 81 point fields including normals, and bounds by their
  floating-point bits. Retained grids are checked across the edit and on use.
- All processes passed 21 bidirectional checks covering manual shore color,
  rims, troughs, spacing zero, overlaps, replacement and both tails.
  Synthetic checks kept exactly 96 tiles and dropped all 97 in both insertion
  orders. With a one-slot budget, one hit consumed the slot, the next tile
  deferred and a third went unseen. A changed eye then rebuilt both missing
  grids. Ownership markers reached zero after every draw, including early
  returns for map, unstreamed, Moon and hidden Earth inputs. Those are
  rejection-path controls only. No full map, orbit, cache-pressure, interactive
  presentation or GPU comparison was attempted.
- The [first fixture failure and rejected art control](fixture.txt) are
  retained. Run 1 stopped before replay because the synthetic 10 m crater
  supplied nine eligible level-21 grids in the sampled quadrant. Only this
  fixture changed to level 24 to exercise overflow. Run 2 lacked stock runtime
  art and failed the original packet check on frame −30 despite equality
  between its two arms. Run 3 used the same binary and complete stock art.
  Only run 3 contributes results. All three remain under `target/charge`
  in `/private/tmp/astral-51-shore-charge-3d6d5dc0-e4a`.

A follow-up should measure a clean candidate and stock in separate processes,
including unchanged views, replacement histories, map transitions, CPU tails
and complete frames at both speeds. The observer's cold regeneration, hashes
and event logging make it unsuitable for timing. No release or deployment
decision follows from these counts.

## Asset pin and reproduction

The [original runner](../shore-grid/run.sh) starts with an empty environment,
private home and temp directories, `ASTRAL_KSP_PARTS=''` and absolute
`ASTRAL_STOCK_PARTS=$root/content/parts.toml`. [Stock content resolution](../../../src/craft/catalog/load.rs)
uses that catalogue's parent. [Optional art loading](../../../src/visual_art.rs)
reads `art/visuals.toml`, relative models and their pages at runtime.
The successful run used the complete tracked `content/art` tree
`22a424191c8fd22c8669f4a034763e83b9cf2dbc` from the parent revision.
The [SHA-256 list](assets.sha256) covers all 409 files and the catalogue.
It was taken after collection, with a clean Git content diff. The archived
stock comparison catches missing art even if both new arms agree. The
instrumented binary SHA-256 for runs 2 and 3 was
`4035b16e29ef86d5285b6afb5ce6b70837626646a33854a28d16564f74794127`.
Observed on arm64 macOS 27.2.1, rustc 1.101.0 and Python 3.15.2. The sparse
tree with private build, failed controls and final outputs used 758 MiB.

Verify retained evidence from the repository root, without running the game.

```sh
set -e
D=benchmarks/frame/shore-charge
mkdir -p target/charge
python3 "$D/assets.py" > target/charge/art.sha256
cmp "$D/assets.sha256" target/charge/art.sha256
rustc --edition 2024 -C debuginfo=0 "$D/storage.rs" -o target/charge/storage
target/charge/storage > target/charge/layout.csv
cmp "$D/storage.csv" target/charge/layout.csv
python3 "$D/reduce.py" "$D/streams.tar.xz" target/charge/verified.csv
cmp "$D/frames.csv" target/charge/verified.csv
```

For fresh CPU collection use a disposable clean checkout containing this
report on the pinned parent. Include `src`, `native`, `examples`, `content`
(including all art), `benchmarks/air` and both shore benchmark directories.
Apply the patches in order. The observer replaces native rendering for
this executable. These commands use a new directory.

```sh
set -e
D=benchmarks/frame/shore-charge
O=benchmarks/frame/shore-grid
mkdir -p target/charge
python3 "$D/assets.py" > target/charge/pre.sha256
cmp "$D/assets.sha256" target/charge/pre.sha256
git apply "$D/candidate.patch"
git apply "$D/observer.patch"
RUSTC_WRAPPER= CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_PLAY_DEBUG=0 \
    cargo build --frozen --profile play --bin astral-explorers
bash "$O/run.sh" "$O" target/charge/fresh
python3 "$O/pack.py" target/charge/fresh target/charge/fresh.tar.xz
python3 "$D/reduce.py" target/charge/fresh.tar.xz target/charge/fresh.csv
cmp "$D/frames.csv" target/charge/fresh.csv
git apply -R "$D/observer.patch"
git apply -R "$D/candidate.patch"
git diff --exit-code -- src native content
```

# Cold neutral catalogue map preparation (04)

Base `4e660edcfc1531e5226d099940eec57502ec855e`.
The CPU catalogue preview already lazily retains geometry, default pixels and
sampled hover pages. On a cold visible artwork tile, `visual_mesh` previously
read full validated RGBA pages into separate vectors, flattened them into a
second full-size byte buffer, and `Preview::from_geometry` then allocated its
RGB maps by growth and traversed each 4×4 footprint separately per channel.
Only the independent visual preview's representation changes: ownership of
complete validated pages moves into the preview constructor, which downsamples
directly. All three RGB integer sums preserve the same per-channel additions
and rounding, one footprint traversal; alpha is still ignored during map
filtering. The original raster, geometry fit, image outputs, cache eviction,
visible budget, legacy fallback and native upload formats are unchanged.
`Vec` capacity is rounded to the same power of two as the old per-byte
map growth (or zero for no pages), so the 64 MiB admission calculation is
unchanged. No persistent full-resolution copy is added. This is independent
of the assembly visual textures and the native texture cache.

## Reproduce

From the repository root, use Rust 1.95 (Linux x86-64) and Python 3:

```sh
python3 tools/bench_neutral_preview.py --build /tmp/ae-neutral-preview-bench
B=/tmp/ae-neutral-preview-bench
assets=(content/art/catalogue/{18-electron,18-falcon,40-atr-cabin,26-marco}/model.aem "$B"/{0,2,5,16}/control.aem)
taskset -c 6 "$B/bench" exact "${assets[@]}"
for i in 1 2 3 4 5; do
  if (( i%2 )); then order='baseline candidate'; else order='candidate baseline'; fi
  for arm in $order; do
    taskset -c 6 "$B/bench" "$arm" "${assets[@]}" > "$B/$arm-$i.csv"
  done
done
```

The script links the exact AEM decoding, validation and visual loader plus
preview construction/cache accounting/raster code from the base and candidate
source into one optimized standalone harness (`-C opt-level=3 -C codegen-units=8`),
without game simulation or platform/audio initialization. The only adapter
loads an independent visual mesh directly as the production art branch does.
It does not duplicate the production raster or use approximate image comparison.
The original decorative charcoal and ivory column, passenger cabin and passive
payload art are the four real texture-bearing inputs. Additional wholly
synthetic nonfunctional triangle art with 0, 2, 5 and 16 original map pages
checks bounds and multi-page ordering. All 960 phase results (120 per asset)
matched complete RGBA bytes, visibility boolean, downsampled RGB bytes,
default page and exact retained cache-byte accounting. The synthetic plane
can be edge-on and visibility can legitimately be false; it must agree.
A focused desktop unit oracle also compares computed map bytes and capacity
with the original channel-major loop for 0/1/2/5 synthetic pages. This unit
was added but the monolithic desktop test suite was not rebuilt in this pass.

## Results

Five fresh process pairs, alternating order, affinity CPU 6, 80 measurements
after five untimed warms for each input per process. The preview cache is cold
on every measurement (new geometry, file reads, map filtering and default
raster). OS file cache and projected/depth scratch are warm; this is not a
cold-disk latency figure. Each sample uses Linux current-thread CPU time.
The allocator instrumentation records `alloc`, `alloc_zeroed` and `realloc`
requests and total requested bytes (including new sizes on realloc), not
resident memory, live high-water bytes or allocator latency. Destruction of
the completed preview occurs after the timed interval. Report median of
five run medians and median of five nearest-rank p95s, in microseconds.

| Artwork | Base p50/p95 µs | Candidate p50/p95 µs | Allocation requests base → opt | Requested bytes base → opt |
|---|---:|---:|---:|---:|
| Charcoal column | 2525.4 / 3257.2 | 833.6 / 1092.2 | 53 → 40 | 5,792,719 → 4,678,711 |
| Ivory column | 2596.8 / 3162.0 | 883.0 / 1090.0 | 53 → 40 | 5,792,717 → 4,678,709 |
| ATR passenger cabin | 2526.8 / 3393.9 | 687.8 / 923.8 | 50 → 37 | 5,485,968 → 4,371,960 |
| MarCO passive payload artwork | 2524.0 / 3239.7 | 785.8 / 967.7 | 51 → 38 | 5,539,852 → 4,425,844 |
| Synthetic 0 maps | 41.8 / 69.8 | 41.5 / 58.2 | 7 → 7 | 66,148 → 66,148 |
| Synthetic 2 maps | 4653.7 / 5947.6 | 1106.1 / 1425.1 | 66 → 51 | 11,863,406 → 8,586,710 |
| Synthetic 5 maps | 13603.9 / 18688.4 | 4451.8 / 6882.7 | 127 → 110 | 37,293,007 → 21,302,519 |
| Synthetic 16 maps | 54070.5 / 68919.1 | 18358.8 / 25422.2 | 340 → 321 | 101,784,728 → 68,230,976 |

[Raw paired observations](pairs.csv.gz). The actual single-map previews
improve cold construction median 66–73%, tail 65–73%, with 13 fewer
allocation/reallocation requests and 1,114,008 fewer requested bytes per
new tile. Synthetic no-map median/requests are unchanged. This is a combined
local cold load + image construction improvement, not a first-turn raster or
hover-history speedup, full callback measurement, GPU or FPS claim. No native
CLI rebuild, KFR capture or replay compared at this exact base in this
bounded pass; the new desktop unit is pending the next coordinated build.
Windows, macOS and discrete GPU presentation remain unqualified.

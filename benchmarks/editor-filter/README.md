# Retained catalogue filtering

**Done** · Retain the exact ordered result of the current catalogue category
and accepted name query; draw only its visible slice. Cache tab availability
for the immutable process-local catalogue snapshot. No change to the
case-insensitive name predicate, ordering, category selection, scroll,
hotspots, part selection, thumbnails or artwork.

## Baseline and profile

This incremental patch was measured **after the previously delivered
editor changes**, not against a version missing those improvements. Exact
local comparison base `c4ae7fd8b5d6784bfb28f7024a418f48ec921147` consists of
upstream `78f4dda4d6e8ba8881cfa1ea470e674d99c5c039` (already includes
catalogue phase history), followed by the UI primitive patch
`77c24661c9a47605a37c78ab7a469e1bf411eb45` (local cherry-pick
`54855e45fa1051d509492e74d400c00924205d94`) and held-mesh patch
`db69dcf7b1d053dd645309e717438ec418973177` (local cherry-pick
`c4ae7fd8b5d6784bfb28f7024a418f48ec921147`). The new incremental source
only changes the catalogue picker and adds a field/init to Editor;
no prior thumbnail, primitive, scene or placement code is replaced.

Use the existing immutable `craft::parts()` process snapshot. The
original picker invokes the category/name predicate to count matches
and again to skip to the visible page on every frame. With large modded
catalogues the repeated ASCII substring work dominates otherwise idle
editor drawing. Three exploratory 1 ms GNU gprofng profiles of 4,000 real
callbacks with 2,048 generated local parts plus 35 stock/test entries
identified the filter closure:

| Query | Sampled CPU time | Within the repeated catalogue filter |
|---|---:|---:|
| Tank query | 705 ms | 84.96% self |
| Survey query, deep page | 448 ms | 78.12% self |
| No-match query | 562 ms | 86.48% inclusive (69.93% ASCII comparison self) |

The optimized path directly borrows the whole ordered snapshot for
All+empty, and retains a single Editor-owned ordered vector of matching
Part handles for any other category/query. The key is the existing
category and exact accepted query string; a new key runs the original
predicate once. Memory is one result vector, O(catalogue size), not a map
of prior queries. Deep pages use slice iteration rather than a second
substring scan. The tab mask is computed once for the immutable canonical
snapshot; an arbitrary input slice always recomputes tab availability and
filter membership, even if its pointer and length are reused. The local
catalogue is already fixed for the process by its existing LazyLock,
so changing local manifests takes effect on the next process/load as
before, with a fresh cache. No owner artwork or network access is needed.

## Reproduction

```sh
python3 benchmarks/editor-filter/fixture.py target/filter-256 --parts 256
python3 benchmarks/editor-filter/fixture.py target/filter-2048 --parts 2048
cargo test --release --locked --no-run --bin astral-explorers
# Stock (unset ASTRAL_KSP_PARTS), or:
ASTRAL_KSP_PARTS="$PWD/target/filter-2048/parts.toml" \
  taskset -c 3 <release-test-binary> civilian_catalogue_filter_frames --ignored --nocapture --test-threads=1
# Optional single-case CPU profile (no per-frame hashing/logging):
ASTRAL_KSP_PARTS="$PWD/target/filter-2048/parts.toml" \
ASTRAL_EDITOR_FILTER_CASE=tank-query ASTRAL_EDITOR_FILTER_PROFILE=1 \
  taskset -c 3 gprofng collect app -p 1 -o filter.er <release-test-binary> \
    civilian_catalogue_filter_frames --ignored --nocapture --test-threads=1
python3 benchmarks/editor-filter/compare.py base1.log opt1.log base2.log opt2.log base3.log opt3.log --raw samples.csv.gz --ends ends.csv
```

The fixture generator uses only the repository's existing synthetic
textured parcel model, not external or owner-installed art; every new
entry has a unique code/name and a multiword civilian title/label in
interleaved order. These are modded-size catalogue stress workloads, not
a claim about any particular installed pack. To reproduce the baseline,
add only the test-only `filter_performance` module to the stated combined
base. The production source remains unmodified.

The diagnostic drives actual `Game::render` and thumbnail begin/finish at
120% UI scale, 1340×850 logical viewport, nominal 60 Hz input. Deep pages
are reached by a real wheel scroll over the catalogue during setup.
Following 24 warm frames, 360 frames per case are timed with current
thread CPU and wall nanoseconds. Outside the measured section it hashes
every UI vertex bit pattern, label contents/positions, thumbnail draw
records, initial RGBA page bytes (and later changes), scene and mesh/page
revisions. It verifies that the editor's craft remains untouched.
Profile mode instead runs 4,000 callbacks after warmup without per-frame
hashing or printing.

## Five-pair release results

Linux x86-64 shared cloud VM, pinned CPU 3, Rust 1.95 release; other
workers used different assigned cores. Five fresh alternating process
pairs for each stock, 256-local and 2,048-local catalogue. All 30 processes
matched the corresponding frame packet digests, total catalogue sizes and
thumbnail-update counts. Reported values are the median of run medians
and nearest-rank p95s in milliseconds, current-thread CPU.

| Fixture / query | Baseline p50/p95 ms | Retained p50/p95 ms | p50 speedup |
|---|---:|---:|---:|
| 35 stock, Tank | 0.060 / 0.080 | 0.051 / 0.080 | 1.16× |
| 291 total, Tank | 0.094 / 0.166 | 0.036 / 0.057 | 2.64× |
| 291 total, Survey deep | 0.080 / 0.138 | 0.040 / 0.065 | 1.98× |
| 291 total, No match | 0.119 / 0.156 | 0.035 / 0.065 | 3.37× |
| 2,083 total, All | 0.045 / 0.077 | 0.049 / 0.064 | 0.90× |
| 2,083 total, All deep | 0.071 / 0.093 | 0.040 / 0.054 | 1.77× |
| 2,083 total, category deep | 0.062 / 0.089 | 0.041 / 0.075 | 1.52× |
| 2,083 total, Tank | 0.473 / 0.619 | 0.036 / 0.062 | 13.07× |
| 2,083 total, Survey deep | 0.410 / 0.512 | 0.042 / 0.079 | 9.69× |
| 2,083 total, No match | 0.424 / 0.707 | 0.036 / 0.057 | 11.92× |

[Stock raw samples](samples-stock.csv.gz) · [end digests](ends-stock.csv)
[291-entry raw samples](samples-256.csv.gz) · [end digests](ends-256.csv)
[2,083-entry raw samples](samples-2048.csv.gz) · [end digests](ends-2048.csv)

These are warm unchanged-query costs, not the cost of first accepting a new
query. New queries still evaluate the same exact matcher. Empty/all
controls and short stock runs varied at tens of microseconds. The mixed
stock no-match median appeared to move from 0.037→0.051 ms, so nine
additional isolated alternating pairs measured it at
0.03621/0.06417→0.03581/0.07147 ms p50/p95 (median paired ratio 0.982).
On the 291-entry all-deep case the corresponding checks were
0.04240/0.07307→0.04108/0.07491 ms (paired ratio 0.955).
[Dedicated stock controls](control-stock-no-match.csv.gz) ·
[dedicated 291-entry controls](control-256-all-deep.csv.gz).

Seven longer fresh paired **whole child process CPU** runs of each stock
case, with 4,000 callbacks and no per-frame hashing/printing, gave median
paired optimized/baseline CPU ratios of 0.966 (All), 0.986 (All deep),
1.012 (category deep), 0.898 (Tank), 0.967 (Survey), and 1.027 (No match).
These include startup and cannot isolate callback CPU; the tiny category
and no-match differences and stock tail variation are not a consistent
median callback regression. Reproduce with
`python3 benchmarks/editor-filter/stock_controls.py BASE OPT --raw long.csv`.
[Raw longer stock controls](stock-long-controls.csv).

No FPS, native GPU upload, glyph expansion or presentation improvement is
claimed. Stock ordinary use is effectively unchanged at this resolution;
modded-size catalogues have a substantial warmed filtering reduction.

## Exact regressions and native capture qualification

Both new filter/tab reference tests passed on the stock and 2,048-local
catalogue processes. They compare ordered handles and tab availability
against the original predicate across category, query and case changes,
empty/no-match results, repeated unchanged keys, and a noncanonical
slice changed in place at the same address and length. The existing
real VAB/hangar Find interaction, including title match, selecting the
part, cancellation and Clear, passed again with the large local fixture
as well as in the stock suite.

The complete stock release desktop suite reported **336 passed,
22 ignored, one failed**. The failure is the pre-existing
`mission::instruments::trajectory::tests::countdowns_use_reachable_events_and_recompute_during_ascent`
assertion at `src/instruments/trajectory.rs:485` (missing "LUNE ENTRY");
both the exact combined baseline and final release test binaries
reproduced that same assertion in isolation. No trajectory code or test
was changed. Formatting and diff checks passed.

Linux SDL offscreen/software Vulkan, 4× MSAA, 120% UI scale. Six
production CLI capture pairs from separately compiled exact combined
baseline and optimized binaries were byte-identical KFR and PNG:
stock VAB All, stock hangar Tank search, large local VAB Survey search,
unmatched search and Fuel Tanks category, and large local hangar Survey
search. Each final KFR replayed to byte-identical PNG in a separate
fresh process. Reproduce with the generated fixture:

```sh
ASTRAL_KSP_PARTS="$PWD/target/filter-2048/parts.toml" \
ASTRAL_EXPLORERS_UI_SCALE=120 ASTRAL_EXPLORERS_RECORD_FRAME=survey.kfr \
  astral-explorers --capture survey.png bay --find "SURVEY CELL"
astral-explorers --replay-frame survey.kfr replay.png
cmp survey.png replay.png
# Other cases: bay --find "unmatched catalogue phrase",
# bay --category "Fuel Tanks", hangar --find "Survey Cell";
# unset ASTRAL_KSP_PARTS for stock bay / hangar --find Tank.
```

[Native capture SHA-256 values](native-sha256.txt). Native macOS/Windows,
discrete GPU/presentation timings, physical input delivery and real
owner-installed catalogues were not qualified.

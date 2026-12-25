# Changed accepted catalogue queries: packed metadata index (task 31)

Base `4e660edcfc1531e5226d099940eec57502ec855e`. The prior exact
one-query result cache eliminates repeated scans on unchanged frames.
This incremental change improves scans after the accepted query or
category changes. A single lazily initialized packed ASCII-folded
string and per-entry offsets/category retain title, label and the
existing eligible name field independently, preserving the predicate
and original catalogue order. Only canonical snapshots with at least
256 entries and a nonempty query use it. The measured current stock
catalogue has 156 entries; the earlier threshold of 128 was rejected
after preliminary small-catalogue regression. The 4 MiB capacity
budget is checked before and after allocation; oversized, small or
alternate slices use the previous scan. A failed index allocation is
remembered as an ordinary fallback. No imported model, art, geometry,
hit test, gameplay, attachment or simulation behavior is changed.

## Reproduce

Linux desktop prerequisites, Rust 1.95. The existing synthetic fixture
generator produces neutral decorative parcels with unique catalogue
metadata, without external artwork.

```sh
python3 benchmarks/editor-filter/fixture.py /tmp/query-256 --parts 256
python3 benchmarks/editor-filter/fixture.py /tmp/query-2048 --parts 2048
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo test --frozen --release --no-run --bin astral-explorers
# Use the test executable path printed above. For each fixture:
unset ASTRAL_KSP_PARTS  # stock; or set to /tmp/query-{256,2048}/parts.toml
taskset -c 3 <test-executable> search_index_tests --nocapture
taskset -c 3 <test-executable> accepted_query_index_paired --ignored --nocapture
```

The test-only force-original switch retains the previous exact
filter predicate within the same binary. Each of five blocks
warms 24 frames and measures 120 A/B pairs per case with alternating
order. Neutral cabin query case variations have the same displayed
results, so timings isolate the changed query scan instead of
retiring and rebuilding preview geometry. Changing no-match
phrases, category switches on a no-match query, and unchanged
query controls run through the same actual VAB/Hangar callbacks.
The separate exact regression additionally changes result sets
between populated and empty searches. In all tests acceptance
uses the existing editor query entry point. Results, vertex
coordinate/color bits, labels, thumbnail draw fields, pixels and
revisions, category, query and craft encoding are compared outside
the measured section. Test runs include the actual neutral cabin
sidecar artwork; unrelated art is absent in the sparse checkout.
The benchmark does not time text entry/dialog operations.

## Measured CPU callback cost

The following are thread CPU median / p95 in microseconds, pooled
from 600 retained pairs per case, same optimized release (no LTO,
16 codegen units), CPU3 isolated from other heavy builds/timing.
Full wall data and per-block labels in [pairs.csv.gz](pairs.csv.gz)
(14,400 retained pairs). All indexed changed-query, miss and
category block medians improve; the unchanged and stock controls
are essentially neutral, with noisy tails.

| Total parts | View | Case | Original p50/p95 | Indexed p50/p95 |
|---:|---|---|---:|---:|
| 156 | VAB | Changed | 33.51/45.95 | 33.40/56.63 |
| 156 | VAB | Miss | 25.56/42.19 | 25.58/31.55 |
| 156 | VAB | Category | 25.47/30.75 | 25.54/34.63 |
| 156 | VAB | Repeat | 27.79/36.46 | 27.82/43.26 |
| 156 | Hangar | Changed | 30.62/48.12 | 30.60/47.30 |
| 156 | Hangar | Miss | 22.82/30.58 | 22.82/28.83 |
| 156 | Hangar | Category | 22.90/34.14 | 22.92/50.11 |
| 156 | Hangar | Repeat | 24.99/33.98 | 24.98/33.43 |
| 412 | VAB | Changed | 56.94/304.24 | 42.43/230.55 |
| 412 | VAB | Miss | 54.06/78.82 | 41.18/67.27 |
| 412 | VAB | Category | 42.39/58.07 | 32.95/39.38 |
| 412 | VAB | Repeat | 28.02/41.25 | 27.95/37.51 |
| 412 | Hangar | Changed | 53.83/99.18 | 39.35/62.93 |
| 412 | Hangar | Miss | 39.14/56.94 | 29.64/44.38 |
| 412 | Hangar | Category | 39.31/51.86 | 30.23/44.17 |
| 412 | Hangar | Repeat | 24.99/29.57 | 25.03/30.12 |
| 2204 | VAB | Changed | 210.53/317.68 | 101.25/180.20 |
| 2204 | VAB | Miss | 151.26/210.82 | 66.81/87.83 |
| 2204 | VAB | Category | 156.10/525.49 | 72.30/182.40 |
| 2204 | VAB | Repeat | 27.94/112.64 | 27.91/90.27 |
| 2204 | Hangar | Changed | 207.47/283.48 | 97.75/129.62 |
| 2204 | Hangar | Miss | 149.39/216.42 | 64.43/120.65 |
| 2204 | Hangar | Category | 152.47/234.65 | 68.65/111.35 |
| 2204 | Hangar | Repeat | 24.94/40.80 | 24.99/33.09 |

Five independent untimed-with-respect-to-frames construction samples
are recorded in [build.csv](build.csv). Actual retained index
capacities are 34,304 and 217,088 bytes respectively. First
observed construction took 26.27 µs (412 entries) and 116.41 µs
(2,204 entries); five-sample medians 8.18 and 74.37 µs. This
explicitly trades modest process-lifetime memory and one-time
index construction for scan CPU reduction; unchanged queries
already avoid scans and are not expected to improve.

The 2,204-entry changed query path gains about 109–110 µs,
2.08–2.12×, with no-match and category gains 2.16–2.32×.
The 412-entry cases save roughly 9–15 µs. These are callback
CPU costs during accepted-query/category changes, not FPS.

The independent packed-index field/order/budget/UTF-8 oracle and
320 exact actual callback pairs passed for each of stock/412/2204.
The stock catalogue suite passes 15 tests, three ignored diagnostics.
No separate native PNG replay, physical GPU, Windows or macOS
qualification is claimed.

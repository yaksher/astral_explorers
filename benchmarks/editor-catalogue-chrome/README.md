# Generic catalogue chrome CPU, task 04

Baseline source: `4e660edcfc1531e5226d099940eec57502ec855e`. Production
geometry for each generic tile border and category rail icon is unchanged.
The test-only force-fresh path bypasses the cache and executes the same
drawing function in the same optimized binary. No model geometry, text,
thumbnail data, or hit testing is retained by this cache.

Reproduce from the project checkout with the desktop dependencies and Rust
1.95 (in Linux, choose an available isolated CPU):

```sh
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo test --frozen --release --bin astral-explorers catalogue_chrome_exact_on_real_callbacks
taskset -c 3 cargo test --frozen --release --bin astral-explorers catalogue_chrome_paired -- --ignored --nocapture
cargo test --frozen --release --bin astral-explorers editor::catalogue::
```

Measured on Linux CPU3, shared compile/timing lane; no other heavy build
during timings. No-LTO release (16 codegen units), one same-binary pair
per measured frame, alternating AB/BA order in five independent blocks.
Each block warms 24 frames, measures 216 pairs, and compares ordered
vertex/text/thumbnail packet fields and thumbnail RGBA bytes after every
pair, outside timed region. Inputs are the actual game render callback
with a neutral cabin search, idle or moving hover, in VAB and hangar,
plus an empty-match control. Neutral cabin sidecar artwork installed;
unrelated imported art excluded in the sparse build checkout. Cold
geometry and visual data are not cached by this change.

[pairs.csv](pairs.csv) contains all 4320 retained pairs (nanoseconds).
Thread CPU and wall summaries in microseconds:

| Case | CPU median A → B | CPU p95 A → B | Wall median A → B | Wall p95 A → B |
|---|---:|---:|---:|---:|
| VAB cabin | 28.08 → 26.23 | 37.74 → 35.39 | 28.36 → 26.50 | 38.13 → 36.39 |
| Hangar cabin | 25.17 → 23.32 | 31.22 → 28.83 | 25.44 → 23.59 | 31.51 → 29.08 |
| VAB moving hover | 28.60 → 26.81 | 44.58 → 41.27 | 28.88 → 27.10 | 44.94 → 41.72 |
| Empty search | 23.80 → 22.88 | 27.08 → 28.60 | 24.03 → 23.11 | 27.45 → 29.00 |

All five block CPU medians improve in every case. The repeatable gain
is modest, about 1.8 microseconds (6–7%) for populated neutral views
and 0.9 microseconds for empty results; empty p95 is mixed. This is the
CPU callback, not renderer execution or FPS. The bounded cache trades
a small retained vector span per used slot for avoiding repeated vertex
construction and submission through small primitive appends; it does not
claim lower total heap memory. At most 128 slots and 512 vertices per
admitted span; out-of-range/oversized spans use the fresh path.

The 96-callback exact oracle covers two building views, pointer over
tiles and rail, scroll, query change, resize and two UI scales. All
ordered vertex coordinate/color bits, labels, thumbnail draw references,
pixel bytes, and relevant revisions match; craft encoding, selected
category and query match. The separate catalogue suite passes 14 tests
(3 diagnostics ignored). No native PNG replay, physical GPU, macOS or
Windows qualification claimed; no separate baseline native binary
available for this exact source and flags.

# Bounded catalogue caption layout

Exact base `7fc60da58b79fd9738d5936f333e719ac1de7570`. Only static
display label normalization, logical font wrap and line fit values
are retained. A per-visible-slot key holds the immutable Part,
exact logical width and UI scale bits; the process-local font atlas
is immutable. Scrolling, filtering, category changes and resize
rebuild a changed key. Text position, scaled centering, color, hover
and thumbnail draws remain live. No model data, artwork, hit tests
or craft state are cached by this change.

64 slots, retained source label length at most 256 bytes. Ordinary
labels are borrowed from the immutable catalogue; only labels that
need multiplication-sign normalization own a String. Larger labels
and slots beyond the bound follow the fresh path.

## Reproduce

Linux desktop dependencies, Rust 1.95:

```sh
for n in 256 2048; do
  python3 benchmarks/editor-filter/fixture.py /tmp/caption-$n --parts "$n"
  python3 - "$n" <<'PY'
import pathlib, sys
n = sys.argv[1]
p = pathlib.Path('/tmp/caption-' + n + '/parts.toml')
s = p.read_text().replace('label = "Cargo Container ', 'label = "Cargo Container × ')
if n == '256':
    s = s.replace('label = "Cargo Container × 00001"',
                  'label = "Cargo Container × 00001 ' +
                  ('decorative parcel ' * 18).rstrip() + '"', 1)
p.write_text(s)
PY
done
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo test --frozen --release --no-run --bin astral-explorers
# Use the executable printed above.
unset ASTRAL_KSP_PARTS
taskset -c 3 <test-binary> caption_tests --nocapture
taskset -c 3 <test-binary> caption_layout_paired --ignored --nocapture
# Repeat both tests with ASTRAL_KSP_PARTS=/tmp/caption-{256,2048}/parts.toml.
```

The parcel fixture is the existing synthetic neutral local catalogue;
only its display label strings change. The smaller fixture includes a
348-byte label to exercise the ordinary oversized fallback explicitly.
No owner-installed data or external art. Actual neutral cabin artwork
is present in the sparse checkout; unrelated sidecar artwork is not.

The test-only fresh path rebuilds the old exact formatting and measures
on every tile. The independent caption oracle compares its layout to
the original predicate and arithmetic, including Unicode normalization,
wrap, exact float size bits, key width/scale/part changes and the slot
bound. Actual VAB/Hangar query/scroll/resize/hover callbacks compare all
ordered vertex, label and thumbnail fields and pixels, revisions and
unchanged craft. Two focused tests passed at each of the three catalogue
sizes. All 12,000 measured A/B pairs also matched exactly.

## Measured CPU callback cost

Linux CPU3 isolated from other heavy work, one optimized no-LTO binary
with 16 codegen units, five fresh blocks, alternating order; each
case warms 24 frames and measures 120 pairs/block. Thread CPU p50/p95
in microseconds. Full CPU/wall samples and scroll-event tags in
[pairs.csv.gz](pairs.csv.gz).

| Total entries | View / workload | Fresh p50/p95 | Reused p50/p95 |
|---:|---|---:|---:|
| 113 | VAB cabin idle | 37.35/42.35 | 37.02/50.10 |
| 113 | Hangar cabin idle | 31.61/58.94 | 31.26/57.20 |
| 113 | VAB empty | 33.47/38.95 | 33.40/41.04 |
| 113 | Hangar empty | 28.52/50.86 | 28.55/33.29 |
| 369 | VAB cargo idle | 43.90/64.93 | 40.26/70.25 |
| 369 | Hangar cargo idle | 29.39/45.79 | 27.48/55.99 |
| 369 | VAB between scrolls | 32.15/63.24 | 30.23/65.64 |
| 369 | Hangar between scrolls | 39.22/64.58 | 35.36/50.79 |
| 2161 | VAB cargo idle | 31.28/71.54 | 29.01/54.11 |
| 2161 | Hangar cargo idle | 37.11/62.81 | 32.15/61.83 |
| 2161 | VAB between scrolls | 45.38/67.17 | 40.68/66.58 |
| 2161 | Hangar between scrolls | 38.58/60.55 | 33.98/57.90 |

All populated cargo warm block medians improve (about 1.9–5.0 µs,
6–13% depending on view). Stock cabin controls are essentially
neutral, empty controls noisy/neutral. The 25 actual scroll-change
frames per fixture/view are dominated by preview regeneration:
369 VAB/Hangar medians 2074.74/2720.32 → 2103.47/2742.24 µs;
2161 VAB/Hangar 2889.59/2848.53 → 2822.05/2776.54 µs.
Their block results are mixed; no cold-scroll win is claimed.

### Normalized caption String construction count

[Per-block counts](counts.csv) instrument the exact caption layout
creation and normalized owned String construction sites, not a
global allocator or total process heap. After warmup, 600 measured
cargo pairs per view:

| Total entries | Case | Fresh builds / normalized String constructions | Reused builds / normalized String constructions |
|---:|---|---:|---:|
| 369 | Cargo idle | 10,800 / 10,800 | 600 / 600 |
| 369 | Cargo scroll | 10,800 / 10,800 | 785 / 785 |
| 2161 | Cargo idle | 10,800 / 10,800 | 0 / 0 |
| 2161 | Cargo scroll | 10,800 / 10,800 | 450 / 450 |

The one oversized label in the smaller fixture is visibly drawn
through the fresh path, so it correctly accounts for 600 warm idle
constructions. The large ordinary fixture eliminates that recurring
allocation site on unchanged visible labels. Stock cabin labels
are borrowed in both paths; no normalized String constructions
in either. The cache itself retains bounded text/layout metadata
and allocates its slots once on first use. This is not a claim of
lower total retained heap size, native renderer speed or FPS.

No native screenshot/replay, real imported catalogue, physical
GPU or Windows/macOS qualification claimed. No simulation,
selection, geometry or gameplay changes.

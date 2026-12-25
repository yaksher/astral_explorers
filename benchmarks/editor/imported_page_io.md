# Imported texture-page I/O

Baseline: `78f4dda4d6e8ba8881cfa1ea470e674d99c5c039`.
The private optional civilian part catalogue is not installed here. These
measurements use the existing runtime `Assets::prepare` with generated,
valid AEM1 triangle models and distinct 512 × 512 RGBA8 pages (1 MiB each).
The cold case starts with an empty asset array. The changed-roster case
alternates an extra model sharing the first page, forcing actual texture
rebuild while retaining previous capacity. Both cases use 1, 8 and 32
distinct page names; model names are stable and sorted. This measures
generic static asset load only, not total startup, physics, rendering or
presentation FPS.

Previously, each unique page was read into a new bounded vector before
being copied into the contiguous texture array. The direct path reserves
space in that existing array, reads at most the page length into its
tail, then checks one additional byte without growing the vector.
On a short read, oversize, or I/O error the original length and prefix
are preserved. The existing messages, page-number assignment, zero
fallback, model ordering, share-by-path semantics and same-roster
no-op are unchanged. No file or model formats changed.

The [unrestricted first experiment](imported_page_io_unrestricted_pairs.csv)
was an important control: applying direct reads to every array improved
CPU p50 for cold 1/8 pages from 96.8 to 51.9 μs and 2.053 to 1.181 ms,
and changed 1/8 pages from 91.1 to 59.2 μs and 2.448 to 1.374 ms.
However, 32-page cold and changed medians regressed by 6.7% and 4.0%;
the large case was noisy. The accepted design therefore uses direct
reads only for **at most eight distinct map paths** (8 MiB). The check
uses an eight-entry stack array and returns on the ninth distinct name,
so duplicates do not turn off direct reads. Above that measured range
the old allocation/read/copy path remains unchanged. No performance
claim is made for unmeasured intermediate or larger sets.

## Reproduction

Apply just the ignored `profile_imported_page_io` diagnostic test to a
checkout of the exact baseline, leaving the asset loader unchanged. Build
each checkout with the same flags, preserve the test binary printed by
Cargo before rebuilding, and use the runner:

```sh
CARGO_PROFILE_RELEASE_DEBUG=1 cargo test --frozen --release \
    --bin astral-explorers profile_imported_page_io --no-run
python3 benchmarks/editor/compare_imported_page_io.py BEFORE AFTER \
    --pairs 5 --cpu 5 --csv /tmp/imported-page-io.csv
```

Each operation warms up, then measures 31 batches (12, 4, or 1 calls per
batch for 1, 8, or 32 pages respectively). Reported p50/p95 are batch
per-call averages, and the summary takes the median of block quantiles.
The independent expected bytes check every byte of each page and all layer
assignments, including the shared page. The unchanged-roster check
requires no new revision. All fixture files are made and removed outside
the timing. The runner interleaves baseline/candidate order and rejects
missing operations or failed assertions.

Hardware: AMD EPYC 9V74 shared cloud, Linux, Rust 1.95 release thin LTO,
debug=1, pinned CPU 5. Temporary-file warm filesystem; neither cold disk
nor native macOS/Windows I/O was measured. Other independent build workers
caused memory and I/O variability; a three-pair baseline/baseline control
showed 1-page p50 variation 7–9%, 8-page 15–26% and large cold p95 spikes
over 100 ms. Final paired timings were conducted in a separate short
window with substantially recovered available RAM.

## Final gated results

Five alternating fresh-process pairs passed the complete independent page
checks. A second three-pair same-binary control at recovered available RAM
(4.4 GiB) still showed 1-page p50 variation 7–11%, 8-page 9–25% and 32-page
3–8% between aggregate medians. Raw
[final data](imported_page_io_pairs.csv) and
[same-binary control](imported_page_io_control.csv) are retained.

CPU medians of block p50/p95, in milliseconds:

| Pages / mode | Baseline p50 | Gated p50 | Baseline p95 | Gated p95 |
| --- | ---: | ---: | ---: | ---: |
| 1 cold | 0.0801 | 0.0513 | 0.0919 | 0.0778 |
| 1 changed | 0.0772 | 0.0535 | 0.1010 | 0.0688 |
| 8 cold | 1.644 | 1.398 | 2.276 | 1.896 |
| 8 changed | 1.438 | 1.401 | 2.323 | 2.020 |
| 32 cold | 21.980 | 23.270 | 31.756 | 31.507 |
| 32 changed | 9.585 | 10.249 | 10.938 | 13.281 |

The defensible gain is **one-page loads**: cold p50 CPU −35.9% and
changed-roster −30.7%, improving in all five pairs (26–38% per-pair).
Thread CPU and wall medians closely match. The 8-page final results
are mixed (only 3/5 pairs improved), so the first experiment's large
improvement at that size is not a robust claim. The 32-page branch uses
the original read/copy implementation after the cheap distinct-name
prepass; its small median differences are within the observed controls.
These data do not support improved large-array or overall frame timing.

The focused imported asset tests passed five enabled checks (an
owner-installed catalogue test and the opt-in benchmark are ignored).
They cover malformed model data, existing shared page and picking/UV
semantics, exact prefix rollback and error classes for short, long and
missing files, correct page numbering after multiple errors, map refresh
on roster change, and distinct-name gate selection.

## Actual desktop entry point

The exact baseline and gated release desktop binaries ran on Linux SDL3
offscreen Vulkan (Mesa software driver, 4× MSAA), at 1440×900 and 120% UI
scale. The existing `tools/preview_fixture.py` supplies a valid textured
civilian parcel and a malformed neighbor. Two additional copies of the
same fixture use 1,048,575 and 1,048,577 byte texture files respectively.

```sh
python3 tools/preview_fixture.py /tmp/asset-fixture
ASTRAL_KSP_PARTS=/tmp/asset-fixture/parts.toml \
  ASTRAL_EXPLORERS_UI_SCALE=120 ASTRAL_EXPLORERS_RECORD_FRAME=parcel.kfr \
  astral-explorers --capture parcel.png bay --find Preview --hover-preview 82 150 1.5
# For the malformed model, hover at 150 150 instead. For invalid textures,
# repeat at 82 150 with fixture copies whose models/42.rgba are one byte
# short or long. For a stock control unset ASTRAL_KSP_PARTS and --find Helio.
astral-explorers --replay-frame parcel.kfr replay.png
cmp parcel.png replay.png
```

Five capture pairs (valid parcel, malformed model, short texture,
oversized texture, stock Helio) matched every KFR and PNG byte against
the exact baseline. Fresh-process candidate replay of each of the four
import-based baseline KFRs matched its PNG. Short/oversized texture
stderr logs also matched exactly (size error vs read error). Four
preview tests and nine catalogue tests passed, with one opt-in catalogue
timing test ignored. Native Mac/Windows, physical display/GPU performance,
and a real owner-installed catalogue remain unverified.

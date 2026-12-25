# Static byte arrays in KFR v6

Baseline: `78f4dda4d6e8ba8881cfa1ea470e674d99c5c039` (no dependency on
the preceding imported texture I/O experiment). The frame format stores
RGBA8 albedo and thumbnail pages as byte counts followed by bytes. The
generic field codec previously visited each individual byte. The
candidate uses reserved, bounded slice copies for **u8 batches only**.
Other typed records retain the existing fieldwise little-endian codec;
no layout, CRC, validation, allocation limit or error order changes.
No unsafe cast or new dependency is used.

## Workload and procedure

The two input KFR files are real 1440 × 900 Linux Vulkan captures produced
by the exact baseline CLI with 120% UI scale. One is the stock Helio
catalogue hover; one is the existing generated textured civilian parcel
fixture. Create them using the baseline executable:

```sh
python3 tools/preview_fixture.py /tmp/asset-fixture
ASTRAL_EXPLORERS_UI_SCALE=120 ASTRAL_EXPLORERS_RECORD_FRAME=stock.kfr \
  astral-explorers --capture stock.png bay --find Helio --hover-preview 82 150 1.5
ASTRAL_KSP_PARTS=/tmp/asset-fixture/parts.toml \
  ASTRAL_EXPLORERS_UI_SCALE=120 ASTRAL_EXPLORERS_RECORD_FRAME=parcel.kfr \
  astral-explorers --capture parcel.png bay --find Preview --hover-preview 82 150 1.5
```

The headless diagnostic first re-encodes these exact input files and
asserts unchanged complete bytes. It also extends the parcel's static
pixel arrays with copies of one of its existing pages, retaining every
active page and descriptor. These extra pages are valid, unreferenced
stress data: no added draws, geometry or changed image is implied.
They isolate storage scaling for plausible larger imported texture
and thumbnail arrays.

| Case | KFR bytes | Albedo bytes | Thumbnail bytes |
| --- | ---: | ---: | ---: |
| Stock | 1,517,772 | 0 | 65,536 |
| Parcel | 1,588,920 | 0 | 131,072 |
| 8 thumbnail | 1,982,136 | 0 | 524,288 |
| 32 thumbnail | 3,555,000 | 0 | 2,097,152 |
| 8 albedo + 32 thumbnail | 11,943,608 | 8,388,608 | 2,097,152 |

For each case the diagnostic verifies complete decoded state equality
and exact original input bytes where applicable, writes a separate KFR
file, and measures `RecordedFrame::encode`, `decode` and actual file
`load`. It warms up each operation and reports per-call batch CPU and
wall time quantiles from 31 batches (4 calls per batch below 2 MiB, one
otherwise).

Build the headless release example in both the baseline checkout (copy
only `examples/frame_byte_io.rs` into it, leaving the codec untouched)
and the candidate checkout, preserving the baseline executable:

```sh
CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --frozen --release \
  --no-default-features --example frame_byte_io
python3 benchmarks/frame/compare_frame_byte_io.py BEFORE AFTER \
  stock.kfr parcel.kfr --pairs 5 --cpu 5 --csv /tmp/frame-byte-io.csv
```

The runner alternates order across fresh-process pairs and compares all five
complete KFRs byte-for-byte before reporting statistics, then removes its
private temporary files. It reports the median of the block quantiles.
This measures the CPU codec plus warm local file loading, not GPU upload,
presentation, total capture time, cold storage, or ordinary gameplay FPS.

## Results

AMD EPYC 9V74 shared Linux cloud, Rust 1.95 release thin LTO with debug=1,
CPU affinity 5. Two alternating [same-binary control pairs](frame_byte_io_control.csv)
showed aggregate p50 variation roughly 0.5–19%, with considerable large-file
p95 variability. Five subsequent [baseline/candidate pairs](frame_byte_io_pairs.csv)
ran with 3.4–3.9 GiB available RAM. All five complete KFR files matched in
every pair, including the two unmodified game captures. CPU medians of block
p50/p95, in milliseconds:

| Workload | Baseline p50 | Candidate p50 | Baseline p95 | Candidate p95 |
| --- | ---: | ---: | ---: | ---: |
| albedo8 thumb32 decode | 22.082 | 8.193 | 31.585 | 9.618 |
| albedo8 thumb32 encode | 12.737 | 8.659 | 17.910 | 9.257 |
| albedo8 thumb32 load | 25.804 | 10.464 | 29.515 | 12.389 |
| parcel decode | 1.809 | 1.371 | 2.528 | 1.540 |
| parcel encode | 1.539 | 1.274 | 1.678 | 1.420 |
| parcel load | 1.959 | 1.536 | 2.290 | 1.834 |
| stock decode | 1.652 | 1.343 | 1.787 | 1.553 |
| stock encode | 1.487 | 1.255 | 1.548 | 1.558 |
| stock load | 1.958 | 1.489 | 2.102 | 2.644 |
| thumb32 decode | 6.103 | 2.422 | 6.423 | 2.969 |
| thumb32 encode | 3.569 | 2.328 | 4.851 | 3.041 |
| thumb32 load | 7.175 | 2.862 | 7.982 | 3.218 |
| thumb8 decode | 2.479 | 1.770 | 2.742 | 1.944 |
| thumb8 encode | 1.889 | 1.535 | 2.097 | 2.417 |
| thumb8 load | 2.796 | 1.857 | 3.072 | 2.200 |

Stock KFR decode and file load CPU p50 improved 18.7% and 23.9%, and
parcel decode/load improved 24.2% and 21.6%; all five pairs improved
for each. Stock and parcel encode were mixed in individual pairs.
The 32-thumbnail case reduced encode/decode/load medians by
34.8% / 60.3% / 60.1%, and the 8-albedo + 32-thumbnail case reduced them
by 32.0% / 62.9% / 59.4%, with every paired block faster for all six.
These are codec and warm-file results; the larger arrays are synthetic
stress data, not additional realtime scene work. Wall medians closely
follow CPU medians, but stock load and 8-thumbnail encode p95 were noisy
and show no reliable tail improvement.

## Actual CLI and error qualification

The optimized and exact baseline release desktop CLIs ran on Linux SDL3
offscreen Vulkan software rendering at 1440 × 900, 120% UI scale and
4× MSAA. Fresh stock and imported-parcel captures matched both baseline
KFR and PNG bytes. The new executable replayed the two original KFRs
to the exact same PNGs in separate processes. Both executables replayed
the enlarged 32-thumbnail and 8-albedo/32-thumbnail files to the exact
same PNGs, also matching the original parcel image (the added data is
unreferenced).

Three independently CRC-repaired malformed copies of the original
parcel record preserve all preceding fields but change the final
thumbnail pixel batch: count one larger than available data; one byte
short with the count reduced accordingly; and count `u32::MAX`.
The baseline and candidate reject all three actual `--replay-frame`
requests with identical stderr and exit status 1, producing no PNG.
The first and third report a truncated frame batch; the second an
invalid thumbnail batch. An independent unit test also checks raw byte
counts 0, 1, 255, 256, 65,536 and 1,048,576, exact suffix preservation,
and missing/truncated-count diagnostics. The focused release headless
unit tests passed all four filters: static pixel byte batches,
fixed record byte offsets/float bits, texture-layer validation,
and thumbnail page sharing/shape order.

No real owner-installed local catalogue, native macOS/Windows,
discrete GPU, physical display, or cold-disk timing was qualified.

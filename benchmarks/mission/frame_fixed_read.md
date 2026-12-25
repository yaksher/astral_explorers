# Fixed-size KFR record decoding, pass 10

Exact performance baseline `e9fcd021eb2079a9f1ab3dcae69f759acb72b1fe`. Previous checksum, static pixel byte-array, and host changes are already in that baseline; this incremental change is not a repeat of their gains. The fieldwise format remains KFR v6. The caller already checks `count <= remaining_bytes / size_of::<T>()` and fallible allocation before batch decode. Concrete `record!` batches now give each original LE `Field::read` a fixed-size array slice, specializing its offsets and leaving the same following batch. The original default array/scalar paths and bulk pixels remain unchanged. No native reinterpret cast, padding, endian dependence, changed error ordering, renderer geometry, output validation or wire format.

## Actual release file loader and decoder

Linux x86-64 Rust 1.95, desktop release/thin LTO/debug=1, pinned CPU5, exact matching baseline and candidate libraries. The same `examples/frame_fixed_io.rs` verifies `RecordedFrame::load` and `decode` agree, and re-encoding equals every original file byte. Five separate paired interleaved processes (alternate order), 31 per-process repeated blocks plus three warmups; p50/p95 thread CPU per operation. For reproduction copy the example into the baseline checkout, `cargo build --frozen --release --lib` with identical release settings and link each driver with `rustc --edition 2024 -O` against the corresponding rlib, dependency paths and native libs. Preserve both drivers and run `taskset -c 5 DRIVER STOCK.kfr PARCEL.kfr FLIGHT.kfr STRUTS.kfr` alternating order. Raw [pairs](frame_fixed_pairs.csv) include all latency tails. These are actual previously captured ordinary stock assembly, imported parcel assembly, flight and braced assembly files (not synthetic geometry). Regenerate comparable files with the CLI's `--capture` in matched scenarios and `ASTRAL_EXPLORERS_RECORD_FRAME`.

| file | bytes | decode p50 before→after (ms) | load p50 before→after (ms) |
|---|---:|---:|---:|
| stock | 1,517,772 | 0.814→0.625 (−23.2%) | 0.906→0.770 (−15.0%) |
| parcel | 1,588,920 | 0.832→0.652 (−21.6%) | 0.932→0.727 (−22.0%) |
| flight | 7,932,896 | 4.062→3.130 (−22.9%) | 5.637→4.627 (−17.9%) |
| struts | 1,057,652 | 0.584→0.448 (−23.3%) | 0.661→0.513 (−22.3%) |

Every one of the 20 decode and 20 load median pairs improved. Median-of-p95 decode improved 6.5–33.9% (4–5/5 paired signs); load p95 improved 34.4% parcel and 30.5% struts (all 5), stock regressed 49.1% and flight improved just 0.9% (2/5 paired signs with extreme scheduling tails). No tail or full frame-rate guarantee.

SHA256 exact fixtures for historical data (stored outside repo):
- stock `c5e90a6fdeb0f0922bbfa564e7734abbf19627e1d6fa8bdc8e3a0b35e56955ac`
- parcel `b9bc619e629b0f17eebca68788df4e37d978a0a61b2849ed4c359903a8c2b686`
- flight `7592f4feaaf519a6ac378e353c5013c78b36defcb379ea035b4be4cabe2d3619`
- struts `dbab6cb30a0547eca0242938ccc70161f5340ffb8c82b860ee543a85691dce06`

## Independent narrow probe and rejected alternative

`ASTRAL_CPU=5 python3 benchmarks/mission/frame_fixed_probe.py FILE...` extracts the exact baseline decoder and checksum into an independent Rust executable alongside the fixed-record candidate, compares exact re-encoded files and uses five alternating pairs. All 20 candidate medians improved ~25–30% in this standalone experiment; not used as the release claim. `--generic-rejected` instead uses the slower generic `chunks_exact` default; all 20 paired medians regressed, especially flight by 13–24%. Both raw series retained (`frame_fixed_raw.txt`, `frame_fixed_generic_rejected.txt`).

## Native correctness

Full candidate desktop CLI and release library build passed. The preserved `72e4b44` production-compatible prior CLI is a separate replay correctness oracle (identical native host, platform, main and KFR code to exact performance base; intervening CRC improvements preserve bytes). It is **not** the timing baseline. With Linux software Vulkan, SDL offscreen, llvmpipe, 4× MSAA, `ASTRAL_EXPLORERS_VERIFY_REPLAY=2`, both CLI builds used `--replay-frame INPUT.kfr OUTPUT.png` for all four actual KFRs. Each verified two identical native replay frames and all four paired complete PNGs were byte-identical. Additionally eight bad inputs from actual stock KFR (unknown version, nonfinite header, oversized count, nonfinite shape, truncated count, truncated payload, trailing byte, wrong checksum) were rejected by both with byte-identical stderr and no PNG output. For the mutations except wrong checksum, recompute standard IEEE CRC32 using Python `zlib.crc32` and little-endian u32. Offsets of mutations are version 0, header float 12, shape count 404, shape float 408; truncate payload before CRC to 405 or 430 bytes, or append one byte before CRC. See [`frame_fixed_native.txt`](frame_fixed_native.txt).

Nine isolated exact source tests passed, including the new per-record arbitrary bit pattern scalar oracle, fixed offsets and signed-zero bits, invalid ranges, truncated batches, checksum, nonfinite checks, pose and pixel bounds. This harness compiled exact current `src/render.rs`, `src/render_tests.rs` and the extracted exact CRC implementation with `rustc --test -C opt-level=1`, rather than invoking the whole Cargo test suite. See [`frame_fixed_oracle.txt`](frame_fixed_oracle.txt). Native macOS, Windows and discrete GPU remain unmeasured.

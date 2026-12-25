# Parallel portable IEEE CRC for saved data

Exact prerequisite: `6e24dbd1ad47974112a9923daf2ff4bb4a7c1c85`.
This is an incremental software checksum-throughput improvement, not
the previous slicing-by-eight table change. The rejected eighth-pass
file-length reserve probe found that raw slot reads are small compared
with checking both large saved-world envelopes. For the 5.58 MB fleet
payload, checking the two rotating slots costs roughly 8.8–9.1 ms in
the existing storage path; reading either slot alone costs about
0.3 ms. A faster exact checksum is the material opportunity.

## Exact method

The reflected IEEE CRC recurrence (polynomial `0xedb88320`) is linear
in the uncomplemented state. If A and B are byte strings, then

```text
update(c, A || B) = advance(update(c, A), len(B)) XOR update(0, B)
```

where advance applies the same recurrence to that many zero bytes.
The immutable binary matrices for 1, 2, 4, ... zero-byte advances
are derived from the bit recurrence and squared by composition.
Four contiguous equal whole-word runs independently use the existing
slicing-by-eight table; the first begins at the supplied state and
the other three begin at zero. Fold those states together in stream
order using the exact linear identity, and pass the remaining bytes
to the old scalar tail. This works for arbitrary initial and segmented
states (the KMS header/payload path calls the update more than once).
No new wire/file layout, checksum polynomial, validation, dependency,
or unsafe memory operation. ARM's existing hardware-CRC implementation
and software buffers below 1 KiB retain their previous path.

## Diagnostic selection

The standalone [raw probe](crc_parallel_probe.rs) compares the old
single slicing-by-eight chain, a wider slicing-by-16 table, and four
independent slicing-by-eight chains with the exact combine. It first
asserts agreement with an independent bitwise reference for varying
alignments, lengths, initial states and split updates. Its inputs
are real valid KMS files from the suspended-world workload described
below. Build with Rust 1.95 release optimization:

```sh
rustc --edition 2024 -O benchmarks/mission/crc_parallel_probe.rs \
    -o /tmp/crc-parallel-probe
taskset -c 5 /tmp/crc-parallel-probe single-even-0.kms pods2048-even-0.kms
```

[Raw output](crc_parallel_raw.txt) and [median summary](crc_parallel_raw_summary.txt)
record the five alternating blocks on AMD EPYC 9V74, pinned CPU5.
The four-lane variant improves all five blocks at 1 KiB and larger;
the conservative cutoff deliberately retains the small path.
For the actual 76,990-byte slot the old CPU p50 of 37.95 μs becomes
17.94 μs (2.12×), and for the actual 5,582,317-byte slot the median
3.014 ms becomes 1.332 ms (2.26×). Slicing-by-16 improves only
1.26–1.33× at these sizes, so it is not shipped. All probe CRCs
match exactly, including known vectors, independent seed and split
tests. These are raw checksum timings, not total load times.

## Actual rotating-slot storage and restoration

The [headless driver](../../examples/kms_slot_read.rs) creates valid
suspended civilian fleets (1 stock craft and 128, 512, 2,048 total
vessels, additional single pods) using the existing session API and
no timed simulation steps. It publishes each real snapshot in the
saved-world KMW envelope through the production CheckpointStore.
The storage-only operation opens the actual lock, reads and checksums
both rotating slots, and returns the selected byte count. Full
restore uses the same path plus the actual Session snapshot decoder
and saved-world eligibility checks. Both latest-generation parities
are measured: generation 2 has slot 0 newer, generation 3 slot 1 newer.
Every restored session re-encodes to the exact original KSS, and all
20 complete KSS/KMS files are compared between builds on every pair.
The serializer and on-disk format are not changed.

The measured driver in both versions was linked using identical
`rustc --edition 2024 -O` flags to the non-test desktop release
library at the exact prerequisite/candidate respectively. That
library was built by Cargo with default features, thin LTO and
`CARGO_PROFILE_RELEASE_DEBUG=1`. The baseline rlib was the exact
non-test library already built for the preceding saved-design desktop
release benchmark; the candidate used the same release profile
and features. To reproduce using the same library/driver setup:

```sh
CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --frozen --release --lib
# Supply the native library path if using a nonstandard SDK prefix.
rustc --edition 2024 -O examples/kms_slot_read.rs \
  -L dependency=target/release/deps -L native="$ASTRAL_DEPS_LIBDIR" \
  --extern astral_explorers=target/release/libastral_explorers.rlib \
  -o /tmp/kms-slot-read
# Preserve BEFORE and AFTER from the respective checkouts.
python3 benchmarks/mission/compare_kms_slot_read.py BEFORE AFTER \
  --pairs 5 --cpu 5 --csv /tmp/crc-kms-pairs.csv
```

Alternatively build the example with matching Cargo release flags in
both checkouts. The benchmark uses 31 warm batches per operation
(eight storage calls in a small-file batch, otherwise one; one full
restore per batch). Fixtures, serialization, publication, generation
changes and file/state checks run outside timing. Temporary-file
storage, not slow durable disks or gameplay/frame rate.

| Fleet | KMW payload bytes |
| --- | ---: |
| Single | 76,974 |
| Pods128 | 418,369 |
| Pods512 | 1,450,949 |
| Pods2048 | 5,582,301 |

Two [baseline/baseline control pairs](crc_parallel_kms_control.csv)
and five [baseline/candidate pairs](crc_parallel_kms_pairs.csv)
matched every complete saved file (100 final comparisons). CPU
medians of block p50/p95 in milliseconds:

| Operation | Baseline p50 | Candidate p50 | Baseline p95 | Candidate p95 |
| --- | ---: | ---: | ---: | ---: |
| pods128 even restore | 1.008 | 0.785 | 1.213 | 1.079 |
| pods128 even storage | 0.489 | 0.269 | 0.581 | 0.392 |
| pods128 odd restore | 1.337 | 1.182 | 1.577 | 1.717 |
| pods128 odd storage | 0.495 | 0.269 | 0.583 | 0.422 |
| pods2048 even restore | 21.913 | 17.806 | 27.166 | 26.180 |
| pods2048 even storage | 9.197 | 7.255 | 10.165 | 9.522 |
| pods2048 odd restore | 31.083 | 26.787 | 39.425 | 44.611 |
| pods2048 odd storage | 9.237 | 5.563 | 12.671 | 6.096 |
| pods512 even restore | 4.527 | 4.162 | 6.285 | 6.062 |
| pods512 even storage | 1.901 | 1.043 | 2.060 | 1.389 |
| pods512 odd restore | 6.587 | 4.776 | 8.286 | 6.556 |
| pods512 odd storage | 1.925 | 1.013 | 2.196 | 1.515 |
| single even restore | 0.123 | 0.081 | 0.170 | 0.151 |
| single even storage | 0.101 | 0.052 | 0.126 | 0.075 |
| single odd restore | 0.119 | 0.077 | 0.153 | 0.157 |
| single odd storage | 0.098 | 0.052 | 0.111 | 0.063 |

All 40 individual storage case/parity pairs improve. Storage p50
falls 47–49% for a single craft, 45–46% for 128 vessels, 45–47%
for 512, and 21–40% for 2,048 (depending on latest-slot parity).
The full restore median also improves 34–35% for a single craft,
12–22% for 128, 8–27% for 512, and 14–19% for 2,048. Full restore
includes substantially more data decoding and shows some noisy
individual regressions/p95 tails; the robust claim is the
storage/checksum path, not every full-restore tail. The same-binary
controls illustrate this variability, especially the larger
deserialization workloads.

No native macOS/Windows run, ARM fallback/hardware timing, discrete
GPU or physical display, or slow durable-disk timing was qualified.
The unchanged ARM code and portable software path preserve the same
format on those targets.

## Production correctness checks

The optimized headless dev/test build (O1, no LTO) passed 13 focused
T09 checkpoint tests: known IEEE vectors, independent bitwise lengths
and alignments (including 1 MiB), the new arbitrary-seed and split
boundary oracle across the 1 KiB threshold, segmented CRC/write
readback, damage fallback, generation/order and capacity guards, and
track checkpoint round-trip/invalid-record checks. The separate KMR
corruption/size/order test and four KFR fixed-offset/static-byte/
texture-layer/thumbnail tests also passed (18 total). No existing
checksum or file-format check was removed or weakened.

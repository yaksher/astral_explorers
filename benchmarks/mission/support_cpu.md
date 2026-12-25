# CPU support path: checkpoint and recording checksums

## Workload and procedure

The library-test harness in `support_cpu.rs` profiles ordinary CPU support
operations independently of the renderer, authoritative integration and
worker scheduling. It records the thread CPU and elapsed wall clocks for 31
batches per operation (one warmup batch first). A p95 here is a quantile of
batch-average operation times, not a frame-time or individual-call p95.
The paired track record (15,226 bytes) is an actual `Road::paired()`
checkpoint. The short KMR is a parked stock craft (216 bytes); the long KMR
(106,712 bytes) is a *controlled stress case*, 8,192 ordinary throttle
edges while parked, not a claim about typical flight log sizes. Recording
decode validates the tape rather than integrating it. Track publish and
restore use actual locked, rotating KMS storage, sync/readback, and the
Road decoder, on a local temporary directory. Restore includes the exact
payload comparison. The snapshot clone is a negative control.

Build both executables from the same source revision and stock fixtures.
The archived Linux results used `a64eefc` (recording model 185). The
integration check used `bc30ea8` (model 187). Mixing these revisions
changes the recording header even when the checksum implementation agrees.

Start with two copies of the chosen revision and apply the checksum
commit to both to share the test harness and thread clock. In the
baseline only, restore `src/checkpoint.rs` from the chosen pre-change
revision, then insert this test-only module after `mod tests;` in that file.

```rust
#[cfg(test)]
#[path = "../benchmarks/mission/support_cpu.rs"]
mod support_cpu;
```

On AArch64 with hardware CRC enabled, set
`export RUSTFLAGS='-C target-feature=-crc'` in both builds to exercise the
portable code. In each checkout run the following command and preserve
the test executable printed by Cargo.

```sh
CARGO_PROFILE_RELEASE_DEBUG=1 cargo test --frozen --release --no-default-features --lib support_cpu_profile --no-run
```

Run the comparison from the candidate checkout. Omit `--cpu 6` outside
Linux or choose an idle CPU allowed by `taskset`.

```sh
python3 benchmarks/mission/compare_support.py BEFORE_TEST AFTER_TEST --pairs 5 --cpu 6 --csv target/support_cpu_pairs.csv
```

The Python driver alternates the order of independent process blocks and
compares the complete track record, short and long KMR and both KMS slots
byte-for-byte in every pair. It emits the median of the block p50 and
p95 times, separately for thread CPU and wall. It fails on any changed
serialized bytes. The committed [raw pairs](support_cpu_pairs.csv) were
recorded on Linux x86-64, AMD EPYC 9V74 virtual CPU, Rust 1.95.0, with
the test on CPU6. Other build processes used other cores; shared CPU
frequency/cache/resource effects remain. The temporary directory was
tmpfs, not a durable-disk throughput test. SHA-256 of the measured lib-test
executables: before `a3908b20d1b7bd5f73effc6479e6fdb12bbeb133f88e63521f9d2c72b95aa598`,
after `52ec16e09b506f55bdbbb889d1207a65d922bdb0ea9c99173e3d89b927a6c36c`.

## Observed support cost and change

In baseline pair 0, thread CPU p50 was 80.771 µs for the track CRC and
544.286 µs for the long tape CRC. Track restore took 183.466 µs, track
publish 319.022 µs, long tape decode 664.013 µs and the snapshot clone
0.642 µs. The repeated bit-at-a-time reflected IEEE CRC
was therefore the dominant measured hot loop on these storage/tape
operations. The portable implementation now uses eight immutable
256-entry lookup slices (8 KiB read-only) to evaluate eight stream bytes
per iteration, with explicit little-endian byte order and the same
polynomial, starting value and final complement. It does not allocate.
There is no use of CRC32C. The previous compile-time aarch64 CRC hardware
branch and short tail are unchanged. KMS, KMR, KFR and LAN checksum bytes
are unchanged; this is not a new format or protocol.

Five paired release blocks (median of block quantiles, µs, thread CPU):

| Operation | Before p50 | After p50 | Before p95 | After p95 | p50 speedup |
|---|---:|---:|---:|---:|---:|
| CRC, actual track | 78.567 | 8.255 | 85.522 | 9.688 | 9.52× |
| CRC, long tape | 546.883 | 55.710 | 678.547 | 73.154 | 9.82× |
| KMS track publish | 317.480 | 66.688 | 407.183 | 119.627 | 4.76× |
| KMS track restore | 185.431 | 35.908 | 192.116 | 45.451 | 5.16× |
| KMR long encode | 554.727 | 62.312 | 617.622 | 75.060 | 8.90× |
| KMR long decode | 666.832 | 180.770 | 785.721 | 198.474 | 3.69× |
| KMR short decode | 6.868 | 4.494 | 8.280 | 7.365 | 1.53× |
| Snapshot control | 0.941 | 0.658 | 1.185 | 0.904 | (no causal claim) |

Wall medians and p95 are in the CSV; for example track publish wall p50
317.082→66.479 µs and p95 407.456→119.117 µs. The snapshot path was not
changed, so its variation demonstrates possible timing noise, especially
for short calls. A two-pair before/before control produced exact files
and comparable timings, with normal between-process variation. The large
CRC and storage improvements exceed that variation. No extrapolation to
cold replay integration time, GPU production FPS, scheduling latency,
native Windows/macOS or hardware ARM performance.

## Format and user path verification

The independent scalar bitwise reference test covers all 16 alignments,
lengths 0–256, further tails around 1 KiB and 4 KiB and 1 MiB; previous
zlib/standard known vectors are also unchanged. The optimized release
library binary passed 25 `t09_` tests, 23 `t10_` tests including real
four-pilot loopback, and `t08_record_matches_fixed_byte_offsets_and_retains_float_bits`.

A release desktop candidate built successfully. The renderer worker's
before executable was based on a64eefc with opt-in diagnostic changes only;
no new diagnostics were enabled. For each executable in the same working
directory, run the following with distinct empty OUT directories and the
same Vulkan software driver / display size:

```sh
mkdir -p "$OUT"
ASTRAL_EXPLORERS_RECORD_FRAME="$OUT/flight.kfr" "$GAME" --capture "$OUT/flight.png" recording benchmarks/mission/lune.kmr --tick 0 --save-flight "$OUT/save"
ASTRAL_EXPLORERS_RECORD_FRAME="$OUT/reload.kfr" "$GAME" --capture "$OUT/reload.png" saved-flight "$OUT/save"
```

The before and after `flight.kfr` (7,698,768 bytes), `flight.png`,
`reload.kfr`, `reload.png`, and `save/1.kms` (1,890 bytes) were each
exactly identical using Mesa llvmpipe offscreen, default 1440 × 900 4×
MSAA, and one CPU. Replaying the before KFR with the candidate via
`--replay-frame` also reproduced the original PNG byte-for-byte.
The before desktop executable SHA-256 was
`ce4543a0fe2034011ee88e9d3136d16b5c3cecba18d59f75c3e7c84333c902d6`;
the candidate was `147e13e9152100064bfcd6d92ad83257f92ac4fbccdeb2f60016e01595b861fb`.
No end-to-end desktop timing improvement is claimed from these image
correctness checks. Native hardware/Windows/AppKit execution remains
unqualified.

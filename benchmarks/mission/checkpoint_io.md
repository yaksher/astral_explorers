# Rotating checkpoint publication: bounded staging for large records

## Scope of the recorded measurements

The measurements and CLI compatibility checks below are historical
before/after results against fd0367d. On later direct-save builds
(3e5fb9d and successors), KFS v16 contains suspended state without a
KMR log; KMC cache files are no longer used. The storage envelope and
bounded staging still apply. The benchmark now explicitly opts into
recording with `Session::recorded` so its synthetic valid KMR stress
cases remain runnable. Do not interpret the historical KMC comparisons,
file sizes or timings as measurements of the later direct-save build.

## Profile and selection

At `fd0367d4d12f4af1aaa951d97fda10d9e189d928`, the portable CRC improvement
was already merged. The next storage pilot timed the actual
`CheckpointStore::publish/restore` path with the existing paired-road
checkpoint (15,226 bytes), and valid KMR recordings with 8,192 and 131,072
ordinary parked throttle edges (106,712 and 1,704,152 bytes). The latter
two are controlled input-log stress cases, not typical mission logs.
The track and KMR cases use their real decoders as the validator. The
large I/O-only case checks every byte of that same real KMR payload
instead of decoding it, to isolate the storage envelope from replay
validation. The store is initialized with two rotating generations.

In the first baseline block, thread-CPU p50 was 83.8 µs for track publish,
0.645 ms for medium recording publish, 14.06 ms for large recording
publish, 8.78 ms for the large I/O-only publish, and 4.08 ms for the
large I/O-only restore. The old writer made the full envelope in one
heap vector, then read back the full envelope into a second heap vector,
even though it already owned the caller's payload.

## Change

For payloads at least 256 KiB, calculate exactly the same reflected IEEE
CRC-32 by advancing its uncomplemented state through the stack header
and borrowed payload. Write header/payload/trailer with a vectored
whole-write loop, sync the file, then independently read and compare the
entire staged stream plus a one-byte trailing-data probe using one
64 KiB stack buffer. Retry interrupted reads/writes and handle partial
writes; even an early readback mismatch cannot hide an I/O error in
later bytes. Close and rename only after successful verification.
The existing two-slot selection, validation, locking, sync/rename,
cache write, wire formats and previously merged CRC algorithm are
unchanged.

In the old *staging/readback phase*, two envelope vectors coexist
(>= 3,408,336 requested heap bytes for the 1,704,152-byte payload).
The large path eliminates both payload-sized heap vectors; its readback
workspace is fixed at 64 KiB, plus the small header/trailer/IoSlice
descriptors. That is a bound on this phase's explicit buffers, not a
measurement of total peak RSS: slot selection and decoding may still
hold substantial buffers.

An initial prototype used the bounded write/read path at all sizes
(16 KiB workspace). Five pairs showed large I/O-only CPU p50
7.532→6.264 ms, but track and 106 KiB publish p50 regressed 11.7% and
6.4%. Accordingly the final version retains the original contiguous
path below the conservative 256 KiB threshold and uses 64 KiB for
the large readback chunks. No claim that 256 KiB is the optimum
crossover across filesystems.

## Reproduce

For a fresh comparison of the direct-save builds, check out `7d134d1`
as the baseline and copy only `benchmarks/mission/support_cpu.rs` from
the candidate into it. Keep the same diagnostic in both builds. To repeat
the historical comparison on `fd0367d`, apply the staging change to a
second copy of that revision and use `Session::new` in place of both
`Session::recorded` calls in both copies of the diagnostic. Recording
was automatic on that revision. Preserve each test executable separately.
Omit `--cpu 5` on systems without `taskset`, including macOS.

```sh
CARGO_PROFILE_RELEASE_DEBUG=1 cargo test --frozen --release --no-default-features --lib checkpoint_io_profile --no-run
python3 benchmarks/mission/compare_support.py BEFORE_TEST AFTER_TEST --pairs 5 --cpu 5 --test checkpoint_io_profile --csv target/checkpoint_io_pairs.csv
```

The comparator alternates order by process pair and demands exact byte
equality of the three input records and both final KMS slots in each
of the four storage families. Each process measures 31 single-operation
samples plus one warmup. CPU and wall p50/p95 are measured separately,
and the reported values are medians of the five process-block quantiles.
Linux x86-64, AMD EPYC 9V74 virtual CPU, Rust 1.95.0, fixed CPU 5;
other processes built on other cores, and shared caches, frequency and
scheduler effects remain. The store was on tmpfs, not a test of actual
durable storage bandwidth. Test binaries' SHA-256:
before `a1f8f43156ffb43d17e1d773941d0cb1f6ac0f749e02aa0d348017a7f225627e`,
after `f2cdb22ebd006f882c9b7632862bd0fe2af70372bd791875ce22b035e7389160`.

## Results

Five exact serialized file pairs, thread CPU in ms (see
[raw CSV](checkpoint_io_pairs.csv) for all samples and wall quantiles):

| Operation | Before p50 | After p50 | Before p95 | After p95 |
|---|---:|---:|---:|---:|
| Large I/O-only publish | 7.646 | 5.998 | 9.710 | 8.016 |
| Large KMR-validated publish | 14.559 | 13.215 | 18.714 | 20.372 |
| Large I/O-only restore (control) | 4.370 | 3.847 | 5.004 | 4.711 |
| Large KMR restore (control) | 7.285 | 7.181 | 8.643 | 9.206 |
| Medium KMR publish (small path) | 0.654 | 0.615 | 0.764 | 0.801 |
| Medium KMR restore (control) | 0.331 | 0.319 | 0.371 | 0.413 |
| Track publish (small path) | 0.071 | 0.070 | 0.156 | 0.148 |
| Track restore (control) | 0.033 | 0.033 | 0.044 | 0.056 |

The targeted large storage-only median improved 21.6% and its p95
improved 17.5%. The corresponding wall p50/p95 were
7.657/9.723 → 5.996/8.032 ms. Full large validation p50 improved 9.2%,
while p95 was 8.9% worse: do not infer a tail improvement when tape
validation and the noisy environment dominate. A two-pair before/before
control showed 11% spread in large I/O-only median and substantially
more in several tails. The unchanged restore/small-path numbers and
the three-pair original support profile control illustrate that noise;
raw CRC p50 varied by less than 1% in that control. No causal restore
throughput gain is claimed. These are a bounded pilot, not the full
30-pair performance qualification or a presentation improvement.

## Correctness and actual game path

Final release library suites: 27 `t09_`, 2 `recording::cache::tests`
and 23 `t10_` checks passed. The new tests compare contiguous and segmented
CRC/envelopes for zero, short, unaligned, and scratch-boundary lengths,
reject truncation/trailing bytes/corruption, and exercise simulated
partial and interrupted I/O plus error propagation after a mismatch.
Existing torn-record fallback, generation and cache checks still pass.

The actual release CLI baseline was built at fd0367d with
`civilian-profile`, as was the candidate. Their SHA-256s:
before `0359bc14568b21e79fc2e13abace8797f7c56f5367249c1afeef7a28f4af82a7`,
after `e4c45176d038867acf16fc3bdb6c77e6669cf121a536f477aa382a55d5359baf`.
On the same Linux Mesa llvmpipe offscreen 1440×900 4× MSAA configuration,
the final candidate captured the stock lunar mission at tick 100 and
produced exactly the baseline 4,638-byte KMS, 78,246-byte KMC, KFR and PNG.
The 131,072-edge stress KMR was used for the actual large game path
below (not just the storage-only microbenchmark). To recreate the KMR:

```sh
ASTRAL_SUPPORT_BENCH_OUT="$INPUT" BEFORE_TEST checkpoint_io_profile --ignored --nocapture --test-threads=1
```

For each CLI version with empty OUT directories:

```sh
mkdir -p "$OUT"
ASTRAL_EXPLORERS_RECORD_FRAME="$OUT/flight.kfr" "$GAME" --capture "$OUT/flight.png" recording "$INPUT/large.kmr" --tick 0 --save-flight "$OUT/save"
ASTRAL_EXPLORERS_RECORD_FRAME="$OUT/reload.kfr" "$GAME" --capture "$OUT/reload.png" saved-flight "$OUT/save"
```

The final 1,705,809-byte KMS (which takes the large staging branch),
KMC, both KFRs (7,634,688 bytes each) and both PNGs were byte-identical.
Loading the **baseline KMS alone** into an empty directory with the
candidate also gave the original KFR/PNG and regenerated the identical
KMC. `--replay-frame` of the baseline KFR reproduced the PNG exactly.
No actual game frame latency, durable device performance, native
Windows/macOS, or power-loss durability qualification is inferred from
these checks.

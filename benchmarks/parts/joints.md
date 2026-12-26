# Joint travel in the builder

The [preview](../../src/drive_sweep.rs) can reject a fixed piece when a
plane across the bearing separates it from the moving piece for the
entire stroke. A touching bearing may need a closer check. The new
check bounds the motion between poses. The old one tested every
0.5% of travel until separation.

## Cost of checking one selection

On an M3 Max with macOS 27.2.1 and Rust 1.95, the complete
`JointTravel::check` ran faster on all four selections. The existing
[elbow](../../examples/elbow-fit.craft) still stops at 23.488% with a
mark on the Eagle. The three
[Inspection Arm](../../examples/inspection-arm.craft) drives still clear
their full strokes. Every pair matched the complete result fingerprint,
including the point and fixed cross section where present.

| Selection | Before p95 (µs) | After p95 (µs) | Paired p95 change [95% interval] | Paired p99 change [95% interval] |
|---|---:|---:|---:|---:|
| Elbow, blocked | 59.25 | 27.15 | −53.43% [−55.45, −52.12] | −46.81% [−51.69, −42.34] |
| Arm, elbow | 9.38 | 5.21 | −44.45% [−44.90, −43.63] | −44.59% [−46.45, −43.72] |
| Arm, ram | 5.50 | 4.92 | −10.61% [−11.36, −9.91] | −11.21% [−12.48, −9.71] |
| Arm, turntable | 7.75 | 5.08 | −34.24% [−34.79, −34.03] | −34.13% [−34.75, −33.34] |

The [driver](../../examples/assembly_perf.rs) times wall duration from
a prepared craft and report, including construction of the structure,
hull and output branch. Decoding, making the report, checking the
fingerprint and drawing are outside the timer. Each process warms each
case 24 times, then times 401 calls. The [recording](joints.csv.gz)
contains 120 adjacent pairs of processes in randomized, balanced order,
384,960 timed checks in all. Times are medians of process percentiles.
Changes are medians of paired ratios. The 95% intervals use 10,000
bootstrap resamples of whole pairs.

The ram interval crosses the [10% target](../../design/validation.md).
These measurements cover four existing interactions on one platform.
The new [brief obstruction tests](../../tracker/31.md#short-bearing-obstructions-31-s10)
intentionally change the old result. The timings exclude those cases,
larger assemblies and whole frames.

## Reproduction

Use a clean checkout of `55fe9782` as the control. Copy the current
`examples/assembly_perf.rs` into that checkout so both executables have
the same driver. In each checkout run

```sh
RUSTC_WRAPPER= cargo build --frozen --release --no-default-features --example assembly_perf
target/release/examples/assembly_perf --joints
```

From this checkout, with `BEFORE` set to the control executable, use a
fresh output path to measure again or the recorded series to inspect
all three percentiles.

```sh
python3 -B benchmarks/parts/paired.py target/joints.csv.gz --collect-joints "$BEFORE" target/release/examples/assembly_perf --pairs 120
python3 -B benchmarks/parts/paired.py benchmarks/parts/joints.csv.gz --suite joints --pairs 120
python3 -B -m unittest discover -s benchmarks/parts -p test_paired.py
```

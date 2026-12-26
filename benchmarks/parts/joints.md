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

## Larger assemblies

When choosing the motor halfway down a stack, both the output and
the number of obstacles grow. The [builder](../../src/drive_sweep.rs)
now projects fixed pieces on the mounting normal once per drive copy
when there are at least 24 solids and three moving members. It also
checks a plane facing the midpoint of the moving center's chord on
layouts with 24 or more solids. A full cast still decides close calls.

The [scaling run](joint_scale.csv.gz) compares the change with
`e8c5c02c` on the same Mac. It includes 80 randomized pairs, ten
selections and 401 timed calls per selection in each process. Each
call uses the same prepared report and reconstructs the structure,
hull and branch. Two clock reads inside the wall interval measure
thread CPU time. The analysis uses the same paired bootstrap as above.

| Selection | Wall p95 before → after (µs) | Paired wall p95 change [95% interval] | Paired wall p99 change [95% interval] | Paired CPU p95 change |
|---|---:|---:|---:|---:|
| 32, turntable | 29.27 → 19.21 | −34.28% [−36.71, −32.41] | −34.85% [−41.28, −32.42] | −34.34% |
| 35, eight radial columns | 73.04 → 55.92 | −24.26% [−26.56, −22.35] | −27.36% [−40.50, −22.86] | −24.07% |
| 128, ram | 270.71 → 100.13 | −56.99% [−60.46, −56.27] | −55.69% [−60.36, −53.02] | −57.00% |
| 256, blocked elbow | 919.29 → 375.08 | −58.95% [−60.52, −57.08] | −57.82% [−60.60, −55.03] | −58.86% |
| 500, turntable | 3,059.31 → 885.50 | −71.07% [−72.18, −70.06] | −70.16% [−71.75, −68.14] | −70.47% |
| 500, elbow | 3,258.73 → 1,026.75 | −68.64% [−70.03, −67.75] | −68.25% [−70.27, −65.36] | −68.09% |

All fingerprints matched. In the radial case a single capsule moves
opposite eight fixed columns of four tanks each. The blocked stack
retains the cabin under the pin. These are synthetic layouts to exercise
the geometry. Their launch performance and whole-frame cost are untested.

The small elbow's p99 in this mixed run was uncertain, +3.59%
[−12.03, +24.69] in wall time. A separate [300-pair check](joint_controls.csv.gz)
ran just the four small selections using the original wall clock.
All four were slightly slower. The largest p99 upper bound was +3.94%.

| Small selection | Paired wall p95 change [95% interval] | Paired wall p99 change [95% interval] |
|---|---:|---:|
| Elbow, blocked | +1.67% [+1.39, +1.95] | +0.73% [−2.02, +2.57] |
| Arm, elbow | +1.82% [+1.48, +2.61] | +1.85% [+0.92, +3.18] |
| Arm, ram | +2.06% [+1.88, +2.94] | +2.33% [+0.89, +3.54] |
| Arm, turntable | +2.75% [+1.85, +3.46] | +1.92% [+0.88, +3.94] |

Build both executables as in [Reproduction](#reproduction) with the
current driver overlaid on `e8c5c02c`. Set `BEFORE` to that executable.

```sh
AFTER=target/release/examples/assembly_perf
python3 -B benchmarks/parts/paired.py target/scale.csv.gz --collect-joint-scale "$BEFORE" "$AFTER" --pairs 80
python3 -B benchmarks/parts/paired.py target/small.csv.gz --collect-joints "$BEFORE" "$AFTER" --pairs 300
python3 -B benchmarks/parts/paired.py benchmarks/parts/joint_scale.csv.gz --suite joint-scale --pairs 80
python3 -B benchmarks/parts/paired.py benchmarks/parts/joint_controls.csv.gz --suite joints --pairs 300
```

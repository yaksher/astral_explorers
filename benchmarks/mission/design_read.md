# Saved-design metadata validation and load time

Exact prerequisite: `99e18f8a301e5798a60748fc346a0fc5cca9ae4f`
(the sixth saved-design encoder optimization, based on
`72e4b44d62ab64f36109bf1fc3eb435982c9b7b3`). This is a separate
read-path change. It does not repeat or count the preceding encoder
gain.

A decoded design validates stage assignments, part transforms and
attachment parent metadata. The previous sequence validation re-located
each logical index in the ring table; the pose lookup also recomputed
the total attached count before considering parked groups. Each ring's
parent validation separately looked up part, symmetry count and mirror
state through generic attached/floating accessors. The quadratic scans
dominate many-ring saved designs even after parsing the short text.

The candidate checks the existing stored logical rows once (central
stack, optional rail, side stack), preserving the previous stage-first,
pose-second order for each row. At an attachment the existing guard
establishes that its parent is an earlier attached row; locate that row
once and read its part and inherited group metadata together. The
parent-order check, stage/pose predicates, part checks, group constraints,
all error strings/precedence, geometry, clearance, layout, detached
groups, bytes and parser remain unchanged. Nested parent lookup can
still traverse the preceding rings; no general linear-time decode
claim is made, and no extra index or persistent allocation is added.

## Workload and procedure

The ignored desktop test `editor::files::tests::profile_saved_design_read`
uses actual `Craft::decode` and `Library::load` (the Save browser's
regular-file check, bounded UTF-8 read and validated design parser).
It uses the exact stock, 514-center-part, and 128/512/2,048-ring
fixtures of the preceding saved-design write benchmark, plus a valid
nested512 fixture with two levels of radial attachments at each of
512 separated central hosts. The synthetic larger designs are
ordinary saved tank assemblies, not flight workloads. All expected
text is generated before timing; the decoded designs must round-trip
to the same complete bytes, and loading is checked against the
original decoded state and on-disk input. The benchmark also checks
six independently captured prerequisite error messages on actual
malformed files and emits those messages for paired comparison.

Build each checkout with the same release flags (apply only the
ignored benchmark test to the exact prerequisite for the baseline):

```sh
CARGO_PROFILE_RELEASE_DEBUG=1 cargo test --frozen --release \
    --bin astral-explorers profile_saved_design_read --no-run
python3 benchmarks/mission/compare_design_read.py BEFORE AFTER \
    --pairs 5 --cpu 5 --csv /tmp/design-read.csv
```

For each operation the test warms up and measures 31 batches, with
32 calls per batch for stock, one for radial2048, and four otherwise.
Quantiles are batch per-call CPU and wall averages, and the runner
reports the median of block quantiles. It alternates pair order and
checks all six complete re-encoded craft files and six error-message
files against the other executable before deleting temporary output.
The measured library path is warm local storage, not slow durable
disk, physical display or gameplay frame time.

## Results

AMD EPYC 9V74 shared Linux cloud, Rust 1.95 release thin LTO with debug=1,
pinned CPU5. Three [same-binary control pairs](design_read_control.csv)
and five [candidate pairs](design_read_pairs.csv) ran after builds with
approximately 3.7 GiB available RAM. All six complete decoded craft
files and all six malformed-file diagnostic strings were exact in
every pair. All source files were unchanged by loading; decoded values
and their re-encoding matched the independently generated originals.

| Case | Logical pieces | File bytes |
| --- | ---: | ---: |
| Stock | 12 | 161 |
| Center514 | 514 | 1,035 |
| Radial128 | 385 | 2,770 |
| Radial512 | 1,537 | 11,230 |
| Radial2048 | 6,145 | 46,558 |
| Nested512 | 2,049 | 20,446 |

CPU medians of block p50/p95, in microseconds:

| Operation | Baseline p50 | Candidate p50 | Baseline p95 | Candidate p95 |
| --- | ---: | ---: | ---: | ---: |
| center514 decode | 25.279 | 20.825 | 29.666 | 25.099 |
| center514 load | 28.449 | 23.887 | 33.422 | 30.983 |
| nested512 decode | 2581.035 | 1164.736 | 3532.469 | 1411.469 |
| nested512 load | 2595.164 | 1251.828 | 3544.865 | 1733.754 |
| radial128 decode | 55.762 | 42.765 | 65.592 | 56.596 |
| radial128 load | 59.771 | 46.611 | 79.315 | 64.485 |
| radial2048 decode | 4121.831 | 731.513 | 5043.216 | 1064.506 |
| radial2048 load | 4144.505 | 758.603 | 5089.955 | 975.984 |
| radial512 decode | 376.800 | 183.937 | 448.188 | 238.403 |
| radial512 load | 380.716 | 185.056 | 462.434 | 221.019 |
| stock decode | 4.179 | 4.176 | 6.120 | 5.491 |
| stock load | 6.706 | 6.514 | 7.781 | 8.737 |

Actual file-load CPU medians fall 22.0% in radial128, 51.4% in radial512,
81.7% in radial2048 (4.145 to 0.759 ms, 5.46×), and 51.8% in nested512.
Each of the five pairs improves those four actual load workloads.
Raw decode improves 82.3% in radial2048 and 54.9% in nested512.
The smaller center-only workload has a 16.0% median load reduction but
one regressed block, and the stock difference is within noise; no
robust stock or center-only speed claim. The same-binary radial2048
load control had substantial individual-block variability (about
−39% to +39%); the candidate still improved at least 73% in every
paired block for that size. The large nested layout/clearance path
continues to cost time and was not altered.

Both ordinary release desktop library tests and all ten actual
saved-design dialog/input tests passed (two opt-in timing tests ignored).
The actual malformed files retain the baseline diagnostics for missing
parents, inherited symmetry/mirror mismatches, invalid stage assignment,
out-of-range transforms, and non-wall parent. Native Mac/Windows,
physical display, and slow disk performance remain unmeasured.

The focused headless optimized dev/test build (O1, no LTO) passed both
new independent metadata oracles: all pairs of logical rows with
invalid stage/pose state compare the exact first error against the
old index-based traversal, and the original parent/symmetry errors
plus a valid nested attachment match fixed strings. All nine prior
craft save-format tests and 13 detached/floating design tests also
passed (24 headless total).

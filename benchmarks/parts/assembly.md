# Assembly and fuel scheduling

Measure four changes together on the same craft data. The assembly report
shares immutable pressure curves across copies and plans stages in attachment
order. The weld preview filters distant panels. The flight scheduler sizes its
scratch buffers in one pass and handles idle and shared feeds separately.

## Results

On an M3 Max with Rust 1.95.0 in release mode, the full Kestrel assembly
check took 13% less time at p95. The largest improvements came from linked
custom engines, designs with many staging actions and long tank columns.
The 30 paired blocks had matching output fingerprints across all 39 workloads.
The table shows median per-process p95 times. Percentage changes use the median
of the paired ratios, so they can differ from the ratio of the two time columns.

| Wall time | Before (µs) | After (µs) | Paired change [95% interval] |
|---|---:|---:|---:|
| Kestrel check | 6.23 | 5.42 | −13.28% [−14.62, −12.71] |
| Saturn check | 7.08 | 6.33 | −10.88% [−12.20, −10.29] |
| Eight linked custom engines, check | 25.71 | 7.33 | −71.42% [−71.66, −71.17] |
| 512 parts, stock engines, check | 94.50 | 84.92 | −10.32% [−11.95, −9.34] |
| 512 parts, custom engines, check | 772.08 | 200.75 | −74.14% [−74.32, −73.58] |
| 500 parts, 166 rings, check | 199.94 | 84.81 | −58.18% [−59.11, −56.50] |
| Same 166 rings, staging alone | 88.38 | 3.52 | −96.05% [−96.15, −95.93] |
| Two 256-tank columns, weld preview | 691.63 | 62.17 | −91.00% [−91.10, −90.78] |

| Thread CPU time | Before (ns) | After (ns) | Paired change [95% interval] |
|---|---:|---:|---:|
| Kestrel forecast | 1,470.5 | 1,022.5 | −30.96% [−31.55, −30.14] |
| Saturn forecast | 1,787.5 | 1,333.0 | −24.92% [−25.84, −24.04] |
| 512 parts, shared feed, idle | 4,226.0 | 752.5 | −81.83% [−82.76, −81.18] |
| 502 parts, private feeds, idle | 5,497.0 | 758.5 | −86.18% [−87.09, −85.56] |
| 512 parts, shared feed, powered | 7,992.0 | 7,177.0 | −9.34% [−12.75, −6.18] |
| 502 parts, private feeds, powered | 8,295.5 | 7,554.0 | −8.99% [−10.34, −7.51] |

All p99 intervals on this machine favoured the candidate. The two large
powered cases and small weld previews fell short of the [10% p95
target](../../design/validation.md). The stock 512-part check also has an
interval crossing that target. Other platforms and whole frames remain open.

To inspect all p50, p95 and p99 comparisons from the [recorded samples](assembly.csv.gz), run

```sh
python3 -B benchmarks/parts/paired.py benchmarks/parts/assembly.csv.gz
```

## Method

The [assembly driver](../../examples/assembly_perf.rs) times complete calls,
including allocation and drop, with a monotonic wall clock. Each process warms
up with 24 calls then records 401 samples per case. The report fingerprint
includes the serialized design report at 0, 0.5, 1 and 5 atm. The weld
fingerprint includes ordered slots, socket coordinates, normals, radius,
installation and blocking flags.

The [feed diagnostic](../../src/craft/routing/performance.rs) runs the
production scheduler at 0.5 atm. It measures zero main throttle, 80% throttle
and a full sequence forecast. Kestrel's solid boosters keep burning at zero
throttle. Each of 101 thread CPU samples is a batch average in ns per call,
after a warmup batch. The batch size is stored with the timings. These tails
describe batches. The fingerprint covers every stage at four throttle settings,
all per-slot outputs and rates, flow, thrust vector, usable mass, cutoff time,
post-burn tank contents and forecast delta-v.

The [collector](paired.py) balances the order of the two builds, shuffles the
workload order in each pair and starts fresh processes. It rejects mismatched
identities, sample sizes and batch lengths. For each metric it computes
nearest-rank percentiles in each process and resamples the **paired processes**
10,000 times. The 95% interval is for the median percentage change. Negative
values mean less time. The 30 blocks contain 12,030 warm assembly calls per
case and build, and 3,030 batches of at least five calls per feed case and
build. Neither benchmark measures GPU work, presentation or the complete flight tick.

## Reproduce

Run from the checkout containing this report. The control and candidate start
from the same snapshot. Restore the four implementation files from before the
optimizations on the control side and load the new scheduling code on the
candidate side. Both sides use the same drivers and separate Cargo targets.

```sh
set -eu
export RUSTC_WRAPPER=
work="$(mktemp -d)"
for build in before after; do
    mkdir "$work/$build"
    git archive b4b14e83 | tar -x -C "$work/$build"
    git archive 16b9ea28 src/craft/routing/performance.rs examples/common/series.rs |
        tar -x -C "$work/$build"
    cp examples/assembly_perf.rs "$work/$build/examples/"
done
git archive bf4b2b1d src/craft.rs src/craft/staging.rs src/craft/weld.rs src/craft/routing.rs |
    tar -x -C "$work/before"
printf '\n#[cfg(test)]\nmod performance;\n' >> "$work/before/src/craft/routing.rs"
git archive 16b9ea28 src/craft/routing.rs | tar -x -C "$work/after"
for build in before after; do
    (
        cd "$work/$build"
        export CARGO_TARGET_DIR="$PWD/target"
        cargo build --release --frozen --no-default-features --example assembly_perf
        cp target/release/examples/assembly_perf "$work/$build-assembly"
        cargo test --release --frozen --no-default-features --lib --no-run --message-format=json >build.json
        python3 -c 'import json, shutil, sys
for line in sys.stdin:
    item = json.loads(line)
    if item.get("executable") and item["target"]["name"] == "astral_explorers":
        shutil.copy(item["executable"], sys.argv[1])
        break
else:
    raise SystemExit("missing library test binary")' "$work/$build-feed" <build.json
    )
done
python3 -B benchmarks/parts/test_paired.py
python3 -B benchmarks/parts/paired.py "$work/series.csv.gz" --collect \
    "$work/before-assembly" "$work/after-assembly" "$work/before-feed" "$work/after-feed"
```

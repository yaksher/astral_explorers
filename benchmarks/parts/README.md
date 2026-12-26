# Part catalogue performance

For the cost of using the loaded parts, see [assembly checks and weld previews](assembly.md), [fuel scheduling under changing pressure](pressure.md), [fuel delivery after a break](cuts.md) and [solar power during a coast](solar.md).

[Water loads](shoreline.md) cover buoyancy, drag and torque as the hull crosses the shoreline.

[Exposure after flex and joint motion](exposure.md) compares updating changed sites with a full refresh, including the first aerodynamic and thermal loads.

**Decision.** Load the manifests once at startup. On this arm64 Mac the stock catalogue added 0.18 ms before the first assembly report. With 218 local parts added it cost 1.80 ms. The largest median increase for a guided tick was 35 ns. The same executable can now read edits on its next launch.

## Results

[Raw process measurements](samples.csv) cover 30 randomized paired blocks per catalogue with Rust 1.95.0, release, thin LTO, one codegen unit and no desktop feature. The 19 stock definitions occupied 6,014 bytes. The additional 218 definitions occupied 72,334 bytes. The loader resolves each model directory once and checks each referenced file. Mesh and texture decoding remains on demand.

Values in the first two numeric columns are medians. The last column shows the median of the paired differences and a 95% bootstrap interval. The median difference can differ from the difference of medians.

| Workload | Compiled | Runtime | Added time [95% interval] |
|---|---:|---:|---:|
| Stock, initial report | 0.017 ms | 0.200 ms | +0.181 [0.173, 0.195] ms |
| 237 parts, initial report | 0.017 ms | 1.818 ms | +1.802 [1.737, 1.914] ms |
| Stock, ten handles | 5.20 ns | 12.04 ns | +6.82 [6.72, 6.94] ns |
| 237 parts, ten handles | 5.17 ns | 11.82 ns | +6.66 [6.51, 6.73] ns |
| Stock, assembly check | 2.884 µs | 2.883 µs | +0.016 [−0.017, 0.049] µs |
| 237 parts, assembly check | 2.931 µs | 2.936 µs | −0.004 [−0.049, 0.053] µs |
| Stock, flight setup | 11.604 µs | 11.779 µs | +0.232 [0.049, 0.290] µs |
| 237 parts, flight setup | 11.872 µs | 11.832 µs | −0.029 [−0.219, 0.146] µs |
| Stock, flight tick | 4.431 µs | 4.442 µs | +4 [−16, 33] ns |
| 237 parts, flight tick | 4.413 µs | 4.441 µs | +35 [−3, 60] ns |

The isolated handle scan more than doubled in cost. Both flight tick intervals include zero. The p95 time to the initial report was 0.284 ms for stock and 2.162 ms for the combined catalogue. Median wall time for a complete startup probe rose from 4.07 to 4.23 ms and from 4.14 to 6.05 ms respectively.

An edit check changed the capsule dry mass from 690 to 691 kg in separate copies of the checkout. The old headless probe recompiled in 16.58 s. Cargo took 0.14 s to confirm the runtime probe was up to date. The executable bytes and modification time stayed unchanged while the measured fingerprint changed. Switching off the optional catalogue, restoring stock and editing a synthetic local part also required no compile. These single build timings illustrate the edit cycle. Direct launches skip Cargo entirely.

## Reproduce

Use a checkout containing the runtime change and a [local conversion](../../tools/ksp/README.md). The commands below keep the physics revision fixed at the benchmark baseline, including its rotation solver. They create two temporary source trees under the ignored target directory.

```sh
set -e
unset ASTRAL_KSP_PARTS ASTRAL_STOCK_PARTS CARGO_TARGET_DIR
export RUSTC_WRAPPER=
extra="$PWD/target/ksp/parts.toml"
out=$(mktemp -d "$PWD/target/parts-compare.XXXXXX")
mkdir "$out/before" "$out/after"
git archive 47d74e8 | tar -x -C "$out/before"
git archive 47d74e8 | tar -x -C "$out/after"
git archive HEAD Cargo.toml build.rs src/craft.rs src/craft/catalog.rs src/craft/catalog \
    src/craft/assembly.rs src/recording.rs src/recording/tests.rs examples/parts_perf.rs \
    | tar -x -C "$out/after"
probe() {
    cargo build --locked --release --no-default-features --example parts_perf --manifest-path "$1/Cargo.toml"
    cp "$1/target/release/examples/parts_perf" "$2"
}
probe "$out/before" "$out/static-stock"
ASTRAL_KSP_PARTS="$extra" probe "$out/before" "$out/static-extra"
probe "$out/after" "$out/dynamic"
python3 benchmarks/parts/compare.py "$out/static-stock" "$out/static-extra" "$out/dynamic" "$extra" "$out/results.csv"
```

## Measurement boundaries

Each block pairs two fresh startup processes and two fresh workload processes. The runner balances which implementation goes first, interleaves catalogues, and checks the ordered part codes, masses, thrust ratings and launch report through a fingerprint. Each workload measures Kestrel scans, assembly validation and flight construction after 10% warmup iterations, then 10,000 consecutive 60 Hz guided ticks after 60 warmup ticks. The runner reports nearest-rank p95 across process samples and uses 10,000 bootstrap resamples of paired differences. Tick samples are run averages. Their p95 describes variability between processes.

The [probe](../../examples/parts_perf.rs) reports nanoseconds per operation. `init_ns` times the first catalogue access. `ready_ns` includes that access, default design construction and the first assembly report. For `--startup-only`, the parent measures `process_ns` from spawn through exit, including the fingerprint and output. Runs use normal OS file caching. They exclude cold disk tests, opening a window, Metal initialization, model and texture streaming, and frame presentation.

## Synthetic liquid engine comparisons

Test the fixture generator offline with Python 3.11 or newer. The fixture supplies the stack and surface mounts in the [engine designer comparison](../../tracker/22.md#liquid-engine-comparisons-22-p10).

```sh
python3 -B -m unittest discover -s benchmarks/parts -p test_engine_fixture.py
```

Generate a fresh catalogue and verify both imports appear in the designer test output with the expected 0.5 atm ratings.

```sh
out=$(mktemp -d "${TMPDIR:-/tmp}/astral-engine.XXXXXX") &&
python3 -B benchmarks/parts/engine_fixture.py "$out/imports" &&
ASTRAL_KSP_PARTS="$out/imports/parts.toml" cargo test --frozen --bin astral-explorers \
    custom_engine_reference -- --nocapture > "$out/designer.log" &&
python3 -B benchmarks/parts/engine_fixture.py --check-report "$out/designer.log"
```

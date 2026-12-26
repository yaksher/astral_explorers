# Solar power during a coast

The [electric bus](../../src/electric.rs) checks the segment from the
craft to the center of the Sun. Power still falls to zero in a shadow.
The [new search](../../src/electric/sun.rs) skips orbits that cannot
reach the segment. It leaves the inverse-square law, strict limb
comparison and two-second limit for panel-driven flights unchanged.

## Results

On an M3 Max with Rust 1.95.0, 90 randomized pairs of release processes
produced identical fingerprints on all seven workloads. Each time below
is the median of the processes' p95 thread CPU times, in nanoseconds
per operation. The paired columns use the median percentage change
within each pair with a 95% bootstrap interval over whole pairs.

| Solar station workload | Before | After | Paired p95 [95% interval] | Paired p99 [95% interval] |
|---|---:|---:|---:|---:|
| Earth, full two-second step | 2,894.5 | 1,136.5 | −60.73% [−62.43, −60.14] | −60.14% [−60.97, −58.57] |
| Earth, bus | 696.5 | 175 | −75.07% [−75.45, −74.86] | −75.31% [−75.42, −75.21] |
| Moon, bus | 754 | 202 | −73.58% [−73.81, −73.30] | −73.80% [−73.92, −73.65] |
| Io, bus | 1,019.5 | 465 | −54.80% [−55.31, −54.46] | −54.87% [−55.17, −54.52] |
| Titan, bus | 890.5 | 447 | −49.81% [−50.08, −49.24] | −50.14% [−50.38, −49.95] |
| Charon, bus | 1,157.5 | 417 | −64.08% [−64.30, −63.89] | −64.35% [−64.59, −64.05] |
| Earth's shadow throughout, bus | 129 | 129.5 | 0.00% [−0.38, +1.54] | 0.00% [0.00, +0.76] |

The old search already stopped at Earth in the last case. Both versions
retain that early return. These are headless operation costs. Rendering,
presentation and flights without solar collectors are outside this test.

## Workloads and checks

The [diagnostic](../../examples/solar_power.rs) uses the ten-part
[solar station](../../examples/solar-station.craft). Each process warms up
once and collects 401 batch means per workload. The continuous coast starts
in an Earth test orbit with attitude hold off. Each batch advances 16
two-second steps. The warm-up and 401 batches cover 12,864 seconds.
The station must stay in flight and reach the requested time. Each batch
contributes its final time, position, flux, charge, generation, demand,
sunlight and control state to the fingerprint.

For each isolated bus query the station is at its world's test altitude.
The batch covers 128 evenly spaced phases at times 19,837 seconds apart.
The all-dark case always places the station directly behind Earth. Poses
and reference fingerprints are prepared outside the timed loop.

The compile-time orbit bounds include the full radius of every descendant
and its circular orbit. The runtime search pads only those bounds for
floating-point error. The final test still uses the body's physical radius.
The direct children of the Sun reuse the Earth offset already calculated
for the ray. Moons keep the normal order of additions in their positions.

Two tests compare the complete result bit for bit to the original scan.
They include 4,400 rays at and around the limbs of all 25 blockers at eight
epochs from −10¹² to 10¹² seconds, plus 7,936 probes in test orbits and
around the solar surface. A change to the circular orbit assumption would
require reviewing the bounds.

## Reproduce

From the project root, summarize the [raw series](solar.csv.gz) or run
the station from the current build.

```sh
python3 -B benchmarks/parts/test_paired.py
python3 -B benchmarks/parts/paired.py benchmarks/parts/solar.csv.gz
cargo test --frozen --no-default-features --lib electric::
cargo run --frozen --release --no-default-features --example solar_power
```

To isolate the change, use a clean checkout containing the new files.
Build both executables on the measured base with separate target directories.
The example and all other code are identical in both runs.

```sh
set -eu
export RUSTC_WRAPPER=
work="$(mktemp -d)"
for build in before after; do
    tree="$work/$build"
    mkdir "$tree"
    git archive cf516ce6 | tar -x -C "$tree"
    cp examples/solar_power.rs "$tree/examples/"
    if [ "$build" = after ]; then
        mkdir -p "$tree/src/electric"
        cp src/electric.rs "$tree/src/"
        cp src/electric/sun.rs "$tree/src/electric/"
    fi
    CARGO_TARGET_DIR="$tree/target" cargo build --frozen --release \
        --manifest-path "$tree/Cargo.toml" --no-default-features --example solar_power
done
python3 -B benchmarks/parts/paired.py "$work/solar.csv.gz" --pairs 90 --collect-solar \
    "$work/before/target/release/examples/solar_power" \
    "$work/after/target/release/examples/solar_power"
```

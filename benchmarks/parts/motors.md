# Powered joints in flight

Before casting a pair, [the motor](../../src/robotics.rs) bounds the
travel of the moving piece's centre over the full step. Its distance
to the pivot axis times the angle covers the arc. Add translation,
both bounding radii and the contact tolerance. A larger initial
separation rules out that pair even if the middle of the arc is
closer than either endpoint. From 24 solids and three moving members
onward the motor shares fixed bounds across the moving side. Every
step uses current actuator poses, flex and gear.

## Cost per motor step

[Raw samples](motors.csv.gz) on Apple M3 Max, arm64, macOS 27.2.1,
Rust 1.95. Each pair runs both release builds consecutively in random
order, each build first 50 times. In each process the
[fixture](../../src/motor_fixture.rs) runs six designs in orbit with
SAS off. Warm up for 24 calls per design, then time 401 single calls
to `Flight::advance_drives(1. / 60.)` with the thread CPU clock.
This includes all commanded motors, their power draw, geometry and
reaction. Other physics and rendering are outside the timer.

Restart from the commanded state after a drive sequence stops. Keep
the restart and serialization outside the timer. Both builds agreed
on the digest of all drive states, the flight at each stop and the
last flight state in every series. Take each percentile within each
process, then report medians and the median of the paired percentage
changes. The 95% intervals resample process pairs 10,000 times.

| Design | CPU p95 before → after (µs) | Paired p95 change [95% interval] | Paired p99 change [95% interval] |
|---|---:|---:|---:|
| Inspection Arm, three motors | 46.27 → 39.98 | −15.09% [−16.52, −13.34] | −11.96% [−15.29, −9.27] |
| Obstructed elbow | 18.81 → 7.75 | −57.65% [−58.06, −56.55] | −55.79% [−57.41, −52.90] |
| 32 parts, turntable | 20.38 → 10.98 | −45.45% [−46.50, −45.07] | −45.54% [−48.12, −42.11] |
| 128 parts, ram | 192.21 → 58.85 | −68.94% [−69.38, −68.48] | −66.91% [−67.90, −65.64] |
| 128 parts, elbow | 825.56 → 60.94 | −92.53% [−92.73, −92.35] | −91.67% [−91.95, −91.49] |
| 500 parts, turntable | 2583.13 → 620.10 | −75.33% [−76.01, −74.99] | −75.39% [−76.29, −74.81] |

The four stacks are synthetic. Many pairs are well separated along
the stack. Dense assemblies and long steps around a distant pivot
can still require every cast.

## Reproduction

For the timing run use two trees at `e9d1ed5e`. Copy this revision's
`src/motor_fixture.rs` into both. In the candidate also copy this
revision's `src/robotics.rs`. In the control register only the timing
module at the end of `src/robotics.rs` with

```rust
#[cfg(test)]
#[path = "motor_fixture.rs"]
mod motor_fixture;
```

Build each separately and set `BEFORE` and `AFTER` to the printed test
executables. Collect new measurements from the current repository or
read the stored series.

```sh
RUSTC_WRAPPER= CARGO_INCREMENTAL=0 cargo test --release --frozen --no-default-features --lib --no-run
python3 -B benchmarks/parts/paired.py target/motors.csv.gz --collect-motors "$BEFORE" "$AFTER" --pairs 100
python3 -B benchmarks/parts/paired.py benchmarks/parts/motors.csv.gz --suite motors --pairs 100
python3 -B -m unittest discover -s benchmarks/parts -p test_paired.py
```

## Complete flight states

Use clean trees at `18da00e0` and at the revision adding this fixture.
Copy [joint_flight.rs](joint_flight.rs) into each as `examples/joint_flight.rs`.
In each tree, choose a fresh output path and run

```sh
cargo run --release --frozen --no-default-features --example joint_flight -- target/trace.bin
```

The driver writes the entire serialized flight after each tick, with
an eight-byte little-endian length before each state. Compare the two
files with `cmp`. All 2,400 states across five eight-second flights
matched byte for byte (128,759,618 bytes). The arm braked its third
joint at tick 32 and resumed at 64. The obstructed elbow first blocked
on tick 56 at 23.41677% of full travel. All five flights commanded a
return at 240. The arm, obstructed elbow and 32-part ram reached zero.
The 32-part turntable and hinge were still away from zero at tick 480.

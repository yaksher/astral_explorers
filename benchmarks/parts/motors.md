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

For the timing run use two trees at `e9d1ed5e`. Copy `src/motor_fixture.rs`
from `98be4b0a` into both. In the candidate also copy `src/robotics.rs`
from `98be4b0a`. In the control register only the timing module at the
end of `src/robotics.rs` with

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

Use clean trees at `18da00e0` and `98be4b0a`.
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

## Contact during a powered step

The [continuous check](../../src/drive_sweep.rs) follows an initially
touching fitting through the entire turn. A positive gap can still
save a second query. If a separating plane from the initial check
leaves more room than the greatest possible travel, including rotation
of the rim, the parts cannot meet during this step.

We compared the same six designs with the endpoint contact test in `7d76430f`. We used the machine, warm-up and statistics above.
The [first 200 pairs](seat.csv.gz) checked the full arc but threw away
the separation bound. The obstructed elbow cost 10.16% more at p99
[+7.72, +12.55]. With the [bound retained](contact-gap.csv.gz), the
next 200 pairs gave −3.91% [−4.28, −3.48] at p95 and +2.68%
[+0.98, +4.41] at p99 on that elbow. The Inspection Arm result at
p99 was inconclusive at +2.88% [−2.66, +6.97], so we repeated all six
designs with [600 new pairs](contact-repeat.csv.gz). Each run includes
fresh processes in balanced, shuffled order. Each change is relative to its paired control. CPU frequency and scheduling varied between runs.

| Design | CPU p95 before → after (µs) | Paired p95 change [95% interval] | Paired p99 change [95% interval] |
|---|---:|---:|---:|
| Inspection Arm, three motors | 42.00 → 41.17 | −1.77% [−2.19, −1.02] | −1.57% [−2.74, −0.64] |
| Obstructed elbow | 7.79 → 7.58 | −3.90% [−4.12, −3.37] | +0.91% [−0.99, +2.11] |
| 32 parts, turntable | 10.92 → 10.67 | −2.29% [−2.65, −2.05] | −2.65% [−3.67, −1.56] |
| 128 parts, ram | 58.38 → 59.31 | −0.15% [−0.44, +0.38] | −0.61% [−1.52, +0.83] |
| 128 parts, elbow | 61.06 → 59.54 | −1.59% [−1.84, −1.32] | −2.45% [−4.09, −1.43] |
| 500 parts, turntable | 656.46 → 661.94 | +0.00% [−0.33, +0.26] | +0.01% [−0.30, +0.33] |

Use two trees at `7d76430f`. Copy the versions of `src/robotics.rs`,
`src/drive_sweep.rs` and `src/encounter.rs` from the commit adding
this section into the candidate. For the first variant only, replace
the initial `match encounter::proximity` in `cast` with the following
support check.

```rust
let Some((mut face, gap)) = encounter::support(p, q, encounter::GRAZE_GAP) else {
    return free_cast(p, q, 0., end);
};
```

Build and collect as in [Reproduction](#reproduction), changing
`--pairs` and using a fresh output file per run. To read the original
measurements, run

```sh
for trial in seat contact-gap; do
  python3 -B benchmarks/parts/paired.py "benchmarks/parts/$trial.csv.gz" --suite motors --pairs 200
done
python3 -B benchmarks/parts/paired.py benchmarks/parts/contact-repeat.csv.gz --suite motors --pairs 600
```

Across 4,812,000 calls, both builds produced the same digest for each design. The
[full-state check](#complete-flight-states) on `38ef3e73` with and
without the powered sweep also matched all 128,759,618 bytes across
2,400 ticks. Those flights exercise existing arms with and without
obstacles. The [intrusion tests](../../tracker/40.md#contact-during-a-powered-joint-step-40-s3)
exercise the intentional change in contact decisions.

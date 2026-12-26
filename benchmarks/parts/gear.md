# Moving a landing gear ring

The Reach ram can move just two parts while carrying a ring of four
shoes and four struts. The old motor check used the number of parts on
the ram to decide whether to keep the fixed obstacles' bounding spheres
for the duration of a step. It could transform each fixed tank again for
every moving piece. On hulls with at least 24 solids the motor now
recognizes a moving ring as well. It builds the bounds once per step
at the current joint and gear poses. Close pairs still go through the
same continuous collision test in the same order.

## Workloads and timing

[The fixture](../../src/gear_fixture.rs) runs one 60 Hz joint and gear
update in Earth orbit. It includes the motor solve, clearance, work and
charge, geometry updates, the new gear limit and motion during that tick.
It excludes orbital propagation, resets, serialization and hashing.
Each process warms up for 24 ticks per design and times 401 individual
updates on the calling thread. The fixture hashes gear and drive state
after each measured step and the full flight before each reset and at
the end. The [collector](paired.py) rejects missing cases, incomplete
samples, different part counts, batches other than one and digest changes.

- **Extend** and **retract** begin with [Reach Gear](../../examples/reach-gear.craft)
  blocked against the side tank. The ram lifts the ring to free it.
- **Clear** moves the same type of ring on a four-part stack without
  a side tank. **Long** repeats this with 128 parts.
- **Wheels** moves two Swift cartridges on a six-part assembly.

These are release builds on an Apple M3 Max, macOS 27.2.1, Rust 1.95.0.
Each pair uses two fresh processes with balanced randomized order.
The tables give the median p95 times in microseconds across processes.
Percent changes are medians of the paired ratios, with 95% intervals
from 10,000 resamples of whole pairs. Differences in the two column
medians can reflect scheduling. Negative changes mean less CPU time.

## Initial 300 pairs

| Design | p95 before → after (µs) | p95 change | p99 change |
| --- | ---: | ---: | ---: |
| Long | 103.250 → 75.834 | −26.73% [−27.84, −26.35] | −26.76% [−28.42, −25.42] |
| Extend | 55.209 → 49.605 | +0.18% [−0.73, +0.77] | −2.58% [−5.17, +0.60] |
| Retract | 37.771 → 38.625 | +0.93% [−0.61, +1.66] | +0.66% [−2.27, +3.80] |
| Clear | 8.042 → 8.333 | +3.24% [+2.84, +3.62] | +3.55% [+2.53, +5.14] |
| Wheels | 16.605 → 16.583 | −0.25% [−0.50, +0.25] | −0.10% [−0.53, +0.10] |

The 128-part case improved, but the upper p99 bound on the small clear
stack reached +5.14%. That left the 5% tail limit unresolved. We ran
a fresh set of 800 pairs on the same binaries with no changes between
the two collections.

## Independent 800 pairs

| Design | p95 before → after (µs) | p95 change | p99 change |
| --- | ---: | ---: | ---: |
| Long | 74.583 → 54.708 | −26.32% [−26.53, −26.09] | −25.25% [−25.67, −24.73] |
| Extend | 33.125 → 33.333 | +0.64% [+0.50, +0.77] | +1.09% [+0.64, +1.72] |
| Retract | 27.542 → 27.791 | +0.84% [+0.62, +1.06] | +0.57% [−0.00, +1.08] |
| Clear | 5.875 → 6.083 | +2.93% [+2.84, +3.54] | +3.48% [+2.76, +4.17] |
| Wheels | 12.083 → 12.042 | −0.34% [−0.35, +0.00] | −0.27% [−0.29, +0.00] |

The 128-part p95 improvement is 26.32% with a lower bound of 26.09%.
The four-part case costs about 0.21 µs more at p95. Its p99 upper
bound is +4.17%, the largest in the repeat. It takes the same short
path as before. This measurement cannot attribute the small slowdown
to a particular instruction. The repeat meets the [performance criteria](../../design/validation.md)
for the long stack on this machine. Across 4,411,000 timed updates
the state digest for each design was identical in both builds and runs.

An earlier experiment shared a list of nearby obstacles during the
remaining gear stroke and added two separating planes. It saved 8.02%
at p95 on the long stack in 120 pairs. We dropped that approach and
kept the original gear stroke calculation.

## Reproduction

Use two clean trees at `f03d8dbb`. Copy `src/gear_fixture.rs` from the
commit adding this report into both. In the candidate also copy
`src/robotics.rs` from that commit. For the exact timing sources omit
the `ram_carrying_a_gear_ring_matches_every_pair` regression test,
which was added after the timing sources were frozen. In the control
append this test module declaration to `src/robotics.rs`.

```rust
#[cfg(test)]
#[path = "gear_fixture.rs"]
mod gear_fixture;
```

Build from the root of each tree with separate target directories.
Set `BEFORE` and `AFTER` to the resulting library test executables.
Run the collector and the checks from the tree with this report.

```sh
RUSTC_WRAPPER= CARGO_INCREMENTAL=0 cargo test --release --frozen --no-default-features --lib --no-run
python3 -B benchmarks/parts/paired.py target/gear.csv.gz --collect-gear "$BEFORE" "$AFTER" --pairs 800
python3 -B benchmarks/parts/paired.py target/gear.csv.gz --suite gear --pairs 800
python3 -B benchmarks/parts/paired.py benchmarks/parts/gear-first.csv.gz --suite gear --pairs 300
python3 -B benchmarks/parts/paired.py benchmarks/parts/gear.csv.gz --suite gear --pairs 800
python3 -B -m unittest discover -s benchmarks/parts -p test_paired.py
cargo test --frozen --no-default-features --lib ram_carrying_a_gear_ring
```

[Verification and limits](../../tracker/13.md#moving-a-landing-gear-ring-13-p5)

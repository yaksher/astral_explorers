# Astral Explorers physics stall on 26 December 2026

PID 47212 was a debug build. It was stopped when first inspected. After resuming, the process used about one CPU core. In the three-second live sample, all 944 observations of the simulation worker were inside `Flight::probe_floor`. Of those, 924 included `Envelope::search`. In the last sample, 223 of 232 were still in that search.

## What held up the frame

The sixth of 12 debris entries was skimming Earth at 209.45 m/s horizontally. The collision radius was 25.10 m. The two captures were about 85 seconds apart, including debugger overhead.

| Quantity | First capture | Second capture |
|---|---:|---:|
| Common time before trial (s) | 25.641864351 | 25.641864351 |
| Start of current fragment sweep (s) | 25.643275819 | 25.643382054 |
| Target of current fragment sweep (s) | 25.649401327 | 25.649401327 |
| Initial clearance (nm) | 13.97 | 12.11 |
| Remaining probes out of 192 | 122 | 122 |
| Time covered to current lower endpoint (ns) | 0.120 | 0.123 |

The fragment's trial time differed by only 106 microseconds. A later reading showed a sweep starting earlier again at 25.643230004 s with the same target. The trial can be discarded and replayed. These readings do not establish a constant rate of advance or an infinite loop.

All four terrain edits were skid grooves with 2 m half-width and 0.32 m depth. The closest centerline was 8.27 m from the initial terrain sample and 6.98 m from the last. The projected path traveled 1.28 m. The sweep's search radius for terrain edits, including its 2 m margin, was 3.28 m from the initial point. Even that radius plus the groove's half-width fell short of 8.27 m.

The [terrain index](../../src/terrain/edits.rs#L345) uses the steepest groove in a 64 m cell. The [ground sweep](../../src/ground.rs#L734) used the resulting slope bound of 0.64, multiplied by the horizontal speed and the factor 1 + 1.5 × radius. This gave 5,181.89 m/s as a bound on how fast clearance might change. The captured values match that calculation. This is an upper bound on clearance change. The fragment was moving much more slowly.

The [search](../../src/ground/trace.rs#L174) can run through its budget and return only the small part it has proved clear. The [sweep](../../src/ground.rs#L646) accepts that partial result. The [fragment loop](../../src/debris.rs#L1043) starts a new search for the remainder with a fresh budget. The [worker](../../src/physics_worker.rs#L252) publishes only after the tick returns.

## Isolated check

Run the [search comparison](skid_stall.rs) from the repository root.

```sh
mkdir -p target
rustc --edition 2024 benchmarks/terrain/skid_stall.rs -o target/skid_stall
target/skid_stall
```

During diagnosis, ground height and normal matched clean terrain exactly at 1,025 points along the chord with all four grooves loaded. The nearest groove ran from (2113.8112, 6371008.0323, −466.4690) to (2115.4627, 6371008.0317, −466.8149) in Earth-fixed metres. The sample moved from (2105.7690, 6371008.0351, −464.5581) to (2107.0267, 6371008.0346, −464.8116).

The standalone comparison isolates the search using linear interpolation between 32 and 31 captured clearance measurements respectively. It holds the curvature bound fixed while varying the rate. It does not replay the complete crash.

| Bound supplied to the search | First capture | Second capture |
|---|---:|---:|
| Observed bound | 192 probes, 0.582 ns cleared | 192 probes, 0.493 ns cleared |
| Unreachable edit contribution excluded | 36 probes, touch at 37.97 ns | 36 probes, touch at 37.57 ns |

## Regression checks

The standalone comparison above holds the sampled gaps fixed. Run the following checks to exercise the actual [terrain bounds](../../src/terrain/edits/sweep.rs) and [moving hull](../../src/ground.rs).

```sh
cargo test --frozen --no-default-features --lib -- \
    grazing_debris t07_grazing_a_nearby_edit t07_first_contact_when \
    t07_forecast_keeps_the_first_rim sweep_tests shallow_slide ground_damage
```

The first captured chord sets the direction and speed for a tank at 14 nm clearance. The live test compares the first-contact time and final motion on clean ground, beside the recorded trough, and beside a crater of radius 2 m at (2096, 6371008.0351, −464.5581). These are synthetic flights derived from the sample. The original twelve-body state was unavailable.

The ground sweep also checks an approach and a departure in one search each. A separate pass over a narrow cut moves just one of the four normal samples across it. The start and end are clear. Compare first contact against an independent bisection for both the groove and the crater.

At higher speeds a search could exhaust its budget within 1 nm of first contact. The retry interpreted that gap as existing support and skipped the intervening rim. The forecast test checks the same crossing with and without a zero-delta-v node at 6 ms to vary the first step length. [Task 15-D5](../../tracker/15.md#collision-search-over-troughs-and-craters) records the results and the manual flight check.

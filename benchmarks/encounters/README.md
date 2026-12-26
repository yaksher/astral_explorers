# Encounter benchmark

Model 169 uses the [resized T-22](../../tracker/13.md#stock-part-scale) for stock flight checks. Tests that compare against independently integrated contact times use a 2.65 m diameter, 3.45 m long reference cylinder (`0xFF03`) or its wheel-equipped counterpart (`0xFF01`). Earlier timings below describe the builds measured.

Run the release timing probe without a display.

```sh
cargo test --locked --release --lib warp_population -- --ignored --nocapture
cargo test --locked --release --lib warp_sustained -- --ignored --nocapture
cargo test --locked --lib t02_fleet -- --nocapture
```

The [fixture](../../src/warp_fixture.rs) starts with a tank and separator and places copies of the separated part on circular coasts. Bodies have live attitude, thermal and collision state. This isolates distant traffic without raising the assembly limit. There is no rendering, networking or input processing in the measurements.

## Clear paths

Use a pilot at 1,800 km radius around Vale. On distinct shells, part *i* is 1,750 *i* metres farther out at a phase of 0.61803398875 *i* turns. On the shared shell, phase is *i* / (*n* + 1) turns. Distinct radii give a lower bound on separation. On the shared shell the angular differences are constant. Repeat in XY and YZ. The latter defeats a fixed X sweep.

The table records the first adaptive sweep at `95954f5` and its baseline. Values are local M3 Max medians of seven independent calls starting with empty search caches. Construction and cloning are outside the timer. The first call advances one 60 Hz tick, including a search as far as the 64 s track horizon. The second requests 64 s at the 1,000× setting, including the actual advance of every body. Each scene has 1,000 distant objects and one pilot. The test also runs 10 and 63 distant objects.

| Scene | Prior tick (µs) | Adaptive tick (µs) | Adaptive seek (µs) | Pairs overlapping the chosen axis |
|---|---:|---:|---:|---:|
| Distinct XY | 545 | 338 | 596 | 7,019 |
| Distinct YZ | 5,067 | 357 | 628 | 7,019 |
| Shared XY | 509 | 336 | 584 | 16,092 |
| Shared YZ | 4,827 | 373 | 612 | 16,092 |

At `1bd66f0` all four long seeks spent the 4,096-interval budget at time zero. The old tick sent 8,462, 500,500, 19,405 and 500,500 pairs respectively to the curved search. With [adaptive screening](../../src/intercept.rs) simultaneous separation excludes the remaining pairs without any curved intervals or casts. Every seek reaches 64 s. The budget is unchanged. The probe prints maximum times as well as medians. These isolated calls do not measure the full FLEET workload or long-run frame percentiles.

## Offscreen crossing

Put the last part on the pilot's orbit in the opposite direction with coincident centres at 32 s. For angular speed *w* and radius *R*, centre separation before the meeting is 2 *R* sin(*w* (32 − *t*)). Their direction of separation stays fixed. The parallel cylinders point along X. Require a hit when their cap intervals first overlap for XY, or when the transverse separation reaches the sum of radii for YZ. Check the first impact time within 50 ns, the closing speed within 1 µm/s and the clock of every body at the event.

Both 1,001-body Vale flights find the correct pair with 31 curved intervals and one detailed cast. A smaller ten-body control repeats the YZ encounter around both primaries. It stops on the first encounter at 31.999054053897 s around Vale and 31.993034799705 s around Lune for strides of 1, 20 and 3,840 ticks. Use the stride to control observation cadence with event stopping enabled. There is no new selectable warp rate. Dynamic powered traffic, articulated motion and full multi-vehicle playback remain separate checks.


## Reversing a distant target

Run these checks in a release build. The first includes a ten-body control
with an independent circular-track sampler. The second repeats the same
encounter with 1,000 released parts and compares it with disjoint shells.

```sh
cargo test --frozen --release --no-default-features --lib t02_reversal_matches_sampled_tracks -- --nocapture
cargo test --frozen --release --no-default-features --lib warp_population_trace -- --ignored --nocapture
```

At 4 s a central impulse reverses the last target's orbit. All other
shells stay at least 1,750 m apart. The reference follows the pilot
forwards and retraces the target's original circle backwards after
the turn, sampling at most half a diameter of relative travel at a
time. It bisects first entry to 0.1 ns. All schedules found one contact
at 32.006913863 s, within 50 ns and 1 µm/s of the reference. Only the
target's old orbit was replaced. The search detected the stale fleet
clearance on the next request.

The one-tick control uses ordinary flight. The 20-tick requests model
20× cadence with event stopping. The UI has no 20× rate. A direct
64 s request splits only at the scripted turn. Each body has one
primitive, so the comparison counts one exact test per unordered pair
per request (500,500 tests), less the actual detailed casts. The swept
column counts broad-phase axis overlaps across the run.

[Seven runs](warp-trace.csv) on an M3 Max with Rust 1.95.0 and the
simulation at `0b4d6094` yielded these median simulated seconds per
elapsed second. Times include flight advancement, with setup and the
reference sampler outside the clock. Other counts agreed on every run.

| Scene | Ticks/request | Calls | Sim s/s | Batches | Cache hits | Invalidations | Swept | Casts | Tests avoided |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Disjoint | 1 | 3,840 | 126.3 | 1 | 3,839 | 0 | 14,647 | 0 | 1,921,920,000 |
| Disjoint | 20 | 192 | 2,333.6 | 1 | 191 | 0 | 14,647 | 0 | 96,096,000 |
| Disjoint | 3,840 | 1 | 185,350.4 | 1 | 0 | 0 | 14,647 | 0 | 500,500 |
| Reversal | 1 | 1,921 | 125.6 | 4 | 1,919 | 1 | 42,840 | 1 | 961,460,499 |
| Reversal | 20 | 97 | 2,079.5 | 4 | 95 | 1 | 42,915 | 1 | 48,548,499 |
| Reversal | 3,840 | 2 | 17,010.3 | 4 | 0 | 1 | 43,266 | 1 | 1,000,999 |

### Live ships at warp

`warp_ship_trace` repeats the [same orbital tracks](#reversing-a-distant-target)
with 1,000 single-tank companions. Each has its own controls, vehicle
systems, clock and stored orbit. The pilot, timing, direction of each
orbit and target diameter are unchanged. Run both populations in one
release process and repeat seven times.

```sh
RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib t02_live_ships -- --nocapture
RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib -- \
  --ignored --nocapture --test-threads=1 warp_population_trace warp_ship_trace
```

All [seven processes](warp-live-347.csv) on stock model 347 (`bd3aface`
plus the fixture, Rust 1.95.0, M3 Max) agreed on the counters and event
times. Throughput is the median in simulated seconds per elapsed second,
including system updates. Other builds and a Vulkan run were active.
These are workload checks under load. Use paired builds to assess a
change in speed.

| Scene | Ticks/request | Live calls | Live sim s/s | Released sim s/s | Live swept | Live casts | Live tests avoided |
|---|---:|---:|---:|---:|---:|---:|---:|
| Disjoint | 1 | 3,840 | 49.8 | 96.5 | 14,648 | 0 | 1,921,920,000 |
| Disjoint | 20 | 192 | 133.6 | 1,948.9 | 14,648 | 0 | 96,096,000 |
| Disjoint | 3,840 | 1 | 16,470.6 | 139,294.3 | 14,648 | 0 | 500,500 |
| Reversal | 1 | 1,921 | 44.5 | 101.0 | 42,843 | 1 | 961,460,499 |
| Reversal | 20 | 97 | 151.4 | 1,556.9 | 42,916 | 1 | 48,548,499 |
| Reversal | 3,840 | 2 | 2,947.3 | 12,417.4 | 43,267 | 1 | 1,000,999 |

On disjoint paths the live roster reused a single search batch. The
reversal replaced only ship 1,000's conic, invalidated the fleet's
clearance once and required four search batches. Every ship reached
the pilot clock, and all three schedules found pair [0, 1000] at
32.006913863 s within 50 ns and 1 µm/s of the independent sampler.

### Comparing live ships at warp

Build both [release test executables](#comparing-two-fleet-builds).
Each process starts a fresh orbit for every combination of 9, 500 or
1,000 companions and four request schedules. Step advances one control
tick. Cruise and Reverse advance 20 ticks per request at the lowest
warp band. Reverse flips the last ship's velocity after request 35,
then stops at the independently sampled collision in request 120.
Seek repeats 64 s requests at 1,000× for a total of 7,680 s. The
fixture includes both the pilot and every companion's vehicle updates.
It excludes rendering, publication and the impulse itself.

```sh
for arm in before after; do
  bin="$BEFORE"
  if [ "$arm" = after ]; then bin="$AFTER"; fi
  "$bin" --ignored --nocapture --exact flight::intercept::fixture::warp_ship_saved_states > "target/$arm.log" &&
    grep '^complete,' "target/$arm.log" > "target/$arm.states" || exit 1
done
cmp target/before.states target/after.states || exit 1
python3 -B benchmarks/encounters/fleet_compare.py target/warp.csv.gz --warp \
  --compare "$BEFORE" "$AFTER" --pairs 86 --seed 231201
python3 -B benchmarks/encounters/fleet_compare.py target/warp.csv.gz --warp
```

The separate state run hashes the saved bytes of every ship at each
of 1,440 endpoints. In timing runs the fixture checks clocks, roster,
contact, casts and clearance resets, then hashes motion, mass and
search work outside the timer. Each process must match the first run.
Set `--reference` to a raw `warp_ship_workload` log to pin it explicitly.
Use one compiler and content revision for these digests. The archive
includes cold request 1, and the report uses requests 2–120
(10,234 warm requests per arm per scene and population).

### Clearing a fleet at warp

The [encounter index](../../src/intercept.rs) already limits its clearance
to the earliest atmosphere, terrain or primary boundary. Recompute the
horizon only after a key change or expiration. Before advancing a
clear flight, check control state and each ship’s own altitude limit.
An inert companion can sample its conic at the pilot’s accepted time.
One changing companion can lead if the pilot and all other ships can
follow. Multiple active guests, debris or an uncertain boundary retain
the ordinary synchronized solver. A bystander can keep its unchanged
hull during a speculative warp sweep. The participants still report
their first force change.

Use the two release library test executables [as above](#comparing-live-ships-at-warp).
Build the baseline at `c7292579` and the candidate from the commit
adding [the paired archive](warp-363.csv.gz). Compare the saved-state
files before starting the timed run.

```sh
"$BEFORE" --ignored --nocapture --exact flight::intercept::fixture::warp_ship_workload > target/warp-reference.log
python3 -B benchmarks/encounters/fleet_compare.py target/warp-363.csv.gz --warp \
  --compare "$BEFORE" "$AFTER" --pairs 344 --seed 231208 --reference target/warp-reference.log
python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/warp-363.csv.gz --warp
```

On Apple M3 Max, macOS 27.2.1, Rust 1.95.0, all 344 randomized process
pairs matched the baseline’s work and motion digests. The two separate
files with 1,440 full saved-state digests each had SHA-256
`6aa11af6800166fce42d0e7f2c71adcb069976a61d0a62ab504aacd9f9b9ecb2`.
Each build ran first 172 times. Each cell has 40,936 warm requests per
build. The absolute times pool requests 2–120. The percentages use the
median of per-pair percentile changes with 95% intervals from 10,000
resamples of entire process pairs. Negative is faster. Other builds and
a GPU readback benchmark ran on the same machine during collection.

**Physics thread CPU**

| Request | Companions | Pooled p95 (µs) | Paired p95 (%) | Paired p99 (%) |
|---|---:|---:|---:|---:|
| Step | 9 | 5.00 → 4.21 | −15.96 [−17.38, −14.01] | −18.85 [−23.06, −15.00] |
| Cruise | 9 | 26.12 → 7.83 | −72.41 [−72.89, −71.95] | −72.49 [−74.75, −71.19] |
| Reverse | 9 | 30.50 → 10.46 | −67.03 [−68.14, −66.01] | −15.10 [−16.43, −14.06] |
| Seek | 9 | 35.25 → 13.96 | −65.00 [−65.36, −63.96] | −60.25 [−63.10, −56.37] |
| Step | 500 | 150.83 → 118.25 | −21.89 [−23.38, −20.44] | −18.70 [−21.52, −13.08] |
| Cruise | 500 | 1,735.12 → 310.46 | −83.76 [−84.25, −83.44] | −79.41 [−80.44, −78.57] |
| Reverse | 500 | 1,793.54 → 319.79 | −80.75 [−81.58, −80.22] | −72.34 [−73.14, −71.39] |
| Seek | 500 | 2,361.04 → 652.96 | −72.37 [−73.07, −71.53] | −70.39 [−71.50, −69.28] |
| Step | 1,000 | 301.58 → 235.00 | −23.40 [−25.13, −21.52] | −13.81 [−19.23, −9.51] |
| Cruise | 1,000 | 4,646.79 → 628.96 | −86.90 [−87.39, −86.33] | −81.64 [−82.70, −80.84] |
| Reverse | 1,000 | 4,806.00 → 658.79 | −84.61 [−85.15, −83.97] | −77.32 [−78.04, −76.48] |
| Seek | 1,000 | 5,851.46 → 1,493.00 | −75.00 [−75.84, −74.33] | −71.94 [−72.90, −71.33] |

**Elapsed time**

| Request | Companions | Pooled p95 (µs) | Paired p95 (%) | Paired p99 (%) |
|---|---:|---:|---:|---:|
| Step | 9 | 4.71 → 3.88 | −17.26 [−18.94, −16.31] | −20.31 [−25.84, −16.71] |
| Cruise | 9 | 25.83 → 7.62 | −73.30 [−73.75, −72.97] | −74.08 [−75.90, −72.66] |
| Reverse | 9 | 30.25 → 10.12 | −67.87 [−69.04, −66.79] | −15.46 [−16.79, −14.17] |
| Seek | 9 | 35.12 → 13.71 | −65.57 [−66.10, −64.69] | −61.59 [−64.28, −58.24] |
| Step | 500 | 150.67 → 118.04 | −22.18 [−23.89, −20.70] | −17.53 [−22.61, −13.36] |
| Cruise | 500 | 1,772.08 → 310.46 | −83.78 [−84.28, −83.27] | −79.40 [−80.22, −78.71] |
| Reverse | 500 | 1,866.62 → 320.42 | −80.83 [−81.78, −80.17] | −72.71 [−73.79, −71.95] |
| Seek | 500 | 2,491.21 → 659.92 | −72.63 [−73.33, −71.76] | −70.64 [−71.56, −69.26] |
| Step | 1,000 | 302.00 → 235.25 | −23.81 [−25.58, −21.43] | −18.09 [−21.39, −12.29] |
| Cruise | 1,000 | 4,953.46 → 631.50 | −87.14 [−87.56, −86.50] | −82.16 [−83.10, −81.19] |
| Reverse | 1,000 | 5,287.21 → 674.88 | −84.78 [−85.33, −84.28] | −77.94 [−78.45, −76.86] |
| Seek | 1,000 | 6,425.12 → 1,534.96 | −75.51 [−76.15, −74.43] | −71.93 [−72.93, −70.95] |

The collision request is only one of 119 warm samples and can fall beyond
a process’s p99. For Reverse request 120, median CPU time fell from
120.50 to 103.81 µs with nine companions, 2,381.46 to 1,099.33 µs with
500, and 6,128.25 to 2,432.69 µs with 1,000. To reproduce, select
`scene=Reverse` and `frame=120` in the archive and take the median
of `cpu_us` by `distant` and `side`. Repeat for request 1 to measure
cold initialization. The 1,000-companion Reverse cold median rose from
2,906.42 to 2,981.04 µs. Its paired change was +2.93% [−0.60, +5.21].
The warm results do not establish a cold-start gain or a display deadline.

### Multi-part bystanders at warp

The `--assembly-warp` variant of [the live workload](#comparing-live-ships-at-warp)
keeps the pilot and the last ship unchanged. All other companions start
as identical eight-part assemblies (`KSP7 0 AaLaBaDaEaIaFaHa`), with
SAS and RCS off. Start each scene fresh, without a preliminary control
tick. There are 66, 3,994 or 7,994 parts in flight. The four scenes use
the `Stack` prefix so the tools can reject a single-part archive even
when the sample counts and clocks match. StackReverse still has one
cast and one collision in request 120.

```sh
for arm in before after; do
  bin="$BEFORE"
  if [ "$arm" = after ]; then bin="$AFTER"; fi
  "$bin" --ignored --nocapture --exact flight::intercept::fixture::warp_assembly_workload > "target/$arm.log" || exit 1
  "$bin" --ignored --nocapture --exact flight::intercept::fixture::warp_assembly_saved_states > "target/$arm.full" &&
    grep '^complete,' "target/$arm.full" > "target/$arm.states" || exit 1
done
cmp target/before.states target/after.states || exit 1
python3 -B benchmarks/encounters/fleet.py --assembly-warp target/before.log target/after.log
python3 -B benchmarks/encounters/fleet_compare.py target/assembly.csv.gz --assembly-warp \
  --compare "$BEFORE" "$AFTER" --pairs 86 --seed 231302 --reference target/before.log
python3 -B benchmarks/encounters/fleet_compare.py target/assembly.csv.gz --assembly-warp
```

### Reusing quiet assemblies at warp

An eight-part companion used to take a full vehicle step every time the
pilot requested warp. Now the [companion](../../src/companion.rs) can
retain a hull after a complete advance along an established coast.
Active controls, changing electrical loads, moving parts, contact or a
pending impulse prevent that shortcut. A cast participant still reports
its first force change. An unchanged hull remembers whether it can coast
at warp and whether its tanks and timers are quiet. Mutating the ship
clears both answers. Each request still checks the orbital clearance and
the selected warp band's minimum altitude.

**Reproduce the paired comparison**

Build the release library tests at `04d14d0a` (model 365), save a copy
of the executable and repeat with the [candidate](assembly-warp-365.patch).
Use `cargo test --frozen --release --no-default-features --lib --no-run`.
Use the [assembly instructions](#multi-part-bystanders-at-warp) and
[one-part instructions](#comparing-live-ships-at-warp) to verify the
work and saved states first. In the commands below `$BEFORE` and `$AFTER`
are independent copies. Keep the reference workload from the same fixture.

```sh
python3 -B benchmarks/encounters/fleet_compare.py target/assembly-pairs.csv.gz   --assembly-warp --compare "$BEFORE" "$AFTER" --pairs 344 --seed 231309   --reference target/before.log
python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/assembly-warp-365.csv.gz --assembly-warp
python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/assembly-controls-365.csv.gz --warp
```

On the M3 Max with Rust 1.95.0 the 1,440 full-state digest rows per
fixture matched exactly. The SHA-256 of the assembly rows was
`64f315d4871491e713547fdbc7a0b3b4a2ce15e9d2613d2cebf90d7d38b5c5fa`.
The one-part control gave
`6aa11af6800166fce42d0e7f2c71adcb069976a61d0a62ab504aacd9f9b9ecb2`.
Every timed run also matched the work counters and state at every request.

**[Eight-part assemblies](assembly-warp-365.csv.gz)**

Each executable ran first in 172 of the 344 process pairs. The absolute
times pool the 40,936 warm requests per build, scene and population.
Percentage changes use the median of paired percentile changes with
95% intervals from 10,000 whole-pair resamples. Lower is faster.
Builds and a GPU readback benchmark shared the machine. Treat wall time
as elapsed time under that load.

| Scene | Distant | CPU p95, µs | CPU paired p95 [95% CI] | CPU paired p99 [95% CI] | Wall p95, µs | Wall paired p95 [95% CI] | Wall paired p99 [95% CI] |
|---|---:|---:|---:|---:|---:|---:|---:|
| StackStep | 9 | 5.375 → 3.917 | −23.67% [−25.30, −21.43] | −9.16% [−15.39, −4.99] | 5.083 → 3.667 | −25.88% [−27.43, −23.32] | −11.44% [−16.65, −5.71] |
| StackCruise | 9 | 34.875 → 4.125 | −89.06% [−89.53, −88.62] | −80.51% [−85.78, −75.71] | 34.542 → 3.833 | −89.82% [−90.34, −89.57] | −82.95% [−87.22, −79.01] |
| StackReverse | 9 | 41.875 → 9.458 | −76.23% [−79.39, −69.45] | −14.98% [−17.44, −11.01] | 41.875 → 9.750 | −76.93% [−81.44, −70.12] | −15.48% [−17.68, −11.21] |
| StackSeek | 9 | 41.208 → 13.667 | −68.43% [−69.52, −67.03] | −51.09% [−53.67, −46.73] | 40.917 → 13.375 | −69.18% [−70.71, −67.71] | −50.43% [−53.45, −45.47] |
| StackStep | 500 | 196.792 → 96.375 | −53.03% [−53.72, −52.24] | −55.52% [−57.58, −53.40] | 203.500 → 96.292 | −53.14% [−54.05, −52.14] | −54.06% [−56.47, −52.37] |
| StackCruise | 500 | 2504.125 → 95.917 | −97.44% [−97.55, −97.31] | −97.21% [−97.48, −96.94] | 2693.208 → 95.750 | −97.48% [−97.65, −97.39] | −97.22% [−97.53, −96.87] |
| StackReverse | 500 | 2980.083 → 102.084 | −96.97% [−97.09, −96.82] | −55.02% [−57.75, −52.27] | 3915.750 → 102.292 | −97.11% [−97.44, −96.89] | −59.47% [−63.34, −56.99] |
| StackSeek | 500 | 3456.250 → 588.042 | −82.47% [−84.19, −81.49] | −80.38% [−81.61, −79.49] | 4884.875 → 595.250 | −85.38% [−87.12, −83.63] | −85.54% [−89.10, −82.39] |
| StackStep | 1000 | 548.666 → 173.875 | −61.27% [−64.82, −59.15] | −66.38% [−69.89, −64.01] | 620.417 → 180.666 | −62.04% [−65.38, −59.15] | −68.57% [−72.46, −64.25] |
| StackCruise | 1000 | 6795.292 → 154.791 | −98.11% [−98.25, −97.94] | −97.65% [−97.96, −97.35] | 11861.041 → 159.000 | −98.38% [−98.63, −98.23] | −98.00% [−98.34, −97.68] |
| StackReverse | 1000 | 7051.959 → 220.375 | −97.21% [−97.49, −97.06] | −56.54% [−58.00, −54.74] | 12244.792 → 226.000 | −97.92% [−98.14, −97.62] | −65.29% [−69.13, −61.78] |
| StackSeek | 1000 | 7629.458 → 1452.042 | −81.24% [−81.82, −80.20] | −76.79% [−78.14, −75.72] | 13398.292 → 1647.583 | −83.06% [−84.43, −81.84] | −78.48% [−79.83, −77.18] |

With 1,000 companions the assembly cruise fell from 6.795 to 0.155 ms
of pooled p95 thread CPU. The change also reached the one-cast collision
on request 120. Its median CPU time went from 11.521 to 3.256 ms, a
paired change of −70.59% [−71.16, −69.94]. The cold first request in
that scene fell from 5.877 to 4.999 ms, −11.86% [−14.10, −9.62].
The clearance shortcut still has limits. In StackSeek, 123 warm requests
exceeded 5 ms of CPU, 108 exceeded 1/60 s of wall time, and the slowest
elapsed request took 131.859 ms.

Earlier trials still scanned the tanks for every request. With 500
bystanders the upper bound for StackStep wall p99 was +13.04% in the
first trial. Remembering only the warp controls left the upper bound at
+14.92%. The final candidate skips unchanged closed tanks as well.
All 24 assembly p99 intervals now favour the candidate.

**[Single-part controls](assembly-controls-365.csv.gz)**

Use `--warp` with the single-part reference. The first 344 pairs
(seed 231310) gave a wide wall p99 interval for 9-ship Step,
+3.15% [−3.57, +10.50]. We repeated every scene with 1,032 additional
pairs (seed 231311) and the same executables. The archive keeps both
blocks in order, renumbering the second block from 345. Each cell
contains 163,744 warm requests per build. The widest upper bound for
p99 was +3.55%, again on 9-ship Step.

| Scene | Distant | CPU p95, µs | CPU paired p95 [95% CI] | CPU paired p99 [95% CI] | Wall p95, µs | Wall paired p95 [95% CI] | Wall paired p99 [95% CI] |
|---|---:|---:|---:|---:|---:|---:|---:|
| Step | 9 | 4.375 → 4.083 | −7.84% [−8.91, −6.66] | −0.53% [−3.45, +2.66] | 4.084 → 3.791 | −8.33% [−9.46, −7.08] | +0.00% [−4.05, +3.55] |
| Cruise | 9 | 7.708 → 4.250 | −46.20% [−46.70, −45.84] | −39.03% [−41.84, −35.98] | 7.417 → 3.959 | −47.97% [−48.30, −47.44] | −42.81% [−45.13, −38.98] |
| Reverse | 9 | 11.625 → 8.792 | −30.17% [−33.81, −27.44] | −2.35% [−2.74, −1.81] | 11.375 → 8.500 | −32.97% [−36.69, −29.25] | −2.54% [−3.14, −2.08] |
| Seek | 9 | 13.750 → 13.333 | −3.35% [−3.92, −2.74] | −2.19% [−3.38, −0.56] | 13.500 → 13.042 | −3.40% [−3.99, −2.80] | −1.94% [−3.32, +0.78] |
| Step | 500 | 135.791 → 98.292 | −21.29% [−22.55, −20.86] | −22.13% [−23.69, −20.68] | 136.291 → 98.084 | −21.17% [−22.05, −20.78] | −20.70% [−23.04, −19.11] |
| Cruise | 500 | 268.291 → 96.708 | −71.75% [−71.99, −71.39] | −71.32% [−71.68, −70.91] | 272.167 → 96.500 | −71.78% [−72.09, −71.42] | −71.17% [−71.57, −70.80] |
| Reverse | 500 | 341.667 → 104.208 | −70.63% [−70.93, −70.14] | −35.08% [−35.69, −34.39] | 354.500 → 104.750 | −70.52% [−70.93, −69.97] | −35.00% [−35.66, −34.12] |
| Seek | 500 | 596.166 → 549.250 | −6.10% [−6.62, −5.84] | −5.96% [−6.83, −5.51] | 615.708 → 559.791 | −6.25% [−6.75, −5.83] | −5.99% [−7.02, −5.45] |
| Step | 1000 | 276.125 → 200.250 | −24.14% [−24.87, −23.03] | −25.37% [−26.94, −24.08] | 289.041 → 201.000 | −23.79% [−24.83, −22.84] | −25.23% [−26.80, −23.46] |
| Cruise | 1000 | 618.209 → 209.250 | −73.08% [−73.48, −72.70] | −75.51% [−76.26, −74.71] | 661.125 → 210.167 | −73.23% [−73.71, −72.87] | −75.56% [−76.52, −74.67] |
| Reverse | 1000 | 1045.500 → 229.834 | −77.44% [−78.85, −75.71] | −56.92% [−60.31, −54.04] | 1297.625 → 238.875 | −77.47% [−79.32, −75.54] | −61.83% [−66.87, −56.31] |
| Seek | 1000 | 1884.750 → 1529.250 | −14.73% [−16.62, −12.59] | −16.43% [−17.81, −14.76] | 2713.458 → 1888.417 | −24.72% [−29.83, −20.44] | −28.85% [−35.07, −23.96] |

## Close formation

The formation row of `warp_population` places the same bodies 10 m apart along one prograde circular track. At `95954f5`, 64 bodies or more exhausted the search budget before advancing. With 1,001 bodies an ordinary tick took 20.72 ms median over five runs, including 610,773 curved intervals. After bounding relative acceleration it took 0.308 ms median over seven runs. The 64 s seek took 0.512 ms. The chosen axis admitted 1,478 pairs. All passed the simultaneous gap check without a curved subdivision.

For conics sharing one primary until the common horizon, the maximum difference in accelerations scales with the distance between the two paths. The [bound](../../src/intercept.rs) includes a curvature allowance between endpoints. Apply it relative to the pilot only when this tightens every sweep. A second bound applies to each surviving pair. The world still advances on its original conics.

`cargo test --locked --lib t02_formation -- --nocapture` puts a separator on a slightly larger orbit inclined by 0.035 radians. At ±32 s from closest approach, both radial Y gaps exceed the tank diameter. The paths with 0.5 mm of transverse overlap at closest approach touch on the flat ends at 31.9806181649 s. Moving the outer orbit 1 mm farther out leaves the whole interval clear.

## When the bounding spheres overlap

The tight row reduces spacing to 4 m. All 1,000 adjacent pairs have overlapping spheres. A fixed axis between the centres still separates the convex hulls. Let *g* be the free space between support planes after deducting the contact band and a rounding allowance, *v* the nonnegative closing speed on that axis and *a* the previous acceleration bound. Restrict the interval to the first positive solution of *v t* + *a t²*/2 = *g*, or the existing common horizon if earlier. A spin, an active steering target, moving gear or frame motion precludes this shortcut.

At `8617ab8` the 1,001-body tight row took 418 µs for the first tick and 637 µs for 64 s at 1,000×, medians of seven independent runs on the same machine. Of 2,280 pairs overlapping the sweep axis, 1,000 needed hull projections and none needed a detailed cast.

Run `cargo test --locked --lib warp_reuses_only -- --nocapture` to check reuse. Two steady tanks starting 2 m apart advance 1,600 s. Changing only angular momentum invalidates the gap on the next seek. The 1.4 m case starts rotating one tank at 1 rad/s after 0.1 s. At impact the transverse centre separation must equal half the height times sin(angle) plus half the diameter times (1 + cos(angle)) within 10 µm. The observed impact was at 0.25471916 s, within 1 µm.

## Repeated advances

The `warp_sustained` probe times successive calls on one live world for each stride. Each scene has 1,001 bodies. Check every clock, position and velocity against the analytic circular solution to 1 mm and 1 µm/s at the end of each run. The first two rows per scene represent 240 calls at strides of one and twenty control ticks. Then run 32 consecutive 64 s advances and three 1,600 s advances. The latter measure long seeks, with too few samples to estimate a tail percentile. The timer excludes setup and validation. Simulated seconds per real second refer to the stepping loop only.

At `8617ab8` the first tight 1,600 s request stopped at 256 s after 4,096 intervals. A [baked sphere](../../src/contact.rs) around a single rigid part now encloses the real convex pieces with their contact allowance. Keep the existing envelope for hinges, multipart deformation and ground checks. Tight 60 Hz ticks went from 322 to 225 µs median with 239 cached calls and no detailed casts. All 4,800 s completed using 28 curved intervals. The ordinary budget is unchanged.

| Scene | 1 tick p99 (µs) | 20 ticks p99 (µs) | 64 s median (µs) | 1,600 s median (ms) | Simulated s/s on long seeks |
|---|---:|---:|---:|---:|---:|
| Distinct YZ | 320 | 274 | 430 | 11.53 | 138,781 |
| Shared YZ | 274 | 280 | 421 | 11.50 | 131,516 |
| Tight YZ | 269 | 275 | 388 | 11.64 | 137,574 |

## Whole-orbit screening

When the request exceeds 64 s, the [orbit band search](../../src/orbit_band.rs) can clear up to 2,048 s in a single batch. It requires a single primary and well-conditioned ellipses that cannot reach the atmosphere, ground or a patch boundary. Sort expanded periapsis-to-apoapsis ranges. Within each overlapping group choose one common rotation vector. The unit direction to each body turns at specific angular momentum divided by squared distance. A bound on the difference from the common rotation at both apsides bounds angular drift throughout the group. Inflate by both that drift and the radial range before testing for overlap. A possible overlap returns the request to chronological screening.

For the same three 1,600 s seeks, all three scenes needed three batches each, down from 75 at `d67a9be`. Medians per seek were 6.55 ms for distinct shells, 7.30 ms for one ring and 7.98 ms for the tight formation. The calls still include each body's ordinary integration of the clear interval.

Use `cargo test --locked --lib t02_ -- --nocapture` for the controls. A 1,600 s request must find the counter-orbiting part just before 900 s around both Vale and Lune. An outbound ellipse around Lune must switch to Vale at about 600.167 s with the other body remaining around Lune. Both inclined cases request 128 s, which exercises the long search before the short one.

## Sampling a cleared arc

A single quiet released part can now use the original Kepler epoch once at the accepted end time after a clear search. The [advance](../../src/intercept.rs) takes the pilot's actual endpoint first. Bodies that rotate, burn, articulate or need thermal updates keep stepping. Any free assembly with internal degrees of freedom retains the ordinary fracture trial and retry path.

In `warp_sustained`, 240 ordinary calls per scene sampled 240,000 quiet bodies directly. The three 1,600 s seeks sampled 3,000. End states met the same tolerances. On the same machine the 60 Hz call medians were 69–70 µs, with p99 from 86 to 91 µs. Long seek medians were 111, 180 and 161 µs for distinct, shared and tight scenes respectively. These timings describe simple released parts on clean coasts.

`cargo test --locked --lib t02_mixed -- --nocapture` compares three released parts with ordinary advancement to 1,600 s. One is quiet, a second spins and a third cools from 800 K to 308.57 K. The positions, velocities, epochs, momenta, gear and thermal cells must match exactly. Compare body axes within 1e-9. A 100 s request that reaches an altitude limit after 0.4994494 s must leave the other body at precisely the same early endpoint.

## Unpowered crash survey

Run `cargo test --frozen --lib drop_survey -- --ignored --nocapture` and filter output for lines starting with `drop,`. Add `--release` before `--lib` for timing comparisons. The [fixture](../../src/ground/drops.rs) starts six loaded designs 1 mm above the pad with no ignition or automatic stabilization. Zero degrees is nose down, 90 is broadside and 180 is tail down. Nine angles and eleven speeds give 594 one-second drops.

Count bodies and paired wall tears at one second. Each fore section must have an aft section. The largest summed axial travel and upward speed of the wreck are sampled at 60 Hz. Speed is weighted by remaining mass, including every detached assembly and excluding discharged fuel. Divide it by impact speed to compare rebound across designs. Release energy is cumulative. Peak time is wall time for the slowest tick and includes retries.

## Measuring crash ticks

Run [wreck_perf](../../examples/wreck_perf.rs) in release mode. Each row times 900 calls to `Flight::step` at 60 Hz. The four combinations vary power after staging and steering during release. Every tick checks that time advances, all debris stays synchronized and the encounter limit stays clear.

```sh
cargo run --locked --release --example wreck_perf -- --cpu --all
cargo run --locked --release --example wreck_perf -- --cpu --scale 60
cargo run --locked --release --example wreck_perf -- --cpu 100
```

To repeat one row from a survey, use the release tick, booster count (1, 2, 3, 4, 6 or 8), throttle after release (`powered` or `cut`) and steering input (`turn` or `straight`). For example, replay the powered eight-booster turn released at tick 103 with `cargo run --locked --release --example wreck_perf -- --cpu --case 103 8 powered turn`. Substitute `--trace` or `--energy` for `--cpu` to compare tick digests or energy accounting. If no controllable stage remains at release, the individual replay exits with an error. Use `--survey` to keep measuring the other cases in a sweep.

On macOS, putting `--cpu` first adds calling-thread time, the work counters at the most CPU-intensive tick and both clocks at each peak. Omit it for the 16-column wall-time report on any host. The CPU clock brackets the wall clock, so small samples can report slightly more CPU time. A large elapsed spike with little thread time warrants checking scheduling and blocking before changing the solver. These measurements exclude the renderer, worker handoff and staging command itself.

Local M3 Max sample with the simulation at `7bc29f0`. The p95 column is the median of the individual runs’ p95 values. A run counts once in the final column if any tick exceeds the 5 ms physics target.

| Sweep | Runs | CPU p95 (ms) | Max CPU (ms) | Wall at CPU max (ms) | Runs over budget |
|---|---:|---:|---:|---:|---:|
| Two boosters, 36 release times | 144 | 0.280 | 10.031 | 10.055 | 5 |
| One to eight boosters, release 60 | 24 | 0.678 | 10.847 | 10.851 | 3 |

The largest CPU ticks both occurred under power with steering. Two boosters released at tick 100 needed 30 trials and 840 part casts at tick 389. Eight boosters released at tick 60 needed 45 trials and 1,381 casts at tick 390. These runs cover different contact histories and cannot be extrapolated to a large fleet. Compare the same release, pilot actions and resulting contacts when timing an optimization.

## Measure rest after staging and impact

Use `--rest` in place of `--cpu` with `--all`, `--scale 60`, a release tick or a single `--case`. For example, the following replay leaves a tank rolling past the first count.

```sh
cargo run --locked --release --example wreck_perf -- --rest --case 60 2 powered straight
```

The two counts at tick 5,400 include the pilot or wreck and all detached bodies. Each subsequent tick checks for full dormancy until tick 54,000. At 60 Hz these limits correspond to 90 s and 15 min. `check_tick` is the first fully parked sample at or after 5,400, or the limit if `all_asleep` is false. After parking, `held_60` checks that the next 60 ticks stayed quiet. The remaining columns sum collision batches, trials and casts over those ticks. The four follow-up fields stay empty if the run reached the limit with a body still active.

See [the model 207 results](../../tracker/23.md#measure-rest-after-staging-and-impact).

## Sliding across unequal caps

[Compare pressure, energy and CPU time](tilted_caps.md) as a full T-22 slips across an end cap. The seven approaches start at offsets from 0 to 400 mm. The pressure check covers the first 4 ms. The timed step covers 50 ms including release.

## Head-on contact convergence

Run `cargo run --locked --release --example compression_perf -- --cpu` for calling-thread times on macOS. Omit `--cpu` for elapsed times. The [probe](../../examples/compression_perf.rs) pairs three-part capsule stacks, 19-part Verniers, 16-part stacks and two assemblies at the current 64-part limit. The straight columns have an engine, one capsule and tanks between them.

Each pair starts on the rendezvous approach at 100 km. Reduce separation by 23 m before coasting to first touch. This keeps the slow approach nearly coaxial. Report actual closing speed after orbital drift. Nominal speeds are 0.5, 1 and 1.8 m/s. Warp must stop with zero impulse. Require one encounter, a positive opening speed on release and synchronized clocks.

Read the two peak columns from accepted substeps, including the largest mean normal force in newtons and the highest section load divided by its yield load on either vehicle. Compare those peaks, total impulse and dissipation against the same equations driven by requests every 1/30,720 s. A positive percentage is an overestimate. This checks temporal convergence. The independent loaded-cut reference remains in [T04](../../design/validation.md#t04--shared-loaded-cut-fixture).

For each scene run one warm-up, then 15 contacts from the same state. Report the median of each run’s slowest 60 Hz tick, and the worst tick across repeats. Restoring the starting state and seeking to first touch are outside the timers.

With the fixed 1/3,840 s step at `deb46b1`, local M3 Max release results showed maximum absolute errors of 9.744% for force, 0.058% for utilization, 0.014% for impulse and 0.080% for loss across the 18 cases. Median slowest ticks reached 5.512 ms for two 64-part stacks. The 1.8 m/s approach between 64 and three parts produced the largest force error. A separate offset case uses that same pair at 0.5 m/s without reducing the initial separation. Its centres drift about 0.24 m sideways. The general solver can take over before separation there.

### Step schedule

Use two local damping times of fine sampling, followed by an intermediate interval through twelve damping times. Then use 20 substeps per 60 Hz tick while the geometry and both responses remain compatible. On the same host, the largest absolute errors across the 18 approaches were 0.437% for mean peak force, 0.296% for peak section ratio, 0.159% for impulse and 0.230% for loss. The first force peak benefits from finer steps. The larger intervals after it slightly increase impulse and energy errors.

| Parts at nominal 1 m/s | Fixed substeps | Revised substeps | Fixed median slowest tick (ms) | Revised median slowest tick (ms) |
|---|---:|---:|---:|---:|
| 3 + 3 | 73 | 41 | 0.407 | 0.256 |
| 19 + 3 | 73 | 41 | 1.394 | 0.869 |
| 19 + 19 | 73 | 41 | 2.358 | 1.500 |
| 16 + 16 | 284 | 107 | 1.497 | 0.895 |
| 64 + 3 | 139 | 62 | 2.782 | 1.686 |
| 64 + 64 | 1,110 | 365 | 5.117 | 3.167 |

The maximum single tick in this run was 3.246 ms. These are local CPU measurements of an isolated head-on encounter. Keep the separate crash sweep for oblique, ground and multiple contacts.

### Off-centre compression and sliding

For a loose T-22 sliding in either direction, run `cargo test --frozen --no-default-features --lib t04_sliding_cap -- --nocapture`. [Compare total angular momentum](../../tracker/21.md#sliding-contact-with-a-full-t-22-21-s4) against free flight at the same epoch. Capture requires four flat witnesses. A loaded cap may turn with the pressure disk until its axis, rim height or surrounding clearance fails the tracking checks.

Run `cargo test --locked --lib t04_offset_contact_with_stabilization` for the full 24 m approach at 0.5 m/s between 64 and three parts with stabilization active. At first touch the centres are displaced 0.244 m sideways. Compare the next 50 ms at 60 Hz and 15,360 Hz. Both runs must open after a single impact, with matching impulse, loss and spin. An earlier handoff to the general solver gave 2,120 and 1,605 N·s respectively. With the moving pressure centre the two runs gave 2,535.96 and 2,535.92 N·s and lost 430.35 and 430.43 J. The smaller body retained 10.77 and 10.86 kg·m²/s about its centre.

The force acts at the centroid of compression on the inscribed disk. A fully loaded disk has mean squared radius along one axis of R²/4. As the rim lifts, integrate only the remaining circular segment. Linearize about the current depth, carry the wheel torque through the free response and solve the normal and sliding loads together. The tangential force is a viscous approximation along the current slip with a Coulomb limit. Roll resistance and static locking are outside this approximation.

Repeating the 18 approaches with the same local CPU timing gave maximum absolute differences of 0.345% for peak force, 0.555% for peak utilization, 0.155% for impulse and 0.230% for loss. The slowest median tick was 3.965 ms and the slowest single tick 4.188 ms. In the separate 168 crash replays the completion times, debris counts, impact counts and maximum trial counts matched the earlier run. Five release-time cases and three scaling cases had individual ticks above 5 ms. The worst was 11.266 ms. None stalled.

### Twisting contact

Two circular caps can have equal velocities at the pressure center while the material around the rim slides. The contact solver combines sliding speed and relative spin times an effective radius. Friction force and torque share one limit. Both frames and the bulk attitudes receive equal and opposite loads. For uniform pressure the mean radius is 2R/3. Tilt reduces the torque arm in proportion to the part of the pressure supported over the entire disk. A partial rim carries only the force at its moving center of pressure.

Run `cargo test --lib t04_spinning_tanks` with two tanks approaching at 0.5 m/s and turning at 0.01 rad/s. Rotation together leaves each at 23.17425 kg·m²/s. Starting with opposite spins leaves ±0.01147 kg·m²/s at 60 Hz and ±0.01264 at 7,680 Hz. The extra dissipation matches the loss of rotational energy (0.23174246 J). Sideways impulse stays below 0.000001 N·s. The normal impulse is 763.494 N·s in both 60 Hz runs.

Repeating `compression_perf --cpu` across all 18 approaches gave maximum errors of 0.345% for force, 0.555% for utilization, 0.155% for impulse and 0.230% for loss. The largest median peak was 4.027 ms and the slowest tick was 4.114 ms.

## Folding gear at a second hull

Run `cargo test --locked --lib intercraft::swing`. A four-foot ring swings in formation beside a cylindrical tank. Align the middle of the first shoe with the tank at maximum reach, halfway through a 60 Hz step. The endpoints miss by roughly 0.27 mm before moving the tank inward. Invert the cubic hinge law at the two radial crossings to get independent contact times. The test compares extension and retraction at 60, 120 and 480 Hz, including a tangent and a 10 µm miss.

For a 0.10 mm crossing during extension, the straight path missed at 60 Hz and hit at 5.240 ms at 120 Hz. The moving-link sweep gave 3.25465 and 3.25461 ms against 3.25464 ms expected. Retraction gave 3.24927 and 3.24923 ms against 3.24926 ms. A 10 µm crossing also transferred momentum, and the tangent and miss stayed within 1 µm/s of their original radial speeds. A loaded five-tank stack on the pad checked all four soles and four struts against the actual stalled pose. Free travel would have overshot by 8 mm.

The cast evaluates the hinge before body rotation and carries the contact patch at the resolved time. It retains the rigid solver for fixed parts. A load change within one trial uses the mean accepted phase rate, so the endpoint matches the ground solve. The trial still approximates body translation, flex and angular rate between endpoints.

In the separate 168 staging and crash replays, the elapsed simulation time, debris count, impact count and maximum trial count matched before and after. The highest p95 per-tick CPU time was 2.614 ms and the single worst tick was 12.316 ms. These replays check the ordinary path with fixed legs.

### Motor load on a second vehicle

Run `cargo test --frozen --no-default-features --lib intercraft::gear_load -- --nocapture`. Two parallel vehicles have no initial relative velocity. One has a capsule and four tanks on either side of its gear ring. The other has a T-145 with both tanks at 80%. The foot starts 1 mm away, 0.85 s into extension. The test compares the first 1.042 ms with free motion and follows the push for 200 ms at twelve update rates from 24 to 1,920 Hz, with a 3,840 Hz reference. The other checks cover two opposing drives with a reversal under load and a free stroke near a second vehicle.

At first touch the shoe matches an opening hull or brakes against an incoming one. Only the subsequent loaded interval can spend motor torque. Sum the angular impulse from all contacts on a ring, including friction. Linked feet run at the most loaded ring's speed. Two driven links pushing directly against each other share a speed reduction. Solve trial speeds from the same incoming motion and charge wear and energy once. A briefly unloaded joint can close a gap within the existing 0.12 mm support tolerance.

Moving gear follows the 960 Hz frame clock in a potential encounter. While the frame carrying the drive vibrates, the foot can lose and regain contact between samples. Use the aligned 1,920 Hz half steps for that interval, including when the motor is temporarily stalled. See [speed convergence and trial counts](../../tracker/40.md#powered-foot-convergence-40-s1).

In the [original torque-limit experiment](../../tracker/20.md#loaded-moving-contact), the first 1.042 ms gave the two vehicles 70.7 kJ of relative kinetic energy. The drive could have supplied at most 0.75 kJ even at peak free speed for the whole interval. With torque limited, that energy was 0.56 J. Continuous actuator load caused no impact notifications. Opposing drives matched their extension to within a millionth of the stroke before reversal.

These tests exercise free vehicles. The ground solve still handles the normal advance of a planted foot. A simultaneous encounter includes the ground in the impulse solve but the two solvers do not share a continuous motor state within each substep. In the original 168 fixed-leg staging and crash replays all event and maximum trial counts matched. Per-thread CPU times reached 2.58 ms for the highest p95 and 11.11 ms for the worst single tick.

## A turn that reverses within one tick

Run `cargo test --locked --lib t02_reversing_spin` and `cargo test --locked --lib t02_moving_sole`.

Two parallel reference cylinders coast at 100 km. The pilot starts with the angular impulse of 35 kN·m applied for 1/120 s and holds the opposite torque for 1/60 s. The start and end axes coincide. For angular acceleration magnitude *a* and duration *D* the intervening angle is *a t (D − t) / 2*. The advancing rim adds *h sin θ + r (cos θ − 1)* to its reach, with half height *h* and radius *r*. The peak is 0.554924 mm. Both endpoint poses miss the target by 0.454924 mm.

At `bcb1a6d` the 60 Hz step rejected this pair before a detailed cast. The [curved sweep](../../src/swing.rs) found it at 4.795572 ms. Separation speed was 0.01836119 m/s at 60 Hz and 0.01836120 m/s at 1,920 Hz. A tangent and a 0.1 mm miss gave less than 1 µm/s relative speed. Two opposed shoes swinging through their widest point had 0.017 µs and 0.135 µs timing errors at 0.1 and 0.01 mm overlap.

The cast uses a quadratic in the rotation vector through the starting rate and accepted endpoint. This is exact for the fixed-axis, constant-torque example. It approximates changes of axis during a step. A sustained contact can use the ordinary support solver within half the 50 µm position allowance. A new approach through an open gap still needs an intersection.

The 144 release-time and 24 scale cases above consumed 26.87 s of thread CPU on M3 Max, up from 25.02 s at `bcb1a6d`. The highest scenario p95 and p99 rose from 2.54 / 5.34 ms to 3.02 / 6.12 ms. The worst tick rose from 10.64 ms to 16.78 ms. Peak trial count fell from 132 to 105. These are single-machine stress replays with different post-impact states. They do not measure display deadlines.

## Contact on the launch apron

Run `cargo test --locked --lib t07_rotating_apron` and the 144 release-time and 24 scale cases above.

At `85e488b` one trial-heavy tick advanced 16 fragments 100 times, including repeats at shorter accepted times. Temporary timers attributed 77% of that tick to advancing debris. The first-contact search took 11%. On the rotating Vale apron, the height function already evaluates to zero and the surface is dry. The sampler now checks that bound before evaluating the noise field. It retains a margin for the normal stencil and uses the full field when a cut reaches the apron. The test compares both levels and normals to the full field at two rotation times and checks a cut centered outside the apron.

On M3 Max, thread CPU for the 168 cases fell from 26.87 to 21.50 s. The highest scenario p95 and p99 fell from 3.02 / 6.12 to 2.24 / 3.84 ms. The worst tick fell from 16.78 to 9.94 ms. Ten cases still contained a tick above 5 ms, down from 20. Simulated duration, hit count, debris count and peak trial count matched per case. These counters are a guard against skipping work. They do not establish equality of every body state.

## Comparing crash histories

Run each build with the same Rust toolchain and target. Keep timings separate from the extra history sampling.

```sh
cargo run --locked --release --example wreck_perf -- --trace --all > target/release-times.csv
cargo run --locked --release --example wreck_perf -- --trace --scale 60 > target/release-scale.csv
```

Compare each CSV with its counterpart from the other build. The first four columns select the scene. Tick zero is the first completed step. Use the first differing line to isolate a regression. The [per-tick digest](../../examples/common/crash_trace.rs) covers positions, velocities, attitudes, angular momenta, fuel, impact and heat damage, selected structural readings and new contact events. It omits working buffers and search statistics so the search can change independently. It is a 64-bit diagnostic fingerprint of selected fields. Matching hashes cannot prove complete state equality. The standard library can change the hash between Rust versions.

At `22c5e10` with this probe, 144 release-time runs and 24 scale runs produced 151,200 rows. The four common runs with two boosters released at tick 60 matched on all 3,600 ticks. A second scale pass matched all 21,600 rows. In that pass the six layouts first split by steering on tick 30, then by throttle on tick 60 as commanded.

## Exact terrain samples during retries

Run `cargo test --locked --lib t07_reloaded_cuts` and compare crash histories as above. During the heaviest eight-booster tick, temporary instrumentation counted 7,353 ground patch queries. Of these, 2,166 were off the flat apron. A stencil can sample the same body-fixed points during a trial, on an accepted interval and when resolving terrain support.

The [point sampler](../../src/terrain.rs) keeps 32 unfiltered samples per thread and checks the full direction and body on every lookup. Terrain edits are applied after lookup. Even snapshots with the same revision and different excavation histories can share these samples. The mesh sampler bypasses the table. The test compares both bodies and three snapshots at closely spaced directions with interleaved mesh queries.

On M3 Max, all 151,200 tick digests matched the baseline at `dac2d27`. In a separate timing pass thread CPU across the 168 scenarios fell from 21.50 to 20.51 s. Highest scenario p95 / p99 fell from 2.24 / 3.84 to 2.09 / 3.47 ms. The largest single step fell from 9.94 to 9.23 ms. Six scenes still had a tick above 5 ms. Individual extrema vary with machine load.

## Reusing the closest feature

Run `cargo test --locked --lib encounter` and compare the two crash histories. For the heavier subset, build the release probe in both revisions and pass each binary `--cpu --scale 60` followed by separate runs with `--cpu 110`, `--cpu 115` and `--cpu 145`. Alternate which binary runs first and take the median over four runs per build. This subset includes 36 scenarios per run.

In the [convex distance search](../../src/encounter.rs) the retained vertex, edge or triangle already has a closest point and witness on each hull. When a new support point arrives, test for an enclosing tetrahedron, then check only features containing the new point. Ties keep the existing witness. A temporary comparison against the exhaustive implementation at `9fae6a2` agreed on 4,691,852 witness pairs, including coincident, collinear, nearly flat and fully three-dimensional inputs.

On M3 Max all 151,200 replay digests matched. One full sweep used 21.05 s of thread time, up from 20.51 s in a separate run, with a worst tick of 8.76 ms. On the alternating 36-scenario subset the median total fell from 6.48 to 6.25 s. The median of the highest scene p95 / p99 fell from 2.21 / 3.74 to 2.08 / 3.37 ms and the median worst tick fell from 9.17 to 8.99 ms. These subset gains need not hold for every flight.

## Keeping the final ground sample

Run the same release, scale and alternating probes as in [Reusing the closest feature](#reusing-the-closest-feature). [Detached bodies](../../src/debris.rs) often reach the end of the [terrain sweep](../../src/ground.rs) unchanged. Keep the attitude for that exact time. A passive fragment with fixed contact sites can also keep the solid patch and signed clearance. Discard the sample on a shortened step or radial crossing. Recheck the ground after a change in mass, frame update or moving leg. A water entry surface is never a substitute for the rock underneath. Debug builds check the pose, patch and clearance by recomputing them on reuse.

On M3 Max, 151,200 tick digests matched `e560803`. The comparison also passed on `c4e2462` with stage pruning enabled in both builds. Across all 168 scenarios thread time was 20.77 s, with one 8.26 ms tick. In four alternating runs of the 36 demanding scenarios, median total CPU time fell from 6.226 to 6.073 s. The medians of the highest scenario p95, p99 and peak went from 2.13, 3.42 and 9.13 ms to 2.04, 3.22 and 8.59 ms. The busiest crash ticks still exceed 5 ms.

## Ground contact before a rebound

Run `cargo test --locked --lib t05_floor_strike`. Two horizontal reference cylinders start 2 mm apart. The lower one falls 25 mm to the apron at 20 m/s. Its neighbour is falling at 18 m/s, so the tanks are initially moving apart. The lower tank takes damage at 1.24973 ms and bounces into the second. A development build that discarded the impact time after damage predicted contact at 2.37938 ms.

The [ground solver](../../src/contact.rs) keeps the time it began pushing even if damage clears its contact data. When a trial straddles that time for a candidate body, [the pair search](../../src/intercraft.rs) retries the common interval up to that instant, then sweeps the rebound. A terrain projection also ends the smooth angular prediction. At 1, 2, 4, 8 and 32 subdivisions of a 60 Hz tick the first mutual hit was at 1.48032 ms with 19.51224 m/s closing speed. The spread was under 3 ns.

The [recorded flights](../mission/README.md) check the changed debris events on Lune. The five command files are unchanged. On M3 Max the 144 release and 24 scale scenarios used 20.59 s of thread CPU. The highest scenario p95 and p99 were 2.03 and 3.79 ms. Seven scenarios exceeded 5 ms on at least one tick. The highest peak was 14.81 ms at release 100 under power and steering. Crash trajectories changed, so compare timings across the full set.

## Reversing under thrust

Run `cargo test --locked --lib t02_thrust_reverses`. A T-22 and Pico move away under full thrust while a second tank catches up from behind. The gap closes and opens within one 60 Hz tick. With initial closing speed *a D / 2*, constant acceleration *a* and duration *D*, the peak approach is *a D² / 8*. If the maximum overlap is *p*, first touch is at *D / 2 − √(2 p / a)*. The equilibrated engine with 0.2 mm nominal overlap hit at 3.92383 ms, within 0.05 µs of that approximation.

At ignition the nozzle retracts about 72 µm. In the strike case the starting and ending clearances were 0.514 and 0.586 mm with a 0.128 mm overlap halfway through the unopposed step. At `6da2c2a` an endpoint chord could miss this strike. With [curved translation](../../src/swing.rs), the second tank gained 0.039544 m/s in the opposite direction. One, two, eight and 32 subdivisions agree within 1 µm/s for both starts. The smaller approach at ignition, the nominal tangent under load and the wider misses leave the second tank undisturbed.

[Each body](../../src/intercraft.rs) uses the difference between the initial velocity and the velocity along the endpoint chord. Subtract these vectors before bounding relative travel so shared gravity cancels. For relative difference *u*, add *u t (1 − t / D)* to the chord, bound point speed by an additional *|u|* and acceleration by *2 |u| / D*. This is exact for constant acceleration. Ground impulses still split a sweep. Recheck the actual contact plane after a shortened step when elastic motion can withdraw a fitting. A second face on a loaded pair can use the ordinary contact solver when both the starting gap and curvature error fit within 1 µm.

The [five flight replays](../mission/README.md) keep all nine contact groups and the same commands. Five Lune groups have updated numerical values. On M3 Max, two passes of the 168 crash scenarios took 21.43 and 21.78 s of thread time. The highest p95 / p99 were 2.11 / 4.50 and 2.25 / 5.11 ms. Worst ticks were 12.33 and 13.11 ms at tick 440 with eight boosters. Ten scenarios in each pass exceeded 5 ms. A run before curved translation took 20.59 s and peaked at 14.81 ms. These are different crash trajectories and some runs overlapped compilation or other replays. They measure the cost of the added collision coverage and do not establish a speedup.

## Rotating supports in a crash

Run `cargo test --locked --lib t05_turning_caps`. Two flush reference cylinder end caps turn together by 0.006 radians in one tick. The second centre follows its initial tangent. For initial spacing *L* the gap along the turning normal is *L (cos θ + θ sin θ − 1)*. The final gap is about 62 µm even though both caps project more than a centimetre across their original plane. Add a 20 mm/s approach decelerating to an equal retreat. Both endpoints stay the same, but the midpoint overlaps by about 68 µm. The first sweep clears. The second still requires a shorter step.

[Accelerating contacts](../../src/swing.rs) first use the original fixed plane. When the final faces have separated, the solver can interpolate close normals. Given bounds *V* and *A* on the relative point speed and acceleration, the curvature of each projected point separation is at most *A + 2 V |n₁ − n₀| / Δt*. Scale the permitted depth by the minimum length of the interpolated normal. Each span needs a lower bound over the entire interval. Up to seven extra poses can supply planes. An unclear result or an intervening motor stop still requires refinement. The support allowance remains 0.05 mm beyond the starting depth.

For an isolated comparison on M3 Max, take the slowest CPU tick of each of the 40 heaviest [crash runs](#measuring-crash-ticks) at `f2c468e`. One duplicate leaves 39 starting states. In a temporary build, keep the old solver up to each selected tick, clone the flight before stepping, then time the same step with the extra plane check disabled and enabled. Alternate order for eight paired samples per state, excluding the clone. The sum of the 39 medians fell from 168.71 to 138.33 ms. Trials fell from 2,026 to 1,711. Eight boosters released at 60 under power and steering took 13.21 and 7.37 ms at tick 440, with trials falling from 85 to 41 and casts from 2,408 to 1,141. The non-steering eight-booster tick 250 still needed 3,312 casts.

These checks change how the simulation subdivides a tick. Consequently later crash trajectories can diverge. Across the full 168 runs, the previous build took 21.75 s of thread CPU, with the highest scenario p95 / p99 at 2.15 / 4.59 ms and a 13.16 ms maximum. Two passes with turning planes took 21.10 and 21.46 s, with p95 / p99 at 2.12 / 3.79 and 2.21 / 3.93 ms. Peaks of 8.35 and 8.66 ms occurred after a powered, steering release at tick 120. Nine scenarios exceeded 5 ms on at least one tick, down from ten. The [five recorded missions](../mission/README.md) retained their command streams and nine reference contact groups.

## Separating after an impact

Run `cargo test --locked --lib t05_turning_caps` and `cargo run --locked --release --example wreck_perf -- --cpu 120`. In the powered, steering run at `89fb5af`, tick 405 repeatedly detected contact on the same two parts. The faces began 6.08 nm apart and were separating. The closest simplex can reach the numerical tolerance while its best support plane still suggests an overlap.

[Recover a plane](../../src/encounter.rs) by querying the faces 1 µm farther apart when the first projection is ambiguous. Check the resulting normal on the **original** geometry. A just-unloaded, opening pair can [reject an early repeated touch](../../src/swing.rs) only after bounding a strictly positive gap over the sweep. This proof has no allowance for penetration. It can use up to 24 extra poses. New faces, closing contacts and uncertain spans retain their casts. With a 6 nm initial gap the rotating-cap test clears the opening motion and rejects the same proof after adding a 3 mm/s inward drift that briefly closes the gap.

On M3 Max the first 405 ticks of that run matched the previous digest sequence. Tick 405 fell from 131 trials and 2,099 casts to eight trials and 112 casts. The previous run measured 8.66 ms of thread CPU there. A diagnostic build that cloned the starting state outside the timer measured 0.82 ms at the median of 11 repeats. In the ordinary benchmark the scenario peak moved to tick 379 at 4.55 ms.

[Trace comparison](#comparing-crash-histories) with `89fb5af` found matching digests throughout 164 runs, including all 24 scale runs. The four differences start at ticks 405 and 396 with powered releases at 120 and 125, and at 797 and 358 for unpowered and powered releases at 270, all with steering. A diagnostic build additionally checked 513 uniformly spaced poses on each of the five rejected spans. The smallest sampled gap on each was positive, ranging from 3.6 to 42.8 nm. The chord bounds remain the acceptance test. All four runs kept their debris counts. Across all runs the highest p95 / p99 were 2.16 / 3.90 ms, the peak was 7.89 ms, and eight scenarios crossed 5 ms at least once.

A separate experiment rejected tapered profiles by their axial and radial projections. Eight boosters at release 60 under power without steering took 2,128 detailed casts at tick 253 instead of 3,682. Across the 24 scale cases, thread CPU time changed from 5.405 s to 5.402 s. The extra tests were left out.

## Transient solver scratch space

On M3 Max, sampling the first four seconds of `wreck_perf --cpu --scale 60` at 1 ms intervals put about a quarter of the leaf samples in [the structural solve](../../src/transient.rs). A temporary counter at `Step::solve` recorded 1,119,345 solves with two active members across the scale run. The fixed stack capacity is 64. Previously three 3,072-byte arrays were initialized in full on every solve, plus the active-set and response buffers.

The solver now initializes only the active span. Each scratch slice is filled before it is read. The member ordering, arithmetic, tolerances, step limits and solver capacity stay the same. The [crash histories](#comparing-crash-histories) matched all 151,200 digests against `099fcd9`. Specializing the two-part case gave no consistent extra saving in the scale run and was left out.

For one pass run the following in a release build. Compare with the parent using the same toolchain. Each pass covers 24 scale runs plus 12 release runs. Sum `cpu_total_ms` and separately take the highest `cpu_p95_ms`, `cpu_p99_ms` and `cpu_max_ms` across the 36 rows.

```sh
cargo build --frozen --release --example wreck_perf
target/release/examples/wreck_perf --cpu --scale 60
for tick in 110 120 125; do
    target/release/examples/wreck_perf --cpu "$tick"
done
```

Four paired passes alternating execution order gave the following medians. Some runs overlapped other development work. The total times ranged from 6.74 to 7.74 s before and 6.29 to 6.93 s after. This measures the physics thread in crash replays. Full-panel frame delivery remains a separate check.

| Build | Total CPU (s) | Highest p95 (ms) | Highest p99 (ms) | Highest tick (ms) |
|---|---:|---:|---:|---:|
| Before | 6.846 | 2.174 | 3.853 | 7.835 |
| Active slices | 6.462 | 2.027 | 3.639 | 7.277 |

## Contact during free precession

Run `cargo test --locked --lib t02_precession_grazes`. The [coast rotation](../orbit/README.md#free-precession) also applies between contact endpoints. If the trial stays in free motion with constant angular momentum, inertia and fitting poses, transform each piece by the roll and precession at query time. For precession vector *p* and initial roll *r*, the inertial angular velocity is *p + Rₚ(t) r*. Its magnitude and the angular acceleration magnitude *|p × r|* are constant. Use these in the bounds for the entire piece and any moving linkage. A projected ground pose disqualifies this path.

A reference cylinder turns past a second tank's flat end. Its nose projection toward the other cap is *x = 0.6 cos(4.5 (t − D/2))* in a 60 Hz interval of length *D*. With half-length *h* and radius *r* the farthest point reaches *h x + r √(1 − x²)*. The test inverts this expression and cancels the leading differential gravity term at the midpoint. It checks a single call at 50× warp and two, eight and 32 ordinary steps. Both endpoints are clear.

With the previous approximation at `0042087`, the nominal tangent gave the neighbour about 0.30 mm/s in a diagnostic with equal initial velocities. A 1 µm overlap registered about 5.8 µs early. With [two-axis casts](../../src/swing.rs) and a 1 nm skin on this trajectory, the largest time error for 0.1–100 µm overlaps in the corrected fixture was 0.54 µs. Tangency and the 0.1 and 1 µm misses left the target undisturbed. At 100 µm the final speed change still differed by about 1.4% with 32 steps. Contact point accuracy on the second cap is a separate check.

Halving the skin for every moving link changed all 168 crash histories and shifted two Lune contact times by picoseconds. Restricting it to the analytic turn retained all 151,200 tick digests and the nine recorded mission contact groups.

## Rim velocity on a circular cap

Run `cargo test --locked --lib rotating_rim_witness` and `cargo test --locked --lib t02_precession_grazes`. The first test separates a tilted rim and the wide end of a frustum by 15 nm. At `b8663fa` the normal distance was small but the contact arm missed by 0.267 mm in either query order. For a spinning part this changes the point velocity. In the precession case 32 steps produced a second push 57 µs after the 100 µm strike.

Once a cast or support query accepts a point, [check the two circular caps](../../src/encounter.rs). When exactly one faces the normal, project the opposing support onto that disk. If it lies inside and the separation is nonnegative the two points attain the separating-plane distance. Use their midpoint for both arms. Keep the original search intervals, overlapping contacts, rim pairs and parallel patches. The opposite, narrow end of the test frustum stays clear.

At 100 µm, the speed imparted to the second tank was 18.646592–18.646635 mm/s across the four time steps. The previous 32-step case reached 18.90349 mm/s. Across 0.1–100 µm the widest speed spread was below 0.00038 mm/s. The tangent and misses stayed clear.

The five recorded flights and nine contact groups matched byte for byte. The [crash sweep](#measuring-crash-ticks) changed 130 of 168 histories after contact. All progressed. A run took 19.49 s of thread CPU over 151,200 ticks, highest scenario p99 4.18 ms. The worst tick, 17.18 ms, repeated on tick 858 of the one-booster powered straight release at tick 60. A diagnostic counted 11,873 ground gap samples in searches longer than 20 probes there. Measure this terrain case separately from the rim fix.

## Competing hits during a reversal

Run `cargo test --locked --lib t02_reversing_spin`. The last case puts two neighbours on opposite sides of the turning tank. One end reaches across 0.328 mm at 3 ms and the other across 0.283 mm at 2.5 ms. At `43d8bd0` testing the later hit first reduced the rotational allowance to 0.126 mm. Even with the 0.12 mm support band, the bounding box rejected the closer neighbour. Traversing in reverse found the correct 2.5 ms contact.

The displacement term *k t (1 − t/D)* for a trial of length *D* peaks at *k D/4*. Cutting the search off at *T < D* only justifies reducing the uniform rotation and linear motion by *T/D*. Retain the full deviation for translation and rotation in the [box check](../../src/intercraft.rs). Both orders now select the nearer tank within 1 µs. The wider bound retained all 168 crash histories and the five mission files.

## Resuming an approach near the floor

Run `cargo test --locked --lib t07_clear_prefix`. In a 2 ms interval the clearance in metres is *g − 5 t (0.002 − t)*, with *g* about 50 nm. The part is clear at both ends. The [sweep](../../src/ground.rs) used to treat the 100 nm tolerance for accepting a response as proof of support at the beginning of the interval. At `52302c2` this missed the entire crossing. Sweep positive gaps above the 1 nm tangent resolution unless the surface carried load at the preceding endpoint. Keep the existing tolerance for applying an impulse to a predicted touch. The first root agrees within 50 ns.

Of 168 crash histories, 103 changed. The one-booster powered straight run released at tick 60 now diverges at tick 823, before the costly terrain sweep at 858. Its new peak of 1.97 ms does not time that earlier workload. One full run took 19.62 s of thread CPU with a highest scenario p99 of 3.62 ms and a peak of 7.18 ms. Seven scenarios exceeded 5 ms on at least one tick.

## Crossing one slope sample

Run `cargo test --locked --lib t07_crossing_a_crease`. A tank travels at about 138 m/s across the site of the one-booster crash. One of the four points used to calculate the slope crosses a ridge. The terrain height and the other three samples stay smooth. With clear endpoints 6.51 ms apart, ending clearances of 2.67 and 2.69 mm give shallow hits near 1.943 and 3.348 ms. At 2.70 mm the tank clears the ridge. The check brackets the incoming root independently, allows 1 µs and requires at most one additional search after a clear prefix. The previous bound exhausted 192 probes after just 0.146 ms in all three cases.

[Ground search](../../src/ground.rs) now uses a midpoint already sampled by [the subdivision](../../src/ground/trace.rs). Estimate travel to each endpoint using the horizontal speed bound for the whole interval. Project the slope samples at the measured floor radius. Remove the additional corner rate for both halves only if [all five paths](../../src/terrain.rs) are clear of corners. The sibling interval keeps its original bound. Motor stops, nearby terrain edits and pole crossings keep their uncertainty.

To isolate the cost of the [earlier replay](#rim-velocity-on-a-circular-cap), a temporary release build restored the old 100 nm starting-gap threshold on the `fba90db` source with the new terrain search. The powered straight one-booster run matched all digests through tick 857. Tick 858 went from about 17.2 ms to 3.21–3.44 ms elapsed in three timing runs. Searches longer than 20 probes used 1,612 samples in that tick, down from 11,873. The live build keeps the 1 nm threshold.

On `d2011a9`, all 80 scheduled mission runs and 88 restores passed. All five mission files and the nine contact groups matched a recording made without the terrain change. Five groups differed from the older checked-in log after tank damage changed. An eight-booster, unpowered, steered crash stopped at tick 206 on both builds with identical preceding digests. That pair needs a separate cylinder check.

## Skew booster walls

Run `cargo test --locked --lib skew_booster_flanks` and `cargo run --locked --release --example wreck_perf -- --cpu --scale 60`. At `d2011a9` the eight-booster, unpowered, steered replay reached its refinement limit on tick 206. Two cylindrical walls were 60.51 nm apart. The simplex returned an interval straddling the advancement margin. Repeating the distance query at the same pose could never decide it, even with a 0.16 ns trial.

For axes *x, y* separated by *d*, let *n = x × y*. The nearest axial coordinates are *(d × y) · n / |n|²* and *(d × x) · n / |n|²*. When both fit and the cylinders are separate, use the common perpendicular and subtract both radii. Nearly parallel cylinders can share a long span. The [solver](../../src/encounter.rs) permits a midpoint there only if two points inside the solids and an independent plane bound agree within 0.1 nm. Other cases retain the convex query.

The test checks a 60.5 nm gap in both query orders and with the second axis reversed, then a 20 km/s impact. A diagnostic sweep over 11 angle decades, 80 angles per decade and five axial offsets had no false hits in 4,400 clear prefixes and no missed or mistimed strikes in 4,400 transverse passes. The midpoint can differ from the infinite-line contact location on a nearly parallel surface.

The failing replay retained all digests before tick 206 and completed 900 ticks with a peak of 3.26 ms. All 168 runs advanced. Highest scenario p99 was 3.85 ms. Three cases exceeded 5 ms, including a 15.44 ms spike on a powered, steered eight-booster run at tick 508. Four alternating passes over the 20 two-booster releases at ticks 60, 100, 110, 120 and 125 gave median totals of 1.846 s before and 1.842 s after, too close to claim a speedup. The five mission files and all nine groups agreed with the tank-damage baseline through 80 replays and 88 restores.

## A panel turning past a tank

Run `cargo test --locked --lib t05_turning_caps`. A tilted panel edge and a tank wall start 13 nm apart and turn at 4.5 rad/s. With angle *θ = 4.5t*, the projected gap in metres is *13 × 10⁻⁹ + 0.55(cos θ + θ sin θ − 1) + vt cos θ*. At +1 µm/s the gap grows throughout the 174 µs pass. The old sweep reported a touch after 0.4 µs. At −1 mm/s the endpoints still clear but the edge crosses the wall before halfway. The test requires the second hit.

For a new, very early candidate moving apart, [the sweep](../../src/swing.rs) can now try the [turning plane](#rotating-supports-in-a-crash) even if these features were never loaded together. Every accepted span needs a **positive** lower bound on separation, including roundoff. A failed proof keeps the original hit. The allowance for a resting contact does not apply.

To recover the spike on `663d2ef`, a diagnostic release build enabled this change only from tick 508 of the powered, steered eight-booster replay at release 60. All 508 earlier tick digests matched. The tick took 13 trials and 171 casts instead of 144 and 2,789. Three elapsed measurements were 2.17–2.25 ms versus the earlier 15.44 ms. An independent check projected the cylinder and box onto the cross products of the cylinder axis and each box edge at 4,097 times during the skipped 619.45 µs. The smallest sampled gap was 12.92 nm. These samples were diagnostic only.

With the change enabled from launch, eight of 168 crash traces changed on that revision. All completed. The worst per-scenario p99 was 3.85 ms and two runs had a tick over 5 ms, peaking at 5.66 ms. Timers measured thread CPU time per simulated tick. After integrating the release timing change in `1bc3472`, all 168 runs again completed. The worst p99 was 3.24 ms. The powered, steered two-booster run at release 145 hit 8.60 ms on tick 366. Five repeats of that scenario peaked at 8.56–8.94 ms.

## Short chords on a fast turn

The second panel case in `cargo test --locked --lib t05_turning_caps` starts 8 nm clear at 12.5 rad/s with a 0.1 m offset. Its [exact gap](#a-panel-turning-past-a-tank) increases for the outward pass. At `f473f3d` the cast detected a hit after about 31 ns. An inward motion of 1 mm/s still closes this gap and opens it again inside one step.

For two equal endpoint gaps *g* after rounding allowance, the maximum deviation of a chord of duration *h* is *k h²/8*. On a new contact, [choose the next sample](../../src/swing.rs) using that estimate and the average change in plane normal over the remaining time. Recompute *k* from the actual planes at both ends before accepting any span. The 24-probe limit and the positive separation requirement are unchanged. Loaded contacts keep the original search.

A diagnostic release build with the experimental ground search reproduced a costly pass at tick 449 of the powered, steered eight-booster crash released at 60. The search kept doubling its span and then halving it again. On trial 200 the search had proved only about 38 of 174 µs clear after 24 samples. The simulation accepted a candidate about 25 ns from the start. Enabling the new estimate on tick 449 reduced 1,201 trials and 40,623 casts to 52 and 1,305 with the same incoming state. That tick took 8.15 ms elapsed, down from 213.50 ms in the uninstrumented run.

On the committed ground search, all 144 two-booster histories and 22 of 24 scale histories matched. Comparing the two proofs on each scale run identified six extra strict clearances and no losses. All five mission files and nine contact groups matched through 80 scheduled runs and 88 restores.

## Steep ground approaches

Run `cargo test --locked --lib t07_steep` and `cargo run --locked --release --example wreck_perf -- --cpu 145`. The powered, steered two-booster crash repeatedly projects the rigid hull onto the ground as a member flexes away. On tick 366, 143 searches longer than 12 probes took 3,627 samples. They were all on smooth terrain.

When an endpoint is below ground and the gap drops faster than the curvature allowance, [use the last two samples](../../src/ground/trace.rs) to estimate the next crossing. Keep a separate bracket. For a prefix with positive endpoints *a* and *m* and curvature allowance *e*, the lower bound is *(1−u)(a−ue) + um*. If *e ≤ a*, every point on the hull stays clear. For the whole bracket with drop *D* and last gap *b ≤ 0*, the lower bound is at least *b + (1−u)(D−e)*. This can certify the last epoch to the same 0.1 ps tolerance as subdivision. Flat or out-of-range estimates, uncertain prefixes and exhausted guesses fall back to the original search. The two methods share the same probe budget.

The regression includes a different part reaching the ground before or after the first part. A separate diagnostic generated 100,000 pairs of quadratic gaps *(r−t)(v−kt)* with the first root inside a step of 10 µs to 15.85 ms, speeds between 0.1 m/s and 20 km/s and *|k|* bounded by half the speed divided by step duration. The lowest site changed between endpoints in 77,452 cases. Including restarts at 70 certified prefixes, samples fell from 3,477,156 to 2,283,830. Every hit matched the earlier analytical root within 4.3 ns. The largest early gap was 0.663 nm.

A diagnostic build enabled the change only at tick 366. All 366 prior digests matched `06260ce`. Median elapsed time over five runs fell from 8.47 to 4.54 ms with 63 vehicle trials and 555 casts in both. With the search active from launch, 123 of 168 crash histories changed. All advanced. Worst per-scenario p99 was 3.55 ms of thread CPU. The straight powered eight-booster run at release 60 exceeded 5 ms on its worst tick at 5.26 ms. Five recordings and all nine contact groups matched through 80 scheduled runs and 88 restores.

After integrating `3d92846`, all 168 crashes advanced again. The worst p99 was 3.70 ms and the same eight-booster tick peaked at 5.26 ms.

## Collision at engine cutoff

Run `cargo test --locked --lib t02_cutoff_inside`. In a 100 km orbit a tank and motor approach a second tank. The fuel lasts half of a 60 Hz tick, about 8.33 ms. Test three starting gaps and run each with the motor on the pilot and on the released vehicle. Compare one tick, a manual split at depletion and 16 equal subdivisions. Both vehicles must reach the end with exactly one collision.

For the 3.526 mm gap at `53d0ad1`, using one accelerating chord through burnout placed contact at 11.785 ms. Splitting at exhaustion brought it to 10.450 ms. The remaining error came from about 26 µm of tank compression. The structure lost that deflection at the first unloaded step while the sweep spread it across 8.33 ms. Shortening the transition gave 10.416238 ms against 10.416231 ms at finer steps. The other gaps hit at about 4.256 ms under power and 8.334 ms during unloading.

- The [common sweep](../../src/intercraft.rs) ends at the earliest fuel-source change of a candidate. A [released assembly](../../src/debris.rs) already knows this time. The [pilot](../../src/flight.rs) clips the sweep when mixing the actual main and reaction demands. A clear interval needs no new global stop.
- An assembly that loses its static deflection on entering a coast sweeps through its change of shape. Keep that transition within 1 µs, shortening it for relative translation and spin above 500 m/s. This approximates the existing static unloading law. It does not assign a material propagation speed.

On `1a9fa33` with the fix, all six single-step contact times matched the explicit split. All 151,200 crash tick digests matched the unmodified build. The highest scenario p99 was 3.55 ms of thread CPU and the peak was 5.26 ms at tick 213 on the powered straight eight-booster run released at tick 60. Five mission files and nine groups matched across 80 scheduled runs and 88 restores.

## Initial clearance and overlap

Run `cargo test --locked --lib oblique_box_edge` and `cargo run --locked --release --example wreck_perf -- --cpu --scale 60`. For the full replay comparison run with `--trace --scale 60` and `--trace --all`. The powered eight-booster release without steering presses two adjacent sections of a tilted booster nose against the capsule rim.

At tick 213 the [choice of motion model](../../src/intercraft.rs) and the first step of the cast often asked the same distance question. Probing [convex distance](../../src/encounter.rs) on `a4780b1` counted 3,303 calls to `gap_until` across the 1,959 candidate casts. The revised step made 2,570 calls for the same candidates and the same 24 trials. Two facts about the initial query suffice.

- A separating plane gives a lower bound on distance. Skip the cast only if this exceeds the entire relative travel plus the support band. Travel includes translation, rotation of each tip and the maximum departure from the chord. Moving gear and free precession keep their separate paths.
- A negative signed gap requires completing the same convex query for either tolerance. Reuse its normal, depth and both lever arms for this immutable pair. The analytic box, cylinder and sphere casts still run before this shortcut. Positive skin contacts and future poses still need their own check.

On the M3 Max, six alternating pairs of release runs compared the 24 scale cases plus releases 110, 115 and 145 in all four control combinations. The median peak for eight powered boosters flying straight dropped from 5.381 to 4.888 ms of thread CPU time. Median total time across 36 cases dropped from 5.587 to 5.488 s. Three of the 216 timed case runs still crossed 5 ms, reaching 5.072 ms. All 151,200 tick digests across the 168 crashes matched. A separate full run peaked at 4.854 ms with a worst per-case p99 of 3.588 ms. These are simulation timings on one machine.

## Tumbling twin tanks

Run `cargo test --locked --lib t02_tumbling_tanks`. Two reference cylinders mounted side by side give three distinct moments of inertia. Hold the assembly rigid and fix the centres to isolate angular motion. At mid-tick the outer tank's rim touches the flat cap of a third tank with zero normal speed. Both endpoints are clear by at least 0.39 mm.

The [sweep](../../src/swing.rs) fits a fifth-degree rotation vector once per coasting assembly. Its initial spin, angular acceleration and derivative of acceleration come from the body equations. The final attitude and spin close the curve. Bounding the derivatives of each power of normalized time gives tip speed and acceleration bounds shared by all parts. A symmetric assembly retains its two exact rotations.

For an independent time reference, start at the midpoint orientation specified in the test and integrate the three axes [backwards](../orbit/README.md#driven-turns-and-free-tumbling) to each candidate time. Project the outside rim onto the cap normal. Its support is *d x + h y + r √(1−y²)* for column offset *d*, half-height *h*, radius *r* and normal projections *x*, *y* of the lateral and longitudinal axes. Bisect the approaching half of the tick. Doubling the reference integration from eight to sixteen steps changed times by less than 0.001 ns.

| Peak overlap | Reference A (µs) | Reference B (µs) |
|---|---:|---:|
| 100 µm | 6787.471636 | 4194.651245 |
| 10 µm | 7844.244496 | 7039.325128 |
| 1 µm | 8178.645196 | 7925.554565 |
| 0.1 µm | 8284.414175 | 8204.523017 |

At `f03710c` the quadratic sweep reported a hit across a 1 µm gap and called real contacts up to 242.3 µs early in these two turns. The revised checks retained all eight impacts within 0.45 µs of the reference. Both tangencies and all four misses produced no impulse. The two other tested spin directions also passed. This isolates a fixed shape. Changing elastic deflection needs a separate check.

## First contact under flex

Run `cargo test --locked --lib t02_weld_flex`. Spin the [twin tanks](#tumbling-twin-tanks) with elastic joints enabled. For these coasts, the static structural solve uses the starting loads at any positive step length. Interpolating the flex from zero across a full tick misses the rim moving outward and reports early hits when it retracts.

Locate the peak by minimizing the cap gap over shortened steps. The two turns peak at 8,327.66 and 8,336.68 µs with the rim respectively 94.812 µm beyond and 27.796 µm short of the rigid tangent. Place the cap 0.1 µm outside that reach, then 0.1 and 10 µm inside. Swap which side is piloted. Both missed across the gap. All impacts matched direct support projections to within 1 µs. The released twin changed velocity by half as much as the single tank in the opposite direction.

The [sweep](../../src/intercraft.rs) uses the deflected shape and mass centre through the turn. Bulk attitude still uses the starting inertia. If a separating plane cannot clear the initial displacement, sweep that transition over at most 1 µs, targeting 0.5 mm or less of rigid travel within clock precision. An initial 10 µm gap closed about 0.10 µs into the transition. Both vehicles finished the tick. Vibration, yielding, propulsion and moving gear remain on the general path.

## Final approach to the pad

Run `cargo test --locked --lib t05_floor_strike` and `cargo run --locked --release --example wreck_perf -- --cpu 115`. In the powered, steered run at `416d90c`, tick 345 stopped at 5.7650969208410165 s. The pilot had about 1.86 nm left to travel before a strike. The [ground sweep](../../src/ground/trace.rs) found it 79.91 ps later, inside a 17.52 µs trial. The [encounter solver](../../src/intercraft.rs) rejected every retry shorter than 100 ps, including this known event. The pilot and all debris stopped at the same time.

Retry when the requested epoch is strictly between the start and the trial endpoint on the simulation clock. If the clock rounds to either end, leave the unresolved interval uncommitted. The tolerance for grouping simultaneous contacts is unchanged.

In the tank test, place the pilot 1.5 nm above the apron at 20 m/s with its neighbour falling at 18 m/s, 2 mm clear. The strike precedes a mutual hit at about 102.56 µs and 19.50 m/s. Both tanks finish the tick. In the crash run, the wreck continues through 15 s with seven released bodies.

Compare `wreck_perf --trace` with `--all` and `--scale 60` against the previous build, continuing with the next case if the old executable stops. All 150,645 previously available per-tick digests matched. The remaining 555 ticks now complete. On M3 Max the 168 scenarios took 19.33 s of thread CPU. Tick 345 took 4.13 ms with 132 trial advances and 541 casts. During concurrent builds that tick took 11.80 ms of CPU and 82.18 ms of elapsed time. Three scenarios in the full sweep exceeded 5 ms of CPU on at least one tick. The highest peak was 8.07 ms at tick 394 under steering and power after release 90.

## Last sweep before fracture

Run `cargo test --locked --lib t05_sweep_through_pilot_fracture`. A transverse impulse of 500 kN·s loads one tank in an orbiting two-tank stack. A third tank starts 10 cm clear. The broad phase considers the pair, but the neighbour never touches the stack.

At `f4d6a76`, the trial released a tank before sweeping. The solver repeatedly halved the interval to recover an intact shape. Those shorter structural steps changed the failure time, producing a 3.73 m/s difference in the surviving tank's velocity and 53.2 kJ of fracture energy versus 100.7 kJ in isolation.

The [sweep](../../src/intercraft.rs) now keeps the intact geometry and mass distribution through the proposed failure time, including when an earlier event forces a shorter replay. A contact at that time loads the original parts. [Release](../../src/debris.rs) follows once the common step is accepted. At 2.083 ms both tank velocities match the solo case, as does fracture energy. The transverse momentum error is below 0.001 N·s. Swapping the stack to a guest produces exactly one release in the shared list. Giving the neighbour an 80 m/s approach instead produces a real hit before the proposed failure.

Run `cargo run --release --locked --example wreck_perf -- --cpu 115` and repeat for release 90. Alternate the baseline at `c6583e7` and the new executable five times. The M3 Max medians below are for powered, steered crashes. Each peak is the largest thread CPU time in a 900-tick run.

| Release | Maximum trials before → after | Peak ms before → after | Total ms before → after |
|---|---|---|---|
| 115 | 132 → 25 | 4.23 → 2.61 | 143.48 → 130.28 |
| 90 | 154 → 65 | 8.17 → 6.36 | 330.78 → 292.62 |

All 168 scenarios in `--trace --all` and `--trace --scale 60` advanced with synchronized debris. Fracture timing changed 87 crash histories. The two peak reductions do not extend to every run. Across all eight variants of releases 90 and 115, median total thread CPU rose from 997.6 to 1,019.2 ms. In particular, the unpowered straight crash at 115 now reports 106 contacts instead of 63. The five mission recordings and all 22 contact groups matched byte for byte.

## Contact cost after fracture

Rebuild `wreck_perf` in release mode. On macOS alternate `--cpu 90` and `--cpu 115` on both versions, reversing executable order each round. Sum `cpu_total_ms` over all eight runs before taking the median. Use `--trace` separately to compare the first differing ticks. For work counts, sum `flight.encounters.casts`, `trials` and the number of unparked pieces after each step in [the replay loop](../../examples/wreck_perf.rs). A cast checks two shapes. Many checks end with a miss.

### Why the total rose

The [final sweep change](#last-sweep-before-fracture) altered five histories. At `c6583e7` and `5f1f40b` the median across five rounds rose from 997.6 to 1,019.2 ms. Three unpowered variants consumed the savings in the two steered, powered crashes. The other three histories matched tick for tick. Changes in per-run medians need not sum to the median of the totals.

| Release and controls | First changed tick | Shape casts before → after | Trials before → after | CPU ms before → after |
|---|---:|---:|---:|---:|
| 90, unpowered, straight | 510 | 2,609 → 3,618 | 1,230 → 1,201 | 90.1 → 106.9 |
| 90, unpowered, steered | 340 | 2,838 → 5,704 | 971 → 1,077 | 100.0 → 130.4 |
| 115, unpowered, straight | 476 | 3,782 → 4,632 | 981 → 1,217 | 90.4 → 116.9 |
| 90, powered, steered | 321 | 23,821 → 21,006 | 2,835 → 2,411 | 330.8 → 292.6 |
| 115, powered, steered | 345 | 8,518 → 7,197 | 1,497 → 1,384 | 143.5 → 130.3 |

In the steered, unpowered release at 90, the sum of moving fragment counts over 900 steps rose from 3,579 to 4,109. Recorded impacts fell from 72 to 65. Instrumenting the period from tick 340 through 899 showed about 27 ms in ground contact and 22 ms in the intercraft velocity solver. In the straight, unpowered release at 115 the corresponding times from tick 476 were 21 and 14 ms. These timings include instrumentation.

### Unloaded and rigid contacts

A point already meeting its normal velocity target with zero accumulated impulse has no friction budget. It can skip both projections for that pass. Each following pass still checks it. Keep the full update for a previously loaded point so it can return the impulse. [Terrain](../../src/contact.rs) selects the rigid calculation once per support solve if the vibration field is absent. [Pairs](../../src/intercraft.rs) can use the rigid projection when neither field is active and the relative drive velocity is zero.

On the expanded planetary catalogue at `43e2cff`, seven alternating M3 Max rounds reduced the median eight-run CPU time from 1,128.7 to 1,095.6 ms. All seven paired totals decreased. Across the full `--trace --all` and `--trace --scale 60` sweep all 151,200 digests were identical. The largest ticks in the steered, powered crashes at 90, 100 and 120 still exceeded 5 ms, as did the unpowered straight four-booster run at 60.

## Unchanged contact simplex

A separating plane contributes its lower bound before the [distance solver](../../src/encounter.rs) tries to improve the closest point. If no feature containing the new vertex improves it, the retained simplex, witness and next search direction are unchanged. Repeating that support query cannot tighten either bound. Stop there and keep the same treatment of ambiguous gaps. Inline the two support functions in this loop.

Run `cargo build --frozen --release --example wreck_perf` on both versions. Alternate their order for three rounds of `--cpu --scale 60`, `--cpu 90`, `--cpu 100` and `--cpu 120`. Each row shows the median of the per-run maximum thread CPU times on M3 Max. The slowest tick for each case stayed the same.

| Release and controls | Boosters | Tick | Before at `3070fd0` (ms) | After (ms) |
|---|---:|---:|---:|---:|
| 60, unpowered, straight | 4 | 186 | 5.723 | 4.788 |
| 60, powered, straight | 8 | 209 | 4.649 | 4.329 |
| 90, powered, steered | 2 | 398 | 6.057 | 5.757 |
| 100, powered, steered | 2 | 367 | 5.832 | 5.495 |
| 120, powered, steered | 2 | 407 | 6.729 | 6.122 |

Median total CPU time for the 36 runs went from 6,582 to 6,483 ms. Two rounds were faster and one slower. The two [trace commands](#measuring-crash-ticks) still match across the full 168 histories.

## Separated rim and cap

During the [convex sweep](../../src/encounter.rs), try the circular end of each nonparallel taper. The extreme point of the other shape supplies one witness. If it projects inside the disk with nonnegative separation, the two points attain the plane bound exactly. Otherwise keep the ordinary distance search. An experimental extension to overlapping shapes changed the impulse location, sent a steered pileup to 184 trials in one tick and more than doubled contact groups on the Lune mission. It was discarded.

Build `wreck_perf` in release mode. Alternate the order of both binaries for five rounds at `--cpu 90`, `--cpu 100`, `--cpu 115` and `--cpu 120`. On an M3 Max the 16-run median total went from 2,077 to 2,023 ms. The eight runs at 90 and 115 went from 1,006 to 971 ms. All five paired totals decreased. Individual maxima below are medians in ms, for the powered steered cases.

| Release | At `59e48b6` | With cap projection |
|---|---:|---:|
| 90 | 7.073 | 5.125 |
| 100 | 5.763 | 4.670 |
| 120 | 6.279 | 1.406 |

All 168 runs of `--cpu --scale 60` and `--cpu --all` advanced. The slowest tick was 394 at release 90 (5.047 ms). The five targeted repeats ranged from 4.934 to 5.413 ms there. Comparing `--trace` between versions showed changed contact histories in 118 runs. To separate work per step from changes in breakup, an isolated diagnostic cloned the accepted world just before the former peaks at ticks 397, 367 and 407. After two warmups, the median of 15 alternating advances fell from 6.57 to 6.28, 5.45 to 5.01 and 5.99 to 4.93 ms respectively. Further work is needed on those dense starting poses.

## Atmospheric steps during a pileup

A bounce can reverse the range rate to a distant moon. The [boundary search](../../src/flight.rs) previously bisected that turn 36 times, evaluating four force samples each time. The existing atmospheric travel bound encloses every prefix of the step. All child spheres, the outer sphere and any higher warp floor are outside the atmosphere. When both endpoints are in air and the bound stays inside, the ground result is sufficient. A step that could leave the atmosphere still checks for a short exit between endpoints.

Compare release builds at `083d194` and this change on the M3 Max using [the thread CPU procedure](#measuring-crash-ticks). Alternate order for five rounds at 90, 100, 115 and 120, all four input variants each. The median 16-run total fell from 2,019 to 1,806 ms. Every pair improved. The eight cases at 90 and 115 fell from 967 to 866 ms. A separate instrumented pass counted calls to `Burn::proper` per tick.

| Powered release | Boosters | Tick | Force calls before | After |
|---|---:|---:|---:|---:|
| 90 steered | 2 | 394 | 9,552 | 5,664 |
| 100 steered | 2 | 372 | 5,008 | 4,864 |
| 60 steered | 4 | 829 | 7,756 | 3,580 |

The 90 steered case ran the same 76 trials and 1,711 casts. Its median peak fell from 5.179 to 4.941 ms. Five repeats ranged from 4.934 to 5.043 ms. The full 168-case sweep took 18.44 s of thread CPU, down from 20.36 s. All tick digests matched for `--trace --all` and `--trace --scale 60`. These are CPU times for simulation alone.

## A projected ground contact that falls short

Run `cargo run --locked --release --example wreck_perf -- --cpu 105` on macOS. On the powered, steered run at `1a0f113`, tick 449 predicted 102 early contacts on two fragments (body IDs 4 and 6). The lower body was still pushing against the surface. Its ground correction at the end of a long trial need not be present at the same rate on a short prefix. Replaying to a predicted contact could still leave a gap. Repeatedly extrapolating across the same change in support drove the tick to 189 trials.

The [contact check](../../src/intercraft.rs) now includes rigid pairs if either the long trial or the replay received a ground correction. If all predicted contacts fail the existing one-micrometre plane check in the first sixteenth of a sweep, and the replay still carries a ground load, allow one shorter chord. Grow it to twice the accepted prefix with a 1 µs minimum when that fits below the normal minimum chord. Sweep all candidates on that chord. No work cap, dropped time or wider collision skin.

For a diagnostic comparison, use the old solver up to each first differing tick in both trace files. Clone the starting flight, then advance one control tick with each version. Alternate order for two warmups and 15 measured pairs with cloning outside the timer. Of 168 runs, 36 changed, including one duplicate across the two files. At all 35 distinct starting states the two versions reached the same time and produced the same fragment count. The summed median cost fell from 37.03 to 32.97 ms on M3 Max. Tick 449 itself went from 6.61 to 3.33 ms and from 562 to 277 casts. Both variants started the first impact 1.735 ms into the tick.

These pileups are sensitive to integration step size. At release 90 tick 398 both versions started the first hit 3.616 ms into the tick. The sum of the hit records went from 3.52 to 3.18 MJ and bulk kinetic energy fell by 4.59 and 4.51 MJ respectively, using surface-relative translation and inertial spin. Hit records cover only intercraft impacts above the reporting threshold. Splitting the tick into 2 through 256 equal advances with `step_to` changed later contact order and loss in both versions. This is a performance and progress check. Energy convergence in sustained multi-body crushing remains open.

## Sliding on a rotating building

On `8c65e86`, the unpowered steered release at 115 reached 236.34 ms of
physics thread CPU at tick 483. There were only ten intercraft
casts on that tick. Counting calls to `encounter::articulated`
inside `building_event` showed 42,553 building casts. A piece sliding on
the tank platform opened tiny gaps and kept triggering a new impact
within a fraction of a microsecond. The same pattern occurred at release
105 and at 60 with one booster.

A previous reaction carries over only on the same hull piece and block,
at the same epoch, within the 0.18 mm contact skin, with a matching
normal and no moving hinge. Across a positive gap a new high closing
speed still requires a cast. For a supported slide, project both endpoints
onto the wall normal and subtract the curvature bound in `chord_span`.
Stop to solve pressure before another 2 mm of inward travel, as for
an exact initial overlap. Tightening this to 0.5 mm cost 10.33 ms at 105.

Run `cargo build --frozen --release --example wreck_perf`, then
`target/release/examples/wreck_perf` with `--cpu --all` and
`--cpu --scale 60`. On one M3 Max run, maxima for those three histories
changed from 236.34, 13.45 and 10.13 ms to 4.24, 3.70 and 0.62 ms.
The 168 histories took 21.87 s before and 21.38 s after. Repeat with
`--trace` in place of `--cpu` to compare physical outcomes. Sustained
contacts changed 16 histories. Six and eight boosters at 60 still
peaked at 5.55 and 5.99 ms. These are per-tick physics thread timings,
excluding graphics and other threads.

## Facility and hull bounds at the pad

The solid space center added a scan over site geometry to ground sweeps
and support queries. At the eight-booster peak a profiling build made 610
calls to `building_event` and 292 to `buildings` in one tick. Together
they used about 2.73 ms. The six-booster peak spent about 1.70 ms there.
A tall stack's sweep sphere reached the launch tower long before any
part could, so the solver kept transforming the same shapes for each
nearby wall.

The first cull uses one precomputed box per facility, in the same order
as its constituent pieces. The next box follows the complete rotated
vehicle, including the mass offset, deflection allowance and moving feet.
Only surviving blocks need individual part transforms. The swept test
expands the whole-vehicle box by the same motion margin as each piece.
Projected bounds over the full gear stroke are checked by
`cargo test --frozen --lib hull_box_contains`.

Repeat the [two release sweeps](#sliding-on-a-rotating-building) with
`65d7ce4` and this revision. The 151,200 `--trace` tick digests were
identical on an M3 Max. Aggregate thread CPU was 21.38 s and 17.79 s.
The highest tick after the change was 4.44 ms, in the powered steered
release at 90. The highest per-history p99 was 3.225 ms.

For a paired check, use `--cpu --scale 60`, then `--cpu` with 90,
100, 105 and 115 separately. Run both builds for each argument,
reversing the order each round. Medians over four rounds follow.

| Measurement | Before | After |
|---|---:|---:|
| Sum of thread time for 40 histories | 6,669 ms | 5,849 ms |
| Six boosters, power off, straight, tick 93 | 5.51 ms | 4.01 ms |
| Eight boosters, power off, steered, tick 247 | 5.85 ms | 3.29 ms |

All four sets of optimized peaks were under 4.57 ms. CPU scheduling,
system load, new designs and larger debris fields can still affect this
budget. The checks do not measure presentation latency.

## Quiet coasters during compression

On macOS run `cargo test --release --frozen --lib pressure_population -- --ignored --nocapture`.
The timer covers one full 1/60 s flight tick during a collision, excluding setup and reset.
Median thread time over 15 runs on an M3 Max follows. The control disables
`reserve_coasts` by returning `None` for every fleet.

| Distant detached tanks | Control | With swept clearance |
|---:|---:|---:|
| 8 | 0.372 ms | 0.188 ms |
| 32 | 0.846 ms | 0.182 ms |
| 128 | 2.231 ms | 0.199 ms |
| 512 | 7.343 ms | 0.256 ms |
| 1,000 | 14.435 ms | 0.340 ms |

The pair took the same 39 pressure steps in every case, delivering 733.934166 N·s
and dissipating 160.942951 J. The slowest optimized tick with 1,000 bystanders
took 0.371 ms. The broad phase checks all pairs once for the full interval.
A clear conic is sampled directly at the accepted time. The two active
bodies must stay inside their reserved paths on every trial. A possible
third contact or another collision anywhere in the fleet keeps the ordinary
substeps and all bodies present. See `cargo test --frozen --lib t04_quiet_coasts`.

## Large groups of tank failures

On macOS, run `cargo test --frozen --release --lib rupture_population -- --ignored --nocapture`.
Each pair starts with one failed tank. Its neighbor receives enough
energy to release its own contents at the same instant. The next pair is
40 m away. Timings cover the entire combustion pass, including shielding,
damage and feedback, with reset outside the timer. They exclude the
preceding collision sweep.

Median thread times over 15 runs on an M3 Max follow. For the reference,
run the same timing test and timer import on `0f1fb18`.

| Tanks | Full search | Indexed | Indexed maximum |
|---:|---:|---:|---:|
| 100 | 0.272 ms | 0.077 ms | 0.098 ms |
| 200 | 1.127 ms | 0.174 ms | 0.189 ms |
| 500 | 4.533 ms | 0.464 ms | 0.490 ms |
| 1,000 | 16.449 ms | 0.961 ms | 1.026 ms |

When at least 32 bodies are present, the second release builds a sorted
list of mass centers on the widest axis. The search widens for any later
mass shift. It restores roster order before collecting targets and resumes
the failure search at the earliest affected body. A dense interval still
uses the full scan. `cargo test --frozen --lib t06_shuffled` compares ordered
observations, damage, motion, spin and propellants to the full scan in
air and vacuum with 64 shuffled fragments. This timing does not predict
the cost when all the tanks can affect one another.

## Clear coasts around a detached pair

The [pressure benchmark](#quiet-coasters-during-compression) also reports
`detached=true`. Both tanks are loose. The pilot follows a third orbit.
A separate path check covers the pilot when its own step has yet to run.
The 1,000 bystanders in this case surround the two active slots in the
physical roster.

On an M3 Max the same test on `043853c` took 15.04 ms median over 15
runs. Reusing one sweep for all 39 pressure steps took 0.275 ms median
and 0.280 ms maximum. The piloted pair took 0.321 ms median. Both
reported 733.934166 N·s and 160.942951 J, matching the isolated runs.
`cargo test --frozen --lib t04_quiet_coasts` also places the pilot on a
collision course with a bystander at 1 km/s. The impact still occurs
within 1 µs of the expected time.

## Heat from tank failures

Use `cargo run --frozen --release --example wreck_perf -- --energy --all` and
repeat with `--energy --scale 60`. Each row is an accepted tick with a
release. Power, steering and booster count identify the history.
All amounts are joules. [ReleaseEnergy](../../src/blast.rs) reports the
total for the last requested flight step, independently of the effects
history. Each release uses the velocity of the source material as its
reference. A negative kinetic change means a recipient lost mechanical
energy.

- The observed kinetic work includes spin. Delivering impulses in roster
  order accounts for cross terms on a shared assembly.
- Each intercepted share allows up to 25% for motion, reserves 50% for
  the structural solver and deposits 25% in the part. A rigid singleton
  leaves the structural allowance unused. The wear index describes the
  severity of this same dose. These are gameplay fractions.
- The sink is the signed remainder including escaping gas and unused
  allowance. The structural column ends at the transfer to the transient
  solver. It is a ceiling on later deformation work.

The two M3 Max sweeps recorded 3,528 release ticks, including the four
histories repeated at 60. Of these, 468 reduced kinetic energy. The smallest
sink was 16.7% of a tick's releases. All 122 changed crash traces first
diverged from `fc6df51` on the tick of first positive heat deposition.

`cargo test --frozen --lib blast::` checks motion, pending work and
temperature independently. It includes off-center hits on 16 receding
tanks, 100 slow doses, atmospheric and vacuum shielding, overheated
tanks on both sides of a cut and a hot engine during staging.

## Structural solve for straight stacks

Crash debris often keeps several parts in a straight line. In the release
probe, 90.7% of spring visits in the scale sweep and stage ticks 90, 100
and 115 qualified for the straight-stack solve. The criterion applies to
the whole system being solved. Both lever arms and the force coupling must
be parallel to local Y, and all the section and mass tensors must be
exactly axisymmetric. The same six degrees of freedom and iteration limits
apply to both paths. This removes zero terms from matrix and cross
products and hoists the reciprocal of each current mass out of the loop.

Run the [crash sweep](../../examples/wreck_perf.rs) with `--cpu --all`
and `--cpu --scale 60`, then replace `--cpu` with `--trace` and
`--energy` to compare outcomes against `8887aba`. On an M3 Max the two
sweeps together went from 17.64 s to 15.24 s thread CPU. Peak CPU and
elapsed step time both rounded to 4.65 ms. All 151,200 tick digests and
both release ledgers matched. A separate diagnostic ran both solves for
each of the 3,326,736 qualifying calls and compared the accelerations and
convergence flags after identical inputs. There were no mismatches.

For a shorter comparison alternate builds on `--cpu --scale 60`,
`--cpu 90` and `--cpu 100`. In four pairs with the order reversed
each round, the median sum for those 32 histories fell from 4.903 s to
4.361 s (11%). All four pairs improved. The heaviest tick in the powered,
steered release at 100 still took 4.64 ms at the median. Its cost is
concentrated in the collision search.

## Repeated contacts on box faces

A short retry can change the speed without changing the start pose.
Include boxes in the initial gap cache. Each physics thread keeps 64
entries. A hit requires the same relative translation, offsets, axes
and dimensions down to signed zero, without a direction hint. A plane
that ended the old search early cannot supply a new answer.

Run `wreck_perf --cpu --scale 60` and `wreck_perf --cpu --all` in
release builds against `072711d`, reversing the build order each round.
Four pairs on the M3 Max gave the following median thread CPU peaks.

| Release tick | Boosters | Power | Steer | Previous (ms) | With boxes (ms) |
|---:|---:|:---:|:---:|---:|---:|
| 60 | 6 | Off | Off | 3.776 | 3.470 |
| 60 | 8 | On | Off | 3.978 | 3.903 |
| 90 | 2 | On | On | 4.365 | 4.297 |
| 100 | 2 | On | On | 4.711 | 4.675 |

The six-booster ranges did not overlap. At 100 the ranges overlapped.
The new maximum across the four rounds was 4.837 ms CPU and 4.847 ms
elapsed. Median aggregate CPU over 168 histories moved from 15.465 s
to 15.439 s. Treat this as a localized gain. The complete `--trace`
and `--energy` reports were byte-identical. Run
`cargo test --frozen --lib oblique_box` to change just the dimensions
of the box in a cached wall contact, in both argument orders.

## Ground clearance on deformed parts

Compare the release `wreck_perf` example to `1f1dc8a` on the same M3 Max. In a scratch build, counting calls across `--scale 60`, `90`, `100` and `115` found 1,660,965 terrain clearance queries. Only 144 used an undeformed hull. Point sites accounted for 18.12 million of 27.12 million visits. The [clearance loop](../../src/contact.rs) now transforms a point without orienting a frame. Consecutive rims on the same part share the transformed axis. Only a nearly axial query needs the fallback direction. The leg shift still precedes the deformation. Every call starts from the current pose, with no storage added to cloned hulls.

Run `--cpu --scale 60`, `--cpu 90` and `--cpu 100` for each build, reversing order on alternate rounds. Across eight rounds the median sum for these 32 histories went from 4,415 to 4,299 ms. The median peak at release 100 with powered steering fell from 4.592 to 4.476 ms, at release 90 from 4.277 to 4.194 ms. The largest single CPU observation on the new build was 4.892 ms.

Run `--all` and `--scale 60` separately with each of `--cpu`, `--trace` and `--energy`. Across all 168 histories, one pass took 15.141 s thread CPU against 15.620 s previously. Maximum CPU and wall times were both 4.426 ms. The traces and energy files matched byte for byte. These are headless measurements, subject to scheduling and clock variation. The number of friction and support iterations was unchanged.

## Direct structural solve for ordered stacks

The structural solver dominated the crash profile. In a diagnostic run of `--scale 60`, `90`, `100` and `115`, the previous solver spent 59.50 million of 85.89 million member visits in the conjugate-gradient iterations for eight-part straight stacks. Two experiments on ground friction moved a four-round median for 32 histories from 4.284 s to 4.286 and 4.291 s. Neither is in the game.

[Block elimination](../../src/stack_solve.rs) takes linear time for a chain in socket order. It retains both transverse bends, both shears, twist, stretch, per-part masses and the ordinary damping model. Every solve checks the resulting force and moment residual against the original operator. A failed check uses the iterative solver with its original right-hand side. The iterative path also handles active internal contacts, closed weld loops and stacks shorter than three members.

For repeated substeps on trees with branches or asymmetric inertia, [the general solve](../../src/tree_solve.rs) factors six-axis blocks from leaves to root. Deflection history and pulse strength enter the right hand side. The factors expire at the end of a response. Subdivision or a change in the active contact set routes the affected solve through the original operator. [The Survey wing release and crash runs](../../tracker/14.md#reuse-the-structural-solve-on-branching-airframes) measure the effect on time and trajectory.

Run `cargo test --frozen --lib t04_` for the known-load and loaded-cut checks. Applying the full operator to a prescribed motion on 3, 8 and 64 parts supplied test loads. The direct solve recovered all translations and rotations within 10⁻⁸ at 10 µs, 1/960 s and 1/60 s. A separate instrumented build timed each direct solve and then ran the previous iteration on a copy of the same input. Across 1,740,879 accepted solves the means were 174 ns direct and 1,811 ns iterative, including timer overhead. The maximum relative residual in the inverse-mass norm was 2.26 × 10⁻¹⁴. All met the 10⁻⁹ relative limit with its 10⁻¹³ absolute floor. The largest relative difference between accelerations in the mass norm was 6.84 × 10⁻⁸.

Compare release `wreck_perf` against `e957e5f` on the M3 Max. Alternate the order of the two binaries on four rounds of `--cpu --scale 60` and `--cpu --all`. The median total thread CPU for 168 histories fell from 15.072 s to 12.510 s. Median CPU improved on 151 histories. The largest single tick on the new build took 4.687 ms CPU and 5.141 ms wall time. Median maximum CPU at release 100 with steering and thrust rose from 4.448 to 4.628 ms. With steering and thrust at 90 it fell from 4.294 to 4.010 ms. The one elapsed step over budget occurred in the six-booster unpowered straight case at tick 496 and used 2.728 ms of thread CPU. The same case peaked at 3.248 ms elapsed across four further scale sweeps.

The change in floating-point evaluation alters late debris motion. `--trace` differed in 167 histories and matched the new build on repetition. `--energy` checked all 3,573 release ticks against their finite budgets. The six-booster straight unpowered history gained 120 hits and two pieces of debris. Its median total rose from 151 to 277 ms while its heaviest CPU tick stayed below 3.3 ms. Applying the direct path to two-part stacks too caused 91 trials on powered steered tick 367 at release 100 instead of 83. Six repeats of that variant took 5.03–5.48 ms on the tick, so pairs retain the existing solver. See the [mission comparison](../mission/README.md#direct-structural-solve-for-ordered-stacks) for the replay model update.

## Repeated short contacts during breakup

The standard samples missed two stalls. Release 98, unpowered with steering, took 287 very short steps on the same edge during tick 134. The surface slid nearly tangentially while the longer predicted chord kept closing. At 119, powered with steering, 153 replays on tick 466 fell short of a projected contact after a ground correction. A normal minimum chord repeatedly put the next forecast across that same correction.

[The shared clock](../../src/intercraft.rs) now tracks the two bodies and the two physical features during the current advance. After three such shortfalls or contact prefixes of at most 1 µs without a new impact, the next trial can grow from twice the accepted prefix below the usual chord floor. A different problem pair or a cut starts a fresh count. This changes step size only. Every pair still goes through the ordinary collision and support tests and no remaining time is discarded by the rule.

Run the release `wreck_perf` example on macOS with `--cpu --range 1 300`. Bounds are inclusive. Compare against `fdd36f5` by passing each tick separately. For the original measurement both builds ran one process per tick over 70–140, 1–69 and 141–300. Of 1,200 histories, seven previously exceeded 5 ms thread CPU and four now do. Total CPU was 73.23 s before and 72.97 s after on the development M3 Max. Hits changed in 64 histories, debris counts in six and final times in nine by at most 8.34 ms. Ordinary craft status changes can still end a step early. All 1,080,000 advances made progress and synchronized every fragment.

Repeat `--cpu 98`, `--cpu 119`, `--cpu 102` and `--cpu 153` on each executable. Reverse their order on alternate rounds. The four-round median total for 16 histories went from 1,335 to 1,320 ms. The rows below give median peak thread CPU for the affected variants.

| Release | Thrust | Steering | Peak tick | Trials before → after | CPU ms before → after |
|---|---|---|---|---|---|
| 98 | Off | Yes | 134 | 296 → 44 | 11.096 → 1.173 |
| 119 | On | Yes | 466 | 321 → 99 | 10.873 → 3.908 |
| 102 | On | Yes | 364 | 62 → 51 | 5.404 → 4.427 |
| 153 | Off | No | 722 | 122 → 132 | 6.188 → 6.998 |

At 153 the two runs kept nine fragments but reported 407 and 422 hits. This regression remains open along with releases 101, 257 and 260, which reached 5.72, 9.89 and 5.57 ms in the wide run. The standard `--all` and `--scale 60` samples took 12.43 s total with maxima of 4.835 ms CPU and 4.839 ms elapsed. Twelve of those 168 traces changed. All 3,573 energy records satisfied the existing budget. Rebuilding with the new [model IDs](../mission/README.md#repeated-short-contacts-during-breakup) gave identical standard traces.

## Deferred convex contact witnesses

A convex distance search compares many candidate faces but needs a contact point only for the winner. [The search](../../src/encounter.rs) keeps the squared distance and the winner’s barycentric weights, then reconstructs the point once in vertex order. Each simplex size has a fixed loop bound. A capture of 22,087 distance queries from ten costly ticks returned identical lower and upper bounds, normals and points down to the last bit.

On the M3 Max, compare release `wreck_perf` builds here and at `6e9e406`. Run `--cpu` separately at 257, 153, 101, 260, 100, 102, 88, 149, 98 and 119, reversing build order on alternating rounds. The four-round median for those 40 histories went from 2,982.4 to 2,973.5 ms thread CPU. Thirty histories improved by median total. The median peak at 257 fell from 9.523 to 9.431 ms. The speedup in a whole crash is small compared with the ~10% reduction in the isolated queries.

The standard `--all` and `--scale 60` runs took 12.33 s CPU with peaks of 4.556 ms CPU and elapsed. The wider `--cpu --range 1 300` took 72.91 s CPU. All 1,200 histories kept the same final time, hits, debris count and maximum trial count. Four exceeded 5 ms on both clocks. The CPU peaks were 9.367 ms at 257, 6.954 ms at 153, 5.697 ms at 101 and 5.501 ms at 260.

## Pressure through a trapped fragment

On the M3 Max, run the release `wreck_perf` example with `--cpu 257` at `87db232`. In the unpowered, steered crash at tick 629, one light part was trapped against the ground. Out of 98 attempts to remove residual compression, 89 exhausted 128 extra passes, and 44 still closed faster than 0.025 m/s. The worst closed at 4.105 m/s. Recasting the same parts at tiny intervals contributed to a 9.37 ms tick.

After the usual friction solve and 16 extra normal passes, [the contact solver](../../src/contact_block.rs) can now solve up to 12 loaded normal constraints simultaneously, even among a larger number of supports. It selects the most violated face, adds faces that close under pressure, drops negative pushes and checks all velocities after solving. The work check compares rigid motion at midpoint velocities, adds the change in stored vibration energy once per body and rejects a gain in any connected group. Inactive faces may open. It can refit if vibration reaches a stop. New pushes are nonnegative, leave tangential impulses unchanged and target at most zero normal speed. There is no further bounce. Moving drives, mechanism stops, more than 12 active faces, ill-conditioned systems and rejected results keep the bounded scalar path.

`cargo test --frozen --lib contact_block` presses a 1 kg spacer between two 100,000 kg masses while the next body moves clear. Alternating impulses still left over 3 m/s after 128 passes. The block emptied the spacer’s vibration, matched the common speed from total momentum within 10⁻⁸ m/s and left the opening contact unloaded. A simultaneous unrelated crash could not subsidize a clipped transfer. Rejection restored each motion, including the accumulated vibration impulse.

For a diagnostic run of `--energy --range 1 300`, record the maximum of `min(0, rebound) − relative · normal` across the rows after each call to the extra projection in `velocities`. Exclude independent mechanical stops. Compare the same instrumented build with the call to `contact_block::resolve` disabled and enabled. Hits trigger different later encounters, so the samples count whole runs. On the M3 Max, every step advanced, all debris clocks matched, and all 26,443 release records in the new run passed the energy check.

| Measurement across 1,200 histories | Scalar | With coupled pressure |
|---|---:|---:|
| Groups needing extra projection | 28,641 | 25,742 |
| Extra scalar passes | 2,469,975 | 1,112,646 |
| Groups exhausting 128 passes | 8,516 | 1,500 |
| Final approach above 0.025 m/s | 1,733 | 0 |

Of 10,420 groups still over threshold after 16 extra passes, 10,406 accepted a block and 14 continued scalar projection. The highest accepted residual was 0.998 µm/s. No successful block needed more than ten loaded faces. At release 257 tick 629, the worst residual across all 13 groups was 4.42 mm/s. This measures the sampled crashes only. The bounded fallback cannot guarantee convergence for every arrangement.

In separate `--cpu --range 1 300` runs, total thread CPU was nearly unchanged at 72.91 and 72.87 s. Hit counts differed in 284 histories, debris counts in 35 and final times in 46. The solver changes subsequent collision timing. Four histories still exceeded 5 ms on both clocks.

| Release | Thrust | Steering | Peak CPU ms before → after |
|---|---|---|---|
| 257 | Off | Yes | 9.367 → 2.571 |
| 153 | Off | No | 6.954 → 1.063 |
| 101 | On | Yes | 5.697 → 7.918 |
| 260 | Off | Yes | 5.501 → 5.686 |
| 87 | On | Yes | 4.062 → 8.010 |
| 88 | On | Yes | 4.866 → 5.685 |

The standard `--all` and `--scale 60` runs took 12.34 s thread CPU. Peaks were 4.379 ms CPU and 4.378 ms elapsed. Exactly 54 of 168 histories changed relative to `87db232`. All 3,638 release records passed the energy budget. The 2,743 records for `--all` matched the corresponding diagnostic records exactly.

## Contact identity under wear

Keep the contact on an unchanged profile through partial damage. A failed member or a different owner of the solid index invalidates the hint. The latter matters when a collapsed leg removes several solids and shifts subsequent indices. Each reuse checks the actual poses, separation and alignment. Damage still updates routing, thrust and flight controls.

`cargo test --frozen --lib t05_new_contact_on_the_same_assembly` loads a seam between two tank stacks, applies 37% wear and strikes another seam. Both remain in the solve. Failing the old member invalidates its contact. The [replay comparison](../mission/README.md#contact-identity-under-wear) checks the effect on detached hardware.

On the M3 Max, compare release `wreck_perf --cpu --range 1 300` here and at `3f8e8da`. The measured total changed little, from 72.87 to 72.91 s. Three histories exceeded 5 ms CPU and elapsed, down from four. Debris counts changed in 27 histories and hits in 202. A different loaded patch can change all subsequent impacts.

| Release with steering | Thrust | Peak CPU ms before → after |
|---|---|---|
| 87 | On | 8.010 → 4.499 |
| 88 | On | 5.685 → 6.264 |
| 90 | On | 4.258 → 5.829 |
| 101 | On | 7.918 → 6.907 |
| 260 | Off | 5.686 → 1.392 |

The standard `--all` plus `--scale 60` replay took 12.60 s CPU, up from 12.34 s. Release 90 peaked at 6.02 ms. Of 168 histories, 35 changed and all 3,411 energy records passed.

The [pressure check](#pressure-through-a-trapped-fragment) found one group above threshold in 25,596 extra solves. At release 259 with thrust and steering, tick 807, the residual rose from 0.02410 m/s after 16 passes to 0.02651 m/s after 128. The 2,744 standard two-booster energy records agreed with the instrumented run.

## First ground impulse on the shared clock

A single proposed advance can contain several separate ground impulses. Remember the first on each moving hull and take the earliest across candidate pairs before preparing any intercraft shape casts. Retry the whole group to that epoch. An earlier intercraft collision can cut the approach short. Keep continuous support separate from a fresh impact.

On a building face, use the two endpoint supports and a curvature bound even at a fresh touch. For a stationary hinge this bounds the inward travel of every material point despite changes of closest vertex. A moving gear link still uses a speed bound. In an intermediate build with the new ground order alone, a spinning piece at release 163 forced steps at full tip speed and reached 9.83 ms CPU. The final version took 3.47 ms there. Compare the [floor and wall checks](../../tracker/23.md#first-ground-impulse-on-the-shared-clock).

On the M3 Max, release `wreck_perf --cpu --range 1 300` (1,080,000 advances) against `95e38e3` gave 72.91 → 72.79 s of thread CPU. Treat the small difference in total as noise. One history exceeded 5 ms on either clock, down from three. These are different crash trajectories. Hit counts changed in 502 histories and fragment counts in 39. The intervening [pressure correction](../../tracker/20.md#late-pressure-transfer) affected one of them.

| Powered release with steering | Peak CPU ms before → after | Trials at peak before → after |
|---|---|---|
| 88 | 6.264 → 4.771 | 64 → 54 |
| 90 | 5.829 → 3.720 | 90 → 59 |
| 101 | 6.907 → 5.54 | 105 → 79 |

Release 101 still ran 1,346 casts in tick 364. Its total CPU rose from 136 to 150 ms. An instrumented pass through that tick found nine retries for the ground and nine for unresolved sweeps.

The standard `--all` and `--scale 60` runs used 12.40 s of CPU and peaked at 4.16 ms on both clocks. `--trace` changed in 92 of the 168 histories against `c4f1fcf`. All 3,424 `--energy` records passed.

The [pressure check](#pressure-through-a-trapped-fragment) matched the 2,756 standard two-booster energy records. Five of 27,496 extended solves ended faster than the 0.025 m/s escalation threshold, all at release 174 unpowered with steering. Tick 772 ended at 0.1433 m/s after 128 passes on 11 rows. No accepted direct correction exceeded 10⁻⁶ m/s. The whole range recorded 25,858 ticks with energy releases and no overspend.

## Reuse a verified short sweep

A slow graze can require [extra probes](../../src/encounter.rs) between the current time and the end of the sweep. If the entire probe interval clears, the next iteration starts from exactly the pose just measured, with the same search direction. Save that pose and distance for one iteration. Repeat the search if the new early exit could change the answer. No state survives the cast.

On the M3 Max, run the release example `wreck_perf --cpu` with 100, 163, 101, 326 and 88 separately. The median of five peak thread times per release over all four configurations, in rotating build order, was as follows.

| Release | At `1787545`, ms | With reuse, ms |
|---|---:|---:|
| 100 | 4.257 | 3.694 |
| 163 | 3.413 | 2.761 |
| 101 | 5.546 | 5.508 |
| 326 | 6.576 | 6.601 |
| 88 | 4.709 | 4.788 |

The gain is concentrated in long skids. At release 100, tick 544 repeated 549 full probes with the same pose and direction. Median aggregate CPU across those 20 histories stayed close, 1.495 s before and 1.490 s after. The two worst pileups remained expensive.

The full `--cpu --range 1 894` sweep ran 3,576 histories in 127.80 s thread CPU against 128.28 s in the two corresponding baseline batches. Two ticks exceeded 5 ms on either clock. At release 101 with thrust and steering, tick 364 took 5.51 ms, with 79 trials and 1,346 shape casts. At 326 with steering and no thrust, tick 730 took 6.79 ms, with 79 trials and 1,688 casts. Instrumentation counted 46 and 24 follow-up contact solves at zero elapsed time respectively. Several involved real high closing speeds after pieces rotated. Changing precision after overlap or extending support through other bodies produced different crash trajectories and slower peaks elsewhere, so both experiments were dropped.

For a state comparison, run both versions with `--trace --range 1 894`. All 3,218,400 tick digests matched, checked in 20-release batches.

## Terrain samples under spinning debris

Release 10 with power and steering spends much of tick 602 following rotating parts a few millimetres above the ground beyond Vale’s apron. Timing the ground sweep showed repeated evaluations of the same lattice. Each slope needs four heights. Each height includes eleven noise bands, eight corners per band, plus the material and climate work in a visual sample.

On unedited Vale, evaluate just the floor and height. Share corner values between the four points only where all eleven cells overlap. Leave a micrometre guard on each face. Crossings use ordinary scalar noise. The renderer and the contact path share the relief formula. The physics thread can also reuse the last few exact samples, after comparing their full coordinates and, for a normal, epoch and up vector. No grid rounding, altered collision tolerance or lower level of detail enters physics.

Build `wreck_perf` in release mode for this revision and `2f594f1`. On M3 Max, alternate which binary runs first, five times, with `--cpu 10`, `--cpu 326` and `--cpu --scale 60`. These are the median worst physics thread times in milliseconds per group.

| Release | Before | After | After, min–max |
| --- | ---: | ---: | ---: |
| 10 | 7.044 | 5.013 | 4.860–5.125 |
| 326 | 5.060 | 4.907 | 4.807–4.996 |
| 60, scale sweep | 4.772 | 4.760 | 4.748–4.904 |

Median total CPU for those 32 histories fell from 3.721 to 3.525 s. The standard `--cpu --all` and `--cpu --scale 60` batch went from 12.972 to 12.455 s across 168 histories, with a 4.931 ms peak on each clock. The repeats show why a single run below 5 ms is insufficient.

Across 3,576 histories (`--cpu --range 1 894`), total thread CPU went from 129.28 to 127.07 s. Only tick 602 of release 10 exceeded 5 ms, at 5.008 ms on both clocks. Hit counts, debris counts, simulation time and maximum trials agreed in every history. Compare the binaries with `--trace --range 1 894` in 20-release batches. All 3,218,400 digests matched. The standard sweep’s 3,941 energy rows also matched byte for byte.

## Crash timings across booster counts

Build `cargo build --frozen --release --example wreck_perf`. Run the
same 900 updates at 60 Hz with one, two, three, four, six and eight
boosters. Each release tick requests all four throttle and steering
combinations per count.

```sh
target/release/examples/wreck_perf --cpu --survey --range 521 523 >timings.csv 2>unavailable.log
```

Omit `--cpu` outside macOS. With a long delay, especially on a single
off-axis booster, the vehicle may lose control or its last separator
before the scheduled command. In survey mode each rejected command
under those conditions goes to standard error as
`unavailable,stage_tick,powered,steer,boosters,status,stages,control`.
Only completed histories enter the CSV. Check the exit status first,
then verify that the two counts add to 24 per release. For a complete
survey, use 1 through 894 and expect 21,456 requests. Run one release
per process to isolate failures and repeat the slow cases alone.

A stalled clock, a limited step, inconsistent fragment times or a
rejected command with control and spare stages still aborts the run.
For strict command checks or per-tick trace and energy comparisons,
use `--scale`. The ordinary two-booster runs are unchanged.

## A cylinder rolling against a rectangular fitting

A round tank can touch a box along an edge or at a corner. Those contacts were expensive during a pileup. To measure one distance, the convex solver sometimes ran three simplex searches trying to recover depth and a moment arm after overlap.

[The wall calculation](../../src/encounter.rs) projects the box along the cylinder axis. Its outline has at most three pairs of parallel sides. Pick the most exposed side and clamp the closest point to the edge segment. Check that it supports the box in the radial direction and that the radial line reaches the finite cylinder wall. If the gap is negative, a ball of radius equal to the depth around the box point must fit between both caps. This proves the box cannot leave the cylinder by a shorter translation toward a cap. A separating translation along the radial normal attains the bound. An uncertain witness, a rim, a cone or a degenerate projection keeps the previous solver.

### Geometry checks

`cargo test --frozen --lib skew_cylinder_wall` exercises a tilted cylinder and both contact features in both body orders, including zero gap, a 2 mm miss, a 1 mm overlap and a pair beyond the rim. A separate development check generated 200,000 box and cylinder poses, including axes within 10⁻¹⁶ to 1 rad of parallel. Minimize the squared distance to the clamped box over the finite axis segment by bisecting the sign of its derivative, then subtract the radius. Of 147,634 accepted direct witnesses, 47,271 were inside the cylinder. Both the largest radial distance error and the largest support-plane residual were below 10⁻¹¹ m.

To separate cost per query from the number of impacts, collect the two pieces, relative center, direction hint and stopping distance on entry to `Pair::measure` at `17040aa`. Use the two-booster steered runs at releases 10, 326 and 101 at ticks 602, 739 and 364 respectively, with power except at 326. Add the eight-booster straight powered run from release 60 at tick 210. Replay those same inputs in order without the initial pose cache. Here are median wall times on M3 Max over 21 warm release batches.

| Set | Queries | General solver | With direct wall checks |
| --- | ---: | ---: | ---: |
| All | 7,025 | 5.168 ms | 3.213 ms |
| Box and round profile | 2,511 | 2.507 ms | 0.554 ms |
| Directly resolved edge and corner cases | 1,910 | 2.076 ms | 0.145 ms |

Among the 583 queries within 50 nm on both builds that changed, the largest depth difference was 0.465 µm and the largest witness displacement was 7.8 mm along the contact. Two upper bounds switched sides of the 50 nm threshold. The old intervals contained both new distances. Small changes in where forces act alter later fracture and motion. Retain separate recording versions for the two solvers.

### Repeated crash timings

Use `wreck_perf` in a release build with `--cpu` followed in turn by `10`, `326`, `116`, `87`, `260` and `--scale 60`. Each block has 44 histories per build and 900 ticks per history. [Paired measurements](flank.csv) use model 0 for `17040aa` and 1 for this change. The order within each of 30 paired blocks was randomized. All times are milliseconds. The p95 and p99 columns are the largest per-history percentiles in a block, and each release column records the largest single-tick physics thread time across its variants. Elapsed peaks include preemption.

Medians across blocks are below. The last column gives the median within-block percentage change and a 95% percentile interval from 10,000 paired block resamples (Python Mersenne Twister, seed 2127).

| Measure | Before (ms) | After (ms) | Change and interval |
| --- | ---: | ---: | ---: |
| Total CPU | 4,384.33 | 4,043.61 | −7.72% [−7.79, −7.64] |
| Highest p95 | 1.318 | 1.002 | −23.43% [−24.38, −23.04] |
| Highest p99 | 2.620 | 1.856 | −29.45% [−30.40, −28.94] |
| Release 10 | 4.900 | 0.975 | −80.02% [−80.39, −79.84] |
| Release 326 | 4.841 | 1.298 | −73.30% [−73.72, −72.94] |
| Release 60 at all scales | 4.768 | 3.414 | −28.67% [−29.45, −27.82] |
| Release 116 | 3.750 | 4.467 | +19.98% [+18.89, +20.71] |
| Release 87 | 3.528 | 4.460 | +26.04% [+24.72, +26.68] |
| Release 260 | 3.586 | 4.066 | +13.04% [+11.81, +14.81] |

Eleven of the original 1,320 histories exceeded 5 ms CPU and 13 exceeded 5 ms elapsed. No revised run crossed either limit. Across the revised blocks the largest peaks were 4.669 ms CPU and 4.671 ms elapsed. Watch releases 87, 116 and 260 for regressions.

Across `--cpu --all` and `--cpu --scale 60`, thread CPU fell from 12.467 to 11.443 s, with a 4.089 ms peak. Across `--cpu --range 1 894` it fell from 127.07 to 122.81 s. All 3,576 histories advanced through every tick, with synchronized fragment clocks. The largest CPU and elapsed peaks were 4.644 and 4.649 ms, both at release 116, powered with steering, tick 352. Mean debris counts were 3.604 before and 3.603 after. Impact counts changed on 2,428 histories, averaging 60.10 before and 58.11 after. These are end-to-end physics measurements, including the change in crash paths.

## Supporting a round end on a building edge

At release 122, unpowered without steering, a 65 kg stack separator gets squeezed between another piece and a building. In tick 545 the contact arm on the building alternated between about −1.30 and +1.30 m. The next support impulse kept appearing inside the interval the shared solver had just tested. A profile of that tick found 493 building impulses across attempted steps, including the later bounces discarded on retry.

The fixed edge can support a moment across the disk. Project it onto the cap plane, intersect the line with the circle and clip to both corners of the box. Use both endpoints only inside the existing 0.18 mm support allowance. A tangent, a tilted cap with one end clear or an independently moving pair keeps the single rim witness. `cargo test --lib an_edge_supports` checks a clipped chord in both orders and a tilt with 0.8 mm clearance at the other end. The shared clock and the first-contact search are unchanged.

### Comparison on the M3 Max

Build `cargo build --release --example wreck_perf` at `5a36d1f` and with the wall change. Run `--cpu --range K K` at 89, 97, 106, 122 and 318 in that order. Alternate builds over eight paired rounds. Each round includes all four power and steering combinations at each release, 20 histories of 900 ticks per build. Times are physics-thread milliseconds.

| Release and controls | Median worst tick before | Median worst tick after | Worst after |
| --- | ---: | ---: | ---: |
| 89 powered turn | 4.450 | 4.392 | 4.584 |
| 97 powered turn | 3.284 | 3.267 | 3.399 |
| 106 powered turn | 4.368 | 4.388 | 4.622 |
| 122 coast straight | 17.032 | 4.587 | 4.716 |
| 318 coast turn | 3.220 | 3.143 | 3.277 |

At 122 the maximum trial count fell from 230 to 41 and the number of impacts from 980 to 609. Median total CPU for that history fell from 312.28 to 297.56 ms. Across all 20 histories the median total fell from 1739.73 to 1717.91 ms. All 160 revised runs stayed within 5 ms CPU and elapsed on every tick.

An experiment that also used edge supports on independently moving shapes changed three additional histories. More later impacts raised their combined median cost by about 92 ms and 318 reached 5.048 ms. The fixed-wall rule retains the original impact and trial counts in those three histories. An independent attempt to truncate debris integration on the first ground impulse still exceeded 12 ms and changed the subsequent contacts. Neither experiment is enabled.

On a separate `--cpu --range 1 894` run with no other benchmark jobs, all 3,576 two-booster histories passed, with 124.545 s total thread CPU. The largest tick was 4.622 ms CPU and 4.622 ms elapsed at release 122, tick 546. The 318 unpowered turn peaked at 3.240 ms CPU. During concurrent build and test work, the same sweep peaked at 4.831 ms CPU and nine histories exceeded 5 ms elapsed. The largest delay was 34.668 ms at 125, tick 889, with 0.110 ms on the physics thread. This measures the headless simulation. Rendering and larger booster counts need their own timing checks.

## Sweeping two turning rims

At release 331 a pair of tilted booster rims counted for most of the CPU cost. A distant endpoint bounded rotation over almost 7 ms. At the start of that sweep the gap was only 147 nm and one safe step was 0.26 µs. A nearer plane costs two extra support points per iteration of the rim fit. It still needs the ordinary distance certificate and a curvature bound over the intervening arc. The fit is optional. Contacts across an edge or between nearly parallel rims can still need the general search.

For each row run `cargo run --release --frozen --example wreck_perf -- --cpu --survey TICK` and select eight boosters, unpowered, straight. Six alternated runs against `c6f6979` on an M3 Max gave these peak thread CPU times in ms. The last column is the worst elapsed tick after the change.

| Release | Median before | Median after | Max after | Elapsed |
| --- | ---: | ---: | ---: | ---: |
| 334 | 20.440 | 2.935 | 3.069 | 3.065 |
| 509 | 17.533 | 3.642 | 4.121 | 4.121 |
| 331 | 13.496 | 3.589 | 3.699 | 3.698 |
| 297 | 11.590 | 5.954 | 6.561 | 6.582 |
| 668 | 6.233 | 3.533 | 3.874 | 3.906 |

The timed sample used a local filter on the example's outer loop, outside each replay. It also included the following histories, listed as release ticks by booster count and controls.

- Powered turn, one booster at 135, two at 85 and 97, four at 66, six at 80 and 373, eight at 105, 117 and 162.
- Unpowered straight, two at 122, three at 74, six at 173 and eight at 339.
- Unpowered turn, two at 318 and four at 204.

Total CPU improved in all six pairs. The median sum for 20 histories fell from 3395.0 to 3333.1 ms. A broader shortcut also changed ordinary contacts. It put a two-booster run above 8 ms. This version keeps the old path when the two rims cannot provide matching witnesses. The larger survey still includes expensive ground, building and multi-contact retries.

## Stopping rejected debris trials at a floor strike

A landing breaks the smooth path used for a hull sweep. On a retry the
[shared solver](../../src/intercraft.rs) now computes motion limits once per
participating body. It advances pieces that could interrupt the common clock
first. In a solo flight without docks or new debris, dry single parts can
then stop at a paired ground strike or at the first substep that reaches
the earliest known strike. Each part keeps the original integration target,
since shortening its chord could shift even the first contact. Only a
complete advance can become the accepted world. The first attempt, a replay
to a selected hit, and a strike exactly at the endpoint still run to completion.

Run `cargo test --frozen --lib t05_floor_strike`. Two pairs of tanks strike
the apron in reverse roster order. The short trial finds the same first hit
as the full one. At the common endpoint the serialized flights match, also
when the pilot strikes first.

### Work, damage and pressure

Build `cargo build --frozen --release --no-default-features --example wreck_perf`
here and at `13ede4f8`, with the same compiler and content. Compare each
of the following outputs byte for byte between builds.

```sh
bin=target/release/examples/wreck_perf
for release in 69 98 105 144 60; do
    "$bin" --work --scale "$release" > "work-$release.csv"
    "$bin" --energy --scale "$release" > "energy-$release.csv"
    python3 -B benchmarks/encounters/audit_energy.py "energy-$release.csv" >/dev/null
done
"$bin" --work --all > work-all.csv
"$bin" --energy --all > energy-all.csv
"$bin" --work --range 1 894 > work-wide.csv
"$bin" --energy --range 1 894 > energy-wide.csv
python3 -B benchmarks/encounters/audit_energy.py energy-all.csv >/dev/null
python3 -B benchmarks/encounters/audit_energy.py energy-wide.csv >/dev/null
```

The five scales plus `--all` matched on 237,600 ticks and 7,345 energy
records. The overlapping two-booster range matched on 3,218,400 ticks
and 24,339 energy records. Each run advanced 900 times without a limit
or an unsynchronized fragment. The [digest](../../examples/common/crash_trace.rs)
includes the exact time, motion, heat, damage, crush and collision events.
Trial and cast counts still charge the same warp budget.

Repeat the [extra pressure projection check](#pressure-through-a-trapped-fragment)
in separate diagnostic builds. Group rows by connected body IDs after
`compress::<true>`, then record each group's maximum excess closing speed,
clamped below at zero. Both builds gave identical results at 12 decimal
places in scientific notation. The five scales and standard run had 2,009
such groups with a 9.86 mm/s maximum. The full range had 27,807 with a
22.20 mm/s maximum. All were within 25 mm/s.

For substep counts in a diagnostic build, increment once for each positive
`dt` immediately before `let applied = burn.direction * burn.force` in
[debris integration](../../src/debris.rs). Reset before each 900-tick
loop in `wreck_perf`. Over the 96 histories at releases 69, 98, 105 and 144,
debris substeps fell from 1,581,189 to 1,570,243. Counts fell in 45
histories and were unchanged in 51. At release 98 with one powered,
steered booster they fell from 25,251 to 22,176.

### Paired floor timings

On an M3 Max with Rust 1.95.0, run each uninstrumented binary with
`--cpu --case` and the arguments below. The [raw measurements](ground.csv)
have 30 pairs per case, 15 in each order, shuffled in table order with
Python `Random(230069)`. Simulated time, hit count and debris count agreed
in every pair. Times in milliseconds are medians of per-run figures.
The percentage is the median change within pairs, with a 95% percentile
interval from 10,000 paired resamples (same seed restarted per case).

| Case | CPU peak | Peak change | CPU total | CPU p95 | CPU p99 | Wall peak |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `69 8 cut straight` | 7.038 → 6.889 | −1.89% [−2.59, −1.64] | 308.236 → 302.931 | 1.768 → 1.725 | 3.069 → 2.986 | 7.038 → 6.889 |
| `98 8 cut straight` | 6.496 → 6.333 | −2.17% [−2.99, −1.78] | 241.638 → 236.425 | 2.010 → 1.962 | 3.587 → 3.514 | 6.496 → 6.333 |
| `98 1 powered turn` | 5.077 → 4.003 | −20.99% [−21.23, −20.77] | 77.040 → 71.336 | 0.283 → 0.282 | 0.772 → 0.725 | 5.076 → 4.003 |
| `105 1 powered turn` | 5.836 → 5.065 | −13.11% [−13.68, −12.70] | 193.750 → 191.115 | 0.974 → 0.974 | 1.120 → 1.118 | 5.834 → 5.064 |
| `105 8 cut straight` | 4.805 → 4.738 | −1.60% [−2.25, −0.91] | 218.891 → 214.039 | 1.831 → 1.785 | 3.465 → 3.366 | 4.805 → 4.738 |
| `144 1 powered turn` | 5.104 → 4.484 | −11.97% [−12.29, −11.62] | 92.613 → 90.740 | 0.265 → 0.266 | 0.477 → 0.472 | 5.104 → 4.483 |
| `144 8 powered straight` | 4.675 → 4.630 | −0.56% [−0.89, −0.24] | 320.239 → 317.127 | 2.408 → 2.390 | 3.362 → 3.341 | 4.672 → 4.629 |
| `60 2 powered turn` | 5.969 → 6.014 | +0.72% [+0.20, +1.13] | 74.876 → 74.648 | 0.318 → 0.315 | 0.958 → 0.947 | 5.968 → 6.018 |

Runs with a tick above 5 ms fell from 176 to 117 of 240 on each clock.
The largest remaining peaks were 7.0274 ms CPU and 7.0271 ms elapsed.
The two-booster control at 60 had a slightly higher median peak despite
a lower total. Dense eight-booster cases remain above 5 ms at 69 and 98.
These selected crash histories do not measure the full frame budget.

## Fuel masses during repeated impact trials

Released assemblies used to allocate a stage and fill its fuel vector
to read one row of structural loads. The active solve, pulse work, contact
response and momentum at a cut now read a fresh [mass slice](../../src/craft/routing.rs)
in physical slot order. Up to 32 entries fit in scratch storage on the stack.
Larger assemblies use a vector sized to the current fragment. Assembly
creation and leak rebasing still use a stage. Nothing persists across a
drain, retry or fracture.

Run `cargo test --frozen --lib released_mass_slice` to check mixed contents,
ordering and drainage at 2, 32 and 33 slots. For the allocation comparison,
use disposable copies of the checkout and `47737d70`, both with the same
[probe](step_allocations.rs) in `benchmarks/encounters`. Make a separate
example in each copy so the timed binary keeps its normal allocator.

```sh
sed 's|flight.step(1. / 60.);|step_allocations::step(\&mut flight, i);|' \
    examples/wreck_perf.rs > examples/wreck_alloc.rs
printf '\n#[path = "../benchmarks/encounters/step_allocations.rs"]\nmod step_allocations;\n' \
    >> examples/wreck_alloc.rs
cargo build --frozen --release --no-default-features --example wreck_alloc
target/release/examples/wreck_alloc --case 69 8 cut straight >/dev/null
```

Replace the four case arguments with each row below. Standard error gives
`alloc,alloc_zeroed,realloc,bytes` across 900 calls to `Flight::step` on
the calling thread. This excludes setup, input commands and reporting.
Bytes sum requests, including full new sizes on reallocation. They do
not measure peak memory. The zeroed and reallocation counts stayed fixed.
These are M3 Max results with Rust 1.95.0 and the same content in both builds.

| Case | Ordinary allocations | Reduction | Zeroed | Reallocations | Requested bytes |
|---|---:|---:|---:|---:|---:|
| `69 8 cut straight` | 112,118 → 62,664 | 44.1% | 30 | 82 | 16,962,753 → 15,380,225 |
| `98 8 cut straight` | 78,097 → 43,458 | 44.4% | 24 | 64 | 14,129,040 → 13,020,592 |
| `105 8 cut straight` | 69,413 → 37,401 | 46.1% | 24 | 137 | 12,395,540 → 11,371,156 |
| `144 8 powered straight` | 81,274 → 48,994 | 39.7% | 12 | 55 | 10,913,447 → 9,880,487 |
| `60 2 powered turn` | 32,801 → 21,909 | 33.2% | 55 | 76 | 5,905,836 → 5,551,788 |
| `98 1 powered turn` | 29,083 → 23,793 | 18.2% | 51 | 71 | 4,770,737 → 4,601,297 |

Use the original `wreck_perf` for [work, energy and pressure](#work-damage-and-pressure)
and CPU timing. Fewer allocator calls alone do not establish a faster tick.

## Inlining the transient matrix product

The [conjugate gradient loop](../../src/transient.rs) repeatedly multiplies
the trial displacement by the mass, spring and active contact operator.
Inlining this product keeps the innermost loop in one function even for
short two-member boosters. The solver still uses the same operator,
residual threshold and iteration bound.

Repeat the [paired floor timings](#paired-floor-timings) and the
[work, energy and pressure checks](#work-damage-and-pressure) against
`0b4d6094` (stock model 319). To isolate the code-generation change on
another revision, build the same sources with and without
`#[inline(always)]` on `Step::multiply`. Use the release profile without
default features. [These 240 pairs](multiply.csv) were collected on the
M3 Max with Rust 1.95.0. Each percentage is the median of the changes
within pairs. Intervals use the same 10,000 paired resamples as above.

| Case | Total thread CPU change [95% interval] | Peak thread CPU change |
|---|---:|---:|
| `69 8 cut straight` | −1.21% [−1.44, −0.84] | −1.25% |
| `98 8 cut straight` | −1.65% [−2.33, −1.34] | −1.70% |
| `98 1 powered turn` | −0.28% [−0.74, +2.05] | −0.96% |
| `105 1 powered turn` | −0.68% [−0.87, −0.44] | +0.03% |
| `105 8 cut straight` | −1.61% [−1.79, −1.46] | −0.59% |
| `144 1 powered turn` | −1.06% [−1.36, −0.74] | −0.77% |
| `144 8 powered straight` | −1.51% [−1.79, −1.42] | −0.87% |
| `60 2 powered turn` | −0.90% [−1.14, −0.46] | −0.52% |

Total thread CPU across all histories fell from 46.252 s to 45.767 s.
Runs exceeding 5 ms on at least one tick changed from 104 to 105 for
thread CPU and 107 to 106 for elapsed time. The largest CPU peak rose
from 8.961 to 12.114 ms. Elapsed outliers reached 88.269 ms before and
45.526 ms after. These runs support a throughput improvement in the
dense scenes. They do not establish an improvement in worst-case latency.

## FLEET with live ships

See the [1,011-ship results at 60 Hz](fleet-60hz.md) for the four
scenes, collision recovery, publication and recording-session clocks.

The [headless workload](../../src/fleet_fixture.rs) runs four two-second
scenes, first with the 11 nearby vehicles, then with 1,000 additional
single-tank ships in distinct circular orbits. Every moving target uses
a full `Flight` with its own systems and clock. The 500-part pilot and
ten 50-part companions use a two-stage stack with batteries and banks
of eight GR-1 thrusters on the upper tank. These are synthetic dense
assemblies. The reaction jets stay off. Ordinary engines, flex, airflow,
power, heat, contacts and separation use the flight implementation.

- **Transfer** places nearby ships 400 m apart on a 1,200 km orbit.
- **Launch** lifts off under full throttle and commands separation at
  the start of frame 110. The new fragment carries four physical parts.
- **Low** begins 125 m above the reference sphere at 25 m/s along
  the surface and 8 m/s upward. Nearby craft start higher in the air.
- **Approach** puts the first companion nose to nose with the pilot
  at a 1.90 m gap closing at 1 m/s. Contact begins in frame 114.

```sh
cargo test --frozen --release --no-default-features --lib fleet_workload -- --ignored --nocapture > fleet.log
python3 -B benchmarks/encounters/fleet.py fleet.log
python3 -B benchmarks/encounters/fleet.py benchmarks/encounters/fleet-327.csv.gz fleet.log
python3 -B -m unittest discover -s benchmarks/encounters
```

Each frame times two 120 Hz advances and any stage command on the
calling thread. Assembly, roster validation, the digest and CSV output
are outside the clocks. The [checker](fleet.py) accepts the Cargo log
or its CSV rows, also gzip-compressed. With two inputs it compares
every non-timing field before summarizing the second file. Compare
identical content, physics and compiler versions. The per-frame digest
covers ordered positions, velocities and masses of all ships and debris.
Contact starts count both half-steps. The cumulative hit count can stay
flat during a long, expensive contact.

[Current reference frames](fleet-327.csv.gz) include the
[branching frame fix](#pressure-on-branching-frames). The original
[reference frames](fleet.csv.gz) use `f0d50640`, stock model 321, the
release test profile with Rust 1.95.0 and an M3 Max. These are nearest
ranks in milliseconds for one run, including the first frame.

| Scene | Distant ships | CPU p50 | CPU p95 | CPU p99 | CPU max | Wall p95 | Wall p99 | Starts |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Transfer | 0 | 0.140 | 0.150 | 0.169 | 0.505 | 0.150 | 0.168 | 0 |
| Launch | 0 | 4.176 | 6.171 | 6.856 | 6.980 | 6.174 | 6.858 | 11 |
| Low | 0 | 5.279 | 5.965 | 6.279 | 7.742 | 5.965 | 6.284 | 0 |
| Approach | 0 | 0.165 | 1.869 | 129.556 | 133.075 | 1.869 | 129.648 | 1 |
| Transfer | 1,000 | 2.403 | 2.689 | 3.082 | 3.299 | 2.695 | 3.087 | 0 |
| Launch | 1,000 | 6.676 | 8.749 | 9.718 | 9.908 | 8.748 | 9.720 | 11 |
| Low | 1,000 | 7.755 | 8.542 | 8.878 | 8.879 | 8.553 | 8.879 | 0 |
| Approach | 1,000 | 2.776 | 9.063 | 180.898 | 190.498 | 9.071 | 181.099 | 1 |

Only quiet transfer met both initial physics percentiles with the full
population. Approach peaked at frame 116 with 34 trials, two frames
after first touch. These measurements exclude presentation, worker
handoff and publication. They cannot qualify the full frame budget.

### Atmospheric fleet motion

Use the [two release executables](#comparing-two-fleet-builds) to
compare changes in drag or staging. Both need the `fleet_air_motion`
test in [the fixture](../../src/fleet_fixture.rs).

```sh
"$BEFORE" --ignored --nocapture --exact flight::fleet::workload::fleet_air_motion > before-air.log
"$AFTER" --ignored --nocapture --exact flight::fleet::workload::fleet_air_motion > after-air.log
python3 -B benchmarks/encounters/fleet_air.py before-air.log after-air.log
```

The trace covers the 500-part ship and its ten nearby companions for
120 frames of Launch and Low. One step per frame uses the 60 Hz
recording session. Two and four steps use fixed 120 and 240 Hz schedules.
The report checks all 7,920 ship states and requires equal contact and
debris counts on every frame. It gives the largest absolute difference
for each scalar and the largest length of the vector difference for each
vector. The contact time, impulse and loss describe the latest impact
in the fleet. Multiple impacts between two samples can hide earlier
changes. Use the full roster and publication for timing.

### Comparing two FLEET builds

Build each revision with `cargo test --frozen --release --no-default-features --lib --no-run`.
Use separate target directories and set `BEFORE` and `AFTER` to the two
library **test executables** printed by Cargo. Both revisions need the
fixture and identical content.

```sh
python3 -B benchmarks/encounters/fleet_compare.py pairs.csv.gz \
  --compare "$BEFORE" "$AFTER" --pairs 86 --seed 235000 \
  --reference benchmarks/encounters/fleet-327.csv.gz
python3 -B benchmarks/encounters/fleet_compare.py pairs.csv.gz
```

The [comparison tool](fleet_compare.py) starts a fresh process for
each run and shuffles an equal number of pairs in each order. It checks
all 960 frames against the reference, including digest, counts and order.
Omit `--reference` to use the first run when testing a newer model.
The output file must be new. It stores both clocks and the order of
every run.

When a physics revision intentionally changes state or search counts,
capture one log from each binary before timing. Pass both
`--reference before.log --after-reference after.log`. Each process
must match its own log on every non-clock field. Both logs must agree
on roster, active and released parts, and contact counts at every frame.
Check momentum and the size of the motion change separately. Without
`--after-reference`, all runs must still match one common reference.

To charge publication to physics, add `--publication` to the capture
command. The `fleet_publication` and `fleet_recovery_publication` tests
rotate three preallocated [Run](../../src/pilot.rs) buffers, copying the
whole fleet once after the two 120 Hz steps just as the
[mission writer](../../src/mission.rs) does. After stopping the clocks,
the fixture compares the published epoch, roster, contact count and
motion digest to the simulation. Use the same non-clock references
and report command as for a solver-only capture. Name these archives
separately. They include the copy and exclude thread scheduling, the
mailbox exchange, rendering and presentation.

Add `--budget` to the report command to count warm frames over 5 ms,
7 ms, 1/60 s and 1/30 s for each build, scene, roster and clock.
The p95 and p99 columns use microseconds. A sample exactly on a limit
meets it. Use `--recovery --budget` for the recovery window, which
excludes its first frame (114) in each process. The ordinary report
excludes frame 1 of each scene. CPU time measures work on the physics
thread. Wall time includes any pauses during that work.

For the real-time command clock, run the test executable with
`--ignored --nocapture --exact flight::fleet::workload::fleet_writer_recovery`.
Pass the log to `fleet.py --recovery`. This case calls the recording
session's tick and timing hooks and publishes a complete view. It can
advance 1/60 s at once, so compare it only with the same command clock.
To capture a pair of builds, select `--writer` in `fleet_compare.py`.
The writer fixture already includes publication. Use a log from that
fixture for each reference. The same option reads the archive back.

```sh
python3 -B benchmarks/encounters/fleet_compare.py writer.csv.gz --writer \
  --compare "$BEFORE" "$AFTER" --pairs 86 --seed 235001 \
  --reference before-writer.log --after-reference after-writer.log
python3 -B benchmarks/encounters/fleet_compare.py writer.csv.gz --writer --budget
```

The report excludes frame 1 of each scene and population in every
process. With 86 pairs this leaves 10,234 warm frames per build in
each cell. Absolute times are pooled nearest ranks in microseconds.
A paired change is the median of the 86 within-pair percentage changes
at the stated percentile, with negative values indicating less time.
The 95% interval resamples complete pairs 10,000 times with seed 733.
It describes that median, which can differ from the ratio of pooled
percentiles. If a baseline clock reads zero at the selected percentile
in any process, the report leaves that change and interval blank.

For a numerical comparison across models, run each binary with
`--ignored --nocapture --exact flight::fleet::workload::close_pair_motion`.
Match the CSV rows on pilot and target part counts, speed, tick and side.
Compare time of first touch and mass exactly. Take the Euclidean distance
between the two position, velocity, impulse and angular momentum vectors
at each sample. Impulse and dissipated energy are pair totals repeated
on both sides. Use the last row per case to compare their final values.
Each of the 15 cases must keep both ships intact and register one contact.

### Sustained thrust after staging

The [Launch fixture](../../src/fleet_fixture.rs) separates four parts on
frame 110. The released stage continues to push the 496-part ship.
Test the actual exchange even when individual pushes fall below the
0.25 m/s impact reporting threshold.

```sh
cargo test --frozen --release --no-default-features --lib t05_fleet_staging_momentum -- --nocapture
cargo test --frozen --release --no-default-features --lib fleet_staging_publication -- --ignored --nocapture
```

The first test runs through frame 120. The second continues to 360 and
rotates three complete views of all 1,011 ships. For each frame use
one 60 Hz pilot tick, two fixed 120 Hz epochs or four fixed 240 Hz
epochs. The last schedule is an accuracy check. After the copy and
outside both clocks, check the epoch, impacts, roster, released parts
and motion digest. The CSV covers frames 110–360. Exclude only 110 for
warm timing.

At every delivery sample both velocities and spins before and after
the transfer. Require unchanged masses and centres. Check the sum of the
two linear impulses. For angular momentum, add both spin changes to the
stage's orbital change about the pilot's centre. These samples exclude
thrust, fuel loss and gravity between ticks. The test-only checks are
included in these times. `pushes` counts exchanges larger than 10⁻⁶ N s.
`impulse_ns` sums their magnitudes in N s. Compare this sum across
schedules to within 0.1%. The other columns track the largest individual
spin change, linear residual and angular residual so far. The units are
N m s, N s and N m s respectively.

Use [staging_pairs.py](staging_pairs.py) with two
[release executables](#comparing-two-fleet-builds) in separate build
directories. The [sustained contact results](fleet-60hz.md#sustained-contact-after-staging)
give the revisions and probes. Each process runs all three clocks. Keep
the first side balanced and resample whole process pairs. The CLI checks
every run against its own build's transfer trace and reports changes in
the counts across builds. Timing statistics go to standard output and
the transfer comparison to standard error.

```sh
python3 -B benchmarks/encounters/staging_pairs.py staging.csv.gz \
    --compare "$BEFORE" "$AFTER" --pairs 40 --seed 235007
python3 -B benchmarks/encounters/staging_pairs.py staging.csv.gz
```

### Paced FLEET worker

Check the live [60 Hz worker](../../src/physics_worker.rs) in a disposable
worktree at each revision. Copy [fleet_live.rs](fleet_live.rs) and
[fleet-live.patch](fleet-live.patch) into `benchmarks/encounters` if absent.
The probe patch
compiles the desktop worker into the headless test crate, leaves out its
desktop-only tests and timestamps each publication just after the atomic
exchange and clock update. Keep this instrumentation out of normal builds.

```sh
git apply benchmarks/encounters/fleet-live.patch
RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib --no-run
```

Save each reported executable as `$BEFORE` or `$AFTER`. Keep both
checkouts until the capture finishes. Each executable loads the part
catalogue at run time from its build location. Use the
[paired runner](worker_pairs.py) from this revision for both.

```sh
python3 -B benchmarks/encounters/worker_pairs.py worker.csv.gz \
  --compare "$BEFORE" "$AFTER" --pairs 86 --seed 235002
python3 -B benchmarks/encounters/worker_pairs.py worker.csv.gz
python3 -B benchmarks/encounters/worker_pairs.py worker.csv.gz --paired
```

Each fresh process runs 593 updates with 1,011 ships. Transfer, Launch
and Low last 120 frames each. Launch stages on frame 110 and registers
one new contact per frame through 120. Approach runs through 233 with
one impact at 114. Recovery reports the same Approach samples from 114
onward. Exclude only the first frame in each window for the percentiles
and counts. The archive retains every frame.

CPU and wall work run from tick entry through publication. The concurrent
receiver checks the latest complete state, with no drawing. Start and
finish lags use the original worker epoch plus the control tick offset.
A deadline miss means publication finished after the next tick was due.
Keeping the initial epoch makes accumulated delay visible even when a
stop or overload resets the worker clock. A gap measures elapsed time
between successive publications in the same window. A worker can miss
its original deadlines while publishing at regular intervals.

All times are in microseconds. The maximum wall time and maximum finish
lag include the first frame. `first_wall_max_us` isolates that frame,
including the impact at 114 for Recovery. `--paired` reports warm pooled
p95 and p99, the median within-pair percentage change and its 95%
interval from 10,000 resamples of whole pairs (seed 733). The session
can step 1/60 s at once. Use the separate two-step publication test for
the 120 Hz physics budget.

#### Paced worker after staging

For sustained contact, copy the current [worker probe](fleet_live.rs)
to both disposable checkouts before building with the same patch.
Use the same two release executables as above.

```sh
python3 -B benchmarks/encounters/worker_pairs.py worker-staging.csv.gz \
  --staging --compare "$BEFORE" "$AFTER" --pairs 40 --seed 235010
python3 -B benchmarks/encounters/worker_pairs.py worker-staging.csv.gz --staging
python3 -B benchmarks/encounters/worker_pairs.py worker-staging.csv.gz --staging --paired
```

Each process runs only Launch for six seconds. Validate all 360 frames
and preserve the original clock from the start of the flight. Report
frame 110 as the first frame of the window. The 250 warm frames from
111 through 360 give 10,000 observations per build in 40 pairs. The
worker records one impact per tick after staging. For impulses below
the logging threshold and the two-step clock, use the separate
[momentum probe](#sustained-thrust-after-staging). The [paced staging
report](fleet-60hz.md#paced-worker-under-sustained-contact) includes the
builds, the raw timings and the three missed deadlines across the full flights.

### FLEET recovery after contact

The ordinary Approach window includes the impact and six more frames.
At that point the solver is still making several short
sweeps per control tick. To follow the rebound, replay the same Approach
from time zero. Keep both rosters and record frames 114–233 inclusive
(ticks 227–466). Check for the first and only contact in frame 114.
Frames 114–120 must agree with the ordinary window outside the clocks.

```sh
cargo test --frozen --release --no-default-features --lib fleet_recovery_workload -- --ignored --nocapture > recovery.log
python3 -B benchmarks/encounters/fleet.py --recovery recovery.log
python3 -B benchmarks/encounters/fleet_compare.py recovery-pairs.csv.gz --recovery \
  --compare "$BEFORE" "$AFTER" --pairs 86 --seed 235001 --reference recovery.log
python3 -B benchmarks/encounters/fleet_compare.py recovery-pairs.csv.gz --recovery
```

Use the [same build and pairing procedure](#comparing-two-fleet-builds)
for both executables. Each paired report excludes the first recorded
frame of each roster (114), leaving 10,234 frames per side and roster.
The archive retains that frame, including the impact. For full state
comparisons run both executables with `--ignored --nocapture --exact
flight::fleet::workload::fleet_recovery_saved_states` and compare
all 480 `complete,` lines, including the search counters. The original
FLEET test, frame numbers and report format remain unchanged.

The [model 333 reference](recovery-333.csv.gz) uses `a58bbb9c` plus
this fixture on the M3 Max. Compare it with an unchanged model using
`fleet.py --recovery benchmarks/encounters/recovery-333.csv.gz recovery.log`.
For each roster, frames 119–135 had 16 trials apiece. The complete
window had 489 trials and two part casts. The trial count dropped
to two per frame at frame 138. Timings here are from a single run.

### Passive ships during rebound

After a clear short sweep the [encounter step](../../src/intercraft.rs)
can continue sampling a quiet suffix of the fleet on its original
orbits. The first sweep runs the usual systems update. The next ones
still test every ship for encounters. A candidate at a higher roster
index brings the entire prefix back into the trial. Retry, contact
and topology changes discard the shortcut. No orbit proof crosses
the end of the requested control tick.

Run the [regular](#comparing-two-fleet-builds) and
[recovery](#fleet-recovery-after-contact) commands with model 339.
Use `2d044eb8` for the first executable and add this change for the
second. For the regular reference pass the first executable's
`fleet_workload` log. The model 333 recovery reference also matched
the two recovery traces. To compare outside the clocks, set `BEFORE`
and `AFTER` as above and run in the repository root.

```sh
cargo test --frozen --lib t02_short_sweeps
cargo test --frozen --lib t04_quiet_ships
cargo test --frozen --lib t04_a_remote_pair
for test in fleet_saved_states fleet_recovery_saved_states close_pair_rebound; do
  "$BEFORE" --ignored --nocapture --exact "flight::fleet::workload::$test" > before.log || exit 1
  "$AFTER" --ignored --nocapture --exact "flight::fleet::workload::$test" > after.log || exit 1
  grep -E '^(complete|[0-9]+),' before.log > before.csv || exit 1
  grep -E '^(complete|[0-9]+),' after.log > after.csv || exit 1
  cmp before.csv after.csv || exit 1
done
python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/passive-fleet-339.csv.gz
python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/passive-recovery-339.csv.gz --recovery
```

All 2,400 complete state hashes and search counts matched, as did
3,990 close-pair motion and energy rows. The [ordinary series](passive-fleet-339.csv.gz)
and [recovery series](passive-recovery-339.csv.gz) each used 86
balanced pairs and 10,234 warm frames per side per population.
All 206,400 recorded frames agreed with their respective references
outside timing. The M3 Max ran macOS 27.2.1 (26B131), Rust 1.95.0
and concurrent builds and graphics jobs. These are headless physics
frames. The clocks exclude rendering and publication.

| Approach window | Ships | Clock | Pooled p95, ms | Paired p95 change [95% interval] | Paired p99 change [95% interval] |
|---|---:|---|---:|---:|---:|
| Regular | 11 | CPU | 5.461 → 5.412 | −1.62% [−2.98, +0.27] | −2.50% [−13.28, +4.18] |
| Regular | 1,011 | CPU | 7.946 → 7.965 | −0.32% [−2.38, +4.58] | −29.75% [−34.56, −25.26] |
| Regular | 1,011 | Wall | 19.184 → 16.712 | −4.39% [−20.15, +4.63] | −25.04% [−35.89, −21.64] |
| Recovery | 11 | CPU | 6.851 → 6.597 | −2.03% [−8.76, −0.16] | −4.90% [−9.45, +3.41] |
| Recovery | 11 | Wall | 11.822 → 10.101 | −4.93% [−14.26, +2.14] | −2.21% [−14.10, +11.23] |
| Recovery | 1,011 | CPU | 24.599 → 14.403 | −42.34% [−44.07, −39.11] | −39.44% [−41.43, −37.44] |
| Recovery | 1,011 | Wall | 84.696 → 56.630 | −34.88% [−38.37, −29.39] | −27.48% [−34.30, −20.02] |

Only the first two 16-trial frames fall in the ordinary window.
The recovery series measures the whole burst of short sweeps. The
crowded case still exceeds the 5 ms p95 physics budget. No comparable
gain is established for smaller rosters or the other flight scenes.
The 11-ship recovery wall p99 interval is wide on this shared machine.

### Large ships with publication

The [recovery run at `77ba2ee0`](rebound-publication-77ba2ee0.csv.gz) compares
the combined collision changes with `d45ff8cf`. For the earlier build,
apply the publication fixture from `0a9f5921` to `src/fleet_fixture.rs`.
The original and instrumented workloads agreed on all 1,200 ordinary
and recovery frames. The intermediate model 347 build at `cf585366`
also matched all 2,400 saved ticks and 3,990 rebound observations
before the change to the [material clock](../../tracker/20.md#60-hz-fleet-recovery).

Use the [two release executables](#comparing-two-fleet-builds) on
the same host. Keep the fixture's fixed epochs and include publication
on both sides. Generate references outside the paired capture.

```sh
"$BEFORE" --ignored --nocapture fleet_recovery_workload > before.log
"$AFTER" --ignored --nocapture fleet_recovery_workload > after.log
python3 -B benchmarks/encounters/fleet_compare.py new.csv.gz --recovery --publication \
  --compare "$BEFORE" "$AFTER" --pairs 86 --seed 235001 \
  --reference before.log --after-reference after.log
python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/rebound-publication-77ba2ee0.csv.gz --recovery
```

On an M3 Max with Rust 1.95.0 each cell uses 10,234 warm frames per
build. Times are pooled milliseconds. Percentage changes are paired
medians with 95% bootstrap intervals.

| Ships and clock | p95 before → after | Paired p95 | p99 before → after | Paired p99 |
|---|---:|---:|---:|---:|
| 11 CPU | 8.447 → 1.805 | −79.57% [−80.16, −78.22] | 15.243 → 4.248 | −60.75% [−62.77, −59.05] |
| 1,011 CPU | 18.731 → 6.255 | −71.40% [−72.56, −69.89] | 31.054 → 9.907 | −61.21% [−64.20, −58.25] |
| 1,011 wall | 24.371 → 8.551 | −71.24% [−72.87, −68.41] | 47.458 → 23.154 | −57.55% [−61.91, −55.79] |

The 1,011-ship case exceeded 1/60 s in 724 → 6 warm CPU samples
and 1,080 → 178 wall samples. The host also ran other development
work. This run alone still misses the 5 ms and 7 ms physics targets.

### Reusing hull bounds after rebound

On stock model 347, a [trial patch](envelope-347.patch) kept the fixed
radius, acceleration bound, primary and support flag for the quiet
suffix of each accepted sweep. Every swept position, velocity, terrain
margin and pair was still recomputed. The suffix could shrink on any
trial. The patch only applies to this experiment.

Use two clean worktrees at `be8f5064` and apply the patch with
`git apply` in the second. Build the [FLEET library tests](#comparing-two-fleet-builds)
in both, repeat the [state and close-pair checks](#passive-ships-during-rebound)
and use the first build's `fleet_recovery_workload` CSV as the reference.

```sh
python3 -B benchmarks/encounters/fleet_compare.py target/envelope.csv.gz --recovery \
    --compare "$BEFORE" "$AFTER" --reference target/reference.csv --pairs 86 --seed 235001
python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/envelope-347.csv.gz --recovery
```

On an M3 Max with other work running, all 2,400 state records, 3,990
close-pair rows and 41,280 timed frame results matched outside the
clocks. The [86 paired processes per population](envelope-347.csv.gz)
contributed 10,234 warm frames per build and population.

| Ships | Pooled CPU p95 (ms) | Paired CPU p95 change (95% CI) | Paired CPU p99 change (95% CI) |
|---:|---:|---:|---:|
| 11 | 7.088 → 7.278 | +2.39% [+1.37, +4.76] | +4.39% [+2.29, +6.27] |
| 1,011 | 13.399 → 12.580 | −6.18% [−7.80, −4.59] | −5.53% [−8.25, −3.90] |

For 1,011 ships, paired wall p95 fell 6.19% [4.61, 7.46].
The large case missed the 10% threshold and the smaller case could
exceed the 5% p99 limit. The game keeps computing bounds directly.

### Wake search in dense assemblies

The live wake cuts off at the sum of the two half lengths plus 3.2
times the sum of the radii. The [search](../../src/exposure.rs) used
to pad this distance by 0.6 m for each part. Small thrusters could
therefore retain most of the jet bank as possible blockers. Each end
now contributes its own radius clamped to 0.015–0.6 m. The same limit
guards the cached list at run time. The triangle inequality protects
both moving ends. A receiver outside its limit searches all other
columns, and a displaced blocker rejoins every relevant search.
The final distance, incidence tests, force and moment use live geometry.

Run `cargo test --frozen --no-default-features --lib exposure`. A
72-thruster regression moves slot 64 just below and above its limit,
into slot zero’s wake and back. It checks both receiver roles against
an unrestricted search, including the covered area and centroid.
The [work, energy and pressure sweeps](#work-damage-and-pressure)
matched the original code byte for byte on model 321.

For the [paired timings](wake.csv.gz) use the [comparison procedure](#comparing-two-fleet-builds)
on an M3 Max with Rust 1.95.0. Both builds used `f0d50640` with
`src/fleet.rs` and `src/fleet_fixture.rs` from `1045f417`. Apply only
the radius change from this section’s commit to the second build.
Use one line of diff context to exclude the separate angle-mask change.
Both executables matched [the reference](fleet.csv.gz) for all 165,120
frames across 86 pairs. Replay the report with
`python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/wake.csv.gz`.

Median paired changes with 95% intervals, in percent. The two columns
for thread CPU and the wall p95 cover the same set of warm frames.

| Scene | Distant | CPU p95 | CPU p99 | Wall p95 |
|---|---:|---:|---:|---:|
| Transfer | 0 | +0.56 [−0.64, +2.38] | +0.01 [−3.31, +3.13] | +0.53 [−0.65, +2.08] |
| Launch | 0 | −42.87 [−43.22, −42.15] | −38.46 [−38.92, −37.94] | −42.93 [−43.25, −42.19] |
| Low | 0 | −44.27 [−44.60, −43.83] | −43.02 [−43.66, −42.41] | −44.36 [−44.58, −43.90] |
| Approach | 0 | −0.38 [−1.04, +0.03] | −0.48 [−1.03, −0.29] | −0.36 [−1.03, +0.04] |
| Transfer | 1,000 | +1.40 [+0.08, +2.94] | +2.79 [−1.04, +6.54] | +0.88 [−0.15, +2.97] |
| Launch | 1,000 | −31.53 [−32.22, −30.45] | −28.50 [−30.31, −27.79] | −31.49 [−32.39, −29.86] |
| Low | 1,000 | −31.78 [−32.44, −31.56] | −31.29 [−31.99, −30.74] | −31.91 [−32.50, −31.50] |
| Approach | 1,000 | −0.63 [−1.18, +0.34] | −0.29 [−1.04, +0.37] | −0.39 [−1.09, +0.44] |

Both atmospheric scenes improved with either population. Other builds
and tests ran on the host during part of the series. With all ships,
pooled CPU p95 fell from 10.36 to 7.50 ms at launch and 9.58 to 6.89 ms
in low flight. The warm approach p95 includes contact because seven
of its 119 frames include touch or rebound. Approach p99 still exceeded
180 ms. Quiet transfer has no aerodynamic work. Its pooled CPU p99 rose
from 5.82 to 7.46 ms and the paired upper bound exceeds +5%. Transfer
tails and full-frame qualification remain open.

### Pressure on branching frames

The last six frames of Approach exposed a loss of contact pressure.
At 1 m/s on model 325, the 500- and 50-part ships stopped exchanging
load after 23 accepted substeps. They were still closing at 0.4325 m/s.
The peak normal force looked right, but the total impulse was only
7,057 N·s and the largest section load was 20% of yield. On a stiff
branched frame, 64 conjugate gradient iterations could run out before
resolving a unit load at the nose. The following frames repeatedly
tested the still-overlapping ships.

Model 327 uses [tree elimination](../../src/tree_solve.rs) for both
the [free and unit-load responses](../../src/bridge.rs) at that face
and the short material steps that apply the resulting pressure. A
factor can serve several right hand sides on a single side of the
contact. The active walls, looped frames, reduced intervals and
residual checks keep their existing fallback paths.

```sh
cargo test --frozen --release --no-default-features --lib t04_
cargo test --frozen --release --no-default-features --lib t04_fleet_pressure_convergence -- --ignored --nocapture
```

The [fixture](../../src/fleet_fixture.rs) starts from the exact same
zero-impulse touch at each refinement. It requires a single contact,
matching clocks and opening noses after release. The ordinary test
includes a smaller 22-against-22 pair at 0.5 m/s. The longer check
uses the two FLEET ships without bystanders. All three 120 Hz runs
completed 95 pressure steps.

| Closing m/s | Peak kN | Peak / yield | Impulse N·s | Loss J | Opening m/s |
|---:|---:|---:|---:|---:|---:|
| 0.5 | 275.87 | 0.6543 | 11,194.6 | 529.26 | 0.40023 |
| 1.0 | 646.41 | 1.2916 | 22,231.7 | 2,245.13 | 0.78789 |
| 1.8 | 1,534.01 | 2.2822 | 39,546.9 | 7,948.93 | 1.38041 |

Against requests at 245,760 Hz, the largest absolute relative errors
were 0.566% in peak force, 0.242% in load ratio, 0.011% in impulse
and 0.444% in dissipation. At 122,880 Hz all four agreed within 0.008%.
This tests convergence of the implemented pressure law. Independent
material calibration and general multi-contact loading remain open.

For the [timing pilot](rebound.csv.gz), run the FLEET release test
from `eeaabfe9` and this change on the M3 Max with Rust 1.95.0. Use
20 process pairs, half in each order, shuffled with Python
`random.Random(235000)` from ten repetitions of before, after.
Compare **each side to its own reference** with `fleet.py` before
retaining the clock columns. All 38,400 rows matched their respective
references. Across models only the work counts and digests in Approach
frames 115–120 differed, with either population. For example, frame 116
went from 34 ordinary trials and 34 casts to zero of each as the two
ships remained in the pressure solve.

Read the [paired report](#comparing-two-fleet-builds) with
`python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/rebound.csv.gz`.
With 1,000 distant ships, pooled warm Approach CPU p99 fell from
195.08 to 59.39 ms. The median within-pair change was −76.35%.
Without the distant ships the same percentile fell from 152.30 to
21.88 ms, with a median change of −85.35%. Other builds and sweeps
ran concurrently. This is a short diagnostic across different physical
outcomes. Neither result meets the sustained 7 ms p99 target.

### Clear orbits with live controls

A current [coast certificate](../../src/intercept.rs) protects one
normal control tick against ground, air and intercraft contact. When
there are no fragments and every guest is idle, cool, unloaded and
at rest in its own axes, only the pilot can interrupt that tick.
Advance it first, then run each ship’s normal systems to the accepted
time in place. Time warp, longer intervals, active guidance, steering,
hot parts and structural motion keep the rollback path.

Run `cargo test --frozen --lib t02_clear_fleet`. Two probes and a tank
coast with the pilot through four successive clearances. Each ship’s
serialized state matches a synchronized trial on every tick, including
probe charge. A warm part or a new steering input disables the shortcut
even under an unchanged path certificate. The wheel command adds
angular momentum at the shared endpoint.

For the [12-pair pilot](clear-orbits.csv.gz), use the
[paired procedure](#comparing-two-fleet-builds) with `--pairs 12` on an M3
Max with Rust 1.95.0. Start from `eeaabfe9` with the pressure change
`6d909b3b` applied. Add the clear-orbit change only to the second build.
All 23,040 frames matched the model 327 reference. In Transfer the median
within-pair change in thread CPU p95 was −49.57% with 11 live ships and
−39.62% with 1,011. At the larger population the pooled median fell from
2.350 to 1.431 ms. Concurrent builds affected the longer tails. This
pilot does not qualify atmospheric flight, contact or the display loop.
Read it with
`python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/clear-orbits.csv.gz`.

### Quiet bystanders during contact

A [pressure reservation](../../src/compression.rs) can keep
nonparticipating ships outside the two-vehicle trial. For at most one
control tick, bound every path, including pairs of bystanders. Require
a common primary and clear vacuum for idle guests. Recheck both loaded
paths against the reserved region before every attempt. Advances of
other ships still run their normal systems at **each accepted time**.
They never pay for a rejected step. The original order and contact IDs
are restored before the next search.

Run `cargo test --frozen --lib intercraft::compression::`. The partner
occupies the first, an interior and the last guest slot. An uninvolved
probe runs out of power during compression. At tick end every serialized
ship, the step count and the pending contact matched a full-world trial.
Steering or an approaching third pair vetoes reservation. Two distant
ships struck at 4 ms within 1 µs, interrupting the ongoing compression.

Read [the 12-pair pilot](pressure-ships.csv.gz) with
`python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/pressure-ships.csv.gz`.
Start with the second build in [Clear orbits](#clear-orbits-with-live-controls)
and compare to that build plus the pressure reservation on the same
machine, again using `--pairs 12`. All 23,040 frames matched the model
327 reference. With 1,000 distant ships the median CPU time for Approach
frame 115 fell from 59.75 to 40.22 ms. The median paired change in CPU
p95 was −33.38%, but only −1.72% at p99. Frames 119 and 120 already use
ordinary sweeps. Concurrent builds affected the measurements. The full
frame budget remains open.

### Shorter encounter trials

The [ordinary trial](../../src/intercraft.rs) can leave a run of quiet
ships at the end of the roster untouched until a trial is accepted.
Keep every possible contact participant and every ship that could
interrupt in its original slot. Check the orbital envelope over at
most one control tick. On acceptance, run the remaining systems once
to the same epoch, including a zero-time stage. A shorter retry uses
the whole roster. Existing fragments, docking, support, warp and
uncertain paths retain the full trial.

Run `cargo test --frozen --lib t02_short_` for a miss with participants
up to ID 65, a fuel cutoff on ship 68, atmosphere entry, an unpowered
armed port, and releases on ship 0 and ship 2. The saved states of
all ships matched the full trial for the miss, cutoff and releases.

To compare all vehicle systems at 120 Hz, use the same Rust toolchain
for both builds. Copy [the test fixture](../../src/fleet_fixture.rs)
to the older build too. Each hash covers serialized ships in roster
order, with three search counters zeroed for the hash and recorded
separately in the final columns (batches, swept pairs and candidates).
Compare the two `states.csv` files with `cmp` and the two `counts.csv`
files with `diff`. This check runs separately from the timed workload.

```sh
cargo test --frozen --no-default-features --lib fleet_saved_states -- \
  --ignored --nocapture > states.log
grep '^complete,' states.log > counts.csv
cut -d, -f1-5 counts.csv > states.csv
wc -l states.csv
```

For the [combined timing run](fleet-coasts.csv.gz), use the
[paired procedure](#comparing-two-fleet-builds) on model 331 at
`2ceee670` with the shorter trial change. For the baseline only,
replace `src/intercept.rs`, `src/compression.rs` and `src/intercraft.rs`
with their versions at `6d909b3b`. That removes the clear-orbit shortcut,
pressure reservation for ships and shorter ordinary trials together.
The timed binaries used the original `fleet_workload` fixture. The
saved-state trace was built separately. All 165,120 frames matched
[the reference](fleet-327.csv.gz) outside the two timing columns.

All 1,920 state hashes matched across 981,120 ship updates. Only the
search counts on Approach ticks 229–236 differed, in both populations.
For example on tick 229 with 1,011 ships the three counters went from
28, 1540, 28 to 1, 56, 1. The solver accepted 28 pressure steps in both
builds. A second comparison on model 329 against `0d66a79f` isolated
shorter ordinary trials alone. All 1,920 hashes matched even with the
search counters included.

On an M3 Max with Rust 1.95.0, each cell below contains 10,234 warm
frames per build with 1,011 live ships. Times are pooled thread CPU
milliseconds. Percentage changes and 95% intervals use the 86 pairs.

| Scene | p95 before → after | Paired p95 | p99 before → after | Paired p99 |
|---|---:|---:|---:|---:|
| Transfer | 2.510 → 1.477 | −38.30% [−39.86, −35.84] | 3.274 → 1.730 | −38.48% [−41.69, −36.47] |
| Launch | 5.949 → 5.934 | +1.22% [+0.31, +2.14] | 7.095 → 6.976 | +0.70% [−0.77, +2.10] |
| Low | 5.655 → 4.848 | −12.86% [−13.98, −12.21] | 6.147 → 5.174 | −13.00% [−14.19, −12.06] |
| Approach | 27.911 → 19.972 | −30.60% [−32.38, −29.87] | 41.292 → 31.420 | −20.96% [−22.01, −19.82] |

Launch median CPU fell from 3.622 to 2.983 ms, but the paired p95
regressed slightly. Staging at frame 110 leaves a fragment in the
roster. On Approach the median for frame 115 fell from 58.53 to
39.72 ms. Frame 119 after pressure ended fell from 37.04 to 30.93 ms.
The 5 ms p95 and 7 ms p99 goals remain open. This shared machine also
ran unrelated development work. The samples exclude the presentation
thread. Recompute the whole report, including wall times and the
11-ship control, with
`python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/fleet-coasts.csv.gz`.

### Reusing pressure factors

During compression the free motion solve, unit port loads and the
committed material step use the same midpoint matrix when the step
length and assembly match. The encounter workspace keeps one factor
per side. A weak reference to the baked stacks identifies geometry,
spring properties and dry masses. The key also includes the current
row, every fuel mass and the exact step length. Moving the contact
centre or changing the loads still requires new right hand sides.
The original residual check, shorter retries and wall handling remain
in place. No checkpoint carries a factor.

Run `cargo test --frozen --lib t04_` for frame, port, fallback and
rebound tests. The nine-part frame changed ports and applied a wheel
torque on a clone. Both results matched a fresh solve. Changing the
row, step length by one representable increment, fuel or dry mass
invalidated reuse. The dry mass edit had only one strong owner.

For the [paired measurements](pressure-factors.csv.gz) follow the
[FLEET procedure](#comparing-two-fleet-builds) on model 331 at
`73fa2622` before and after the pressure change. The release test
executables used the same workload. The cache test was built separately.
Use `python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/pressure-factors.csv.gz`
to include the 11-ship control and wall times. All 165,120 timed frames
matched the reference outside timing. The [separate 120 Hz comparison](#shorter-encounter-trials)
matched all 1,920 saved-state hashes and all three search counters.

The table uses 10,234 warm frames per build and scene on the M3 Max
with 1,011 ships, Rust 1.95.0, 86 randomized pairs and seed 235000.
The time columns pool milliseconds. Percentage changes use the median
of paired differences with 95% bootstrap intervals.

| Scene | p95 before → after | Paired p95 | p99 before → after | Paired p99 |
|---|---:|---:|---:|---:|
| Transfer CPU | 1.978 → 1.966 | +0.45% [−0.64, +1.67] | 4.397 → 4.448 | −0.55% [−1.88, +1.78] |
| Launch CPU | 7.158 → 7.023 | −2.03% [−5.42, −0.05] | 9.337 → 9.295 | −1.08% [−2.65, −0.09] |
| Low CPU | 6.358 → 6.833 | +0.88% [−0.20, +1.51] | 9.805 → 10.204 | +0.07% [−1.36, +2.14] |
| Approach CPU | 21.001 → 16.833 | −18.70% [−19.57, −18.17] | 40.067 → 33.488 | −0.99% [−1.92, −0.21] |
| Approach wall | 21.428 → 17.708 | −18.64% [−19.57, −17.98] | 41.510 → 40.179 | −0.69% [−1.54, +0.54] |

The median CPU cost of frame 115 with 1,011 ships fell from 41.09 to
33.57 ms. Frame 119, after rebound, changed from 32.29 to 32.14 ms.
The paired p99 CPU change for Approach with 11 ships was −21.88%
[−22.46, −20.96]. Quiet transfer with 11 ships had a wide interval
[−2.64, +6.19], so a regression above 5% there remains possible.
Other work ran on this machine. In particular, Low's pooled wall p99
rose from 24.86 to 33.80 ms despite a paired change of +0.25%
[−1.46, +2.71]. Publication and rendering were outside the timed
region. These results leave the full physics and display budgets open.

### Passive ships during compression

The [pressure reservation](#quiet-bystanders-during-contact) first proves
the entire tick clear for bystanders. A passive ship on an existing
vacuum coast can then run its ordinary systems once at the accepted
end of compression. A rejected interval never advances its clock.
Keep every intermediate update for ships with power, propulsion,
moving control surfaces, residual impulses, crew recovery, or a
possible change in navigation reference. All ships retain their
original slots, including when the interacting guest is in the middle.

Run `cargo test --frozen --lib t04_quiet_ships` for the three partner
slots, a probe losing power, a 10⁻¹² N m s impulse, a recovering
crew meter and a reset conic. The test compares each ship's serialized
state against advancing the entire roster at every pressure step.
Run `cargo test --frozen --lib t04_a_remote_pair` for a remote impact
which must veto this reservation.

For the [paired fleet run](passive-fleet.csv.gz) use the
[comparison procedure](#comparing-two-fleet-builds) with model 331
at `73fa2622` and the solver change from `a4c1c828` on both sides.
Add the passive ship change to the second build. All 165,120 frames
matched the non-timing reference, and the [full-state check](#shorter-encounter-trials)
matched all 1,920 hashes and search counts. Regenerate the report with
`python3 -B benchmarks/encounters/fleet_compare.py benchmarks/encounters/passive-fleet.csv.gz`.
The M3 Max ran Rust 1.95.0 release builds with 86 randomized pairs,
seed 235000 and 10,234 warm frames per population, scene and build.
Times are pooled milliseconds for the 1,011 ships. Percentage changes
are paired medians with 95% bootstrap intervals.

| Scene | p95 before → after | Paired p95 | p99 before → after | Paired p99 |
|---|---:|---:|---:|---:|
| Transfer CPU | 1.839 → 1.701 | −0.79% [−3.25, +0.54] | 4.380 → 4.000 | −1.33% [−3.87, +0.82] |
| Launch CPU | 6.984 → 6.803 | +0.13% [−2.65, +1.84] | 8.996 → 8.701 | −0.95% [−2.54, +0.93] |
| Low CPU | 6.518 → 5.950 | −1.09% [−1.94, +0.14] | 9.607 → 9.276 | −0.08% [−1.34, +0.69] |
| Approach CPU | 16.881 → 7.392 | −56.72% [−57.14, −56.47] | 32.859 → 28.200 | −13.32% [−14.20, −12.74] |
| Approach wall | 17.406 → 7.721 | −56.74% [−57.18, −56.41] | 35.061 → 31.366 | −13.27% [−14.24, −12.91] |

The first pressure frame (115) fell from a median of 33.11 to 13.29 ms
of CPU time. The post-rebound frame (119) stayed near 31.85 ms.
With just 11 ships, the paired p99 CPU change for Approach was +0.28%
[−0.57, +0.92]. Other development work shared the machine. The
headless measurements exclude publication and rendering, and Approach
still exceeds 5 ms at p95 and 7 ms at p99.

## BURST with 2,000 active parts

Run the [fixture](../../src/burst_fixture.rs) from the repository root.
The restore check runs in the default suite. Capture both release
runs with a single test thread and keep their original logs.

```sh
export RUSTC_WRAPPER=
cargo test --frozen --release --no-default-features --lib burst_restores -- --nocapture
for run in a b; do
  cargo test --frozen --release --no-default-features --lib burst_workload -- --ignored --nocapture > "burst-$run.log" || exit 1
done
python3 -B benchmarks/encounters/burst.py burst-a.log
python3 -B benchmarks/encounters/burst.py burst-a.log burst-b.log
python3 -B -m unittest discover -s benchmarks/encounters -p test_burst.py
```

One 500-part launcher and one 50-part launcher start on supports.
Another 29 ships of 50 parts fly in a grid at 7 m pitch. Their
bounding spheres overlap, while their hulls have room to steer.
Each frame applies 29 alternating steering commands and advances
two 120 Hz ticks. Launch the larger stack on frame 6. On frame 95
launch the second vehicle and separate four parts together under
load from the first. Check that the roster, part counts, clocks
and support counts agree and that only the parent and its released
assembly start contacts. The clock covers commands, simulation and
in-step checks. State hashing, checkpointing, output, publication
and rendering are outside the timed region.

The [reporter](burst.py) validates a 120-frame log or raw CSV.
With two inputs it checks every non-timing field and summarizes
the second run. The per-frame digest covers each body's position,
velocity, orientation, angular momentum, mass and utilization. The
restore test also compares full save bytes before launch, before
and after separation, at first contact and at the end. Each restore
must immediately reproduce the same bytes and continue to agree
with the uninterrupted simulation.

For each frame add measured wall time to the outstanding work on
one simulation thread, subtract the allowance and clamp at zero.
Report peak and final outstanding time for the entire run. Recovery
is simulated time from separation to the start of the final clear
stretch, with at least five consecutive clear frames required. It
is zero if no work remains after any frame from 95 onward. A fixed
5 ms allowance is a sensitivity check. The actual physics target
is a percentile, and the complete 60 Hz frame includes other work.

Model 333, Rust 1.95.0 release on the M3 Max, macOS 27.2.1.
The first two recordings ran alongside other build and validation
work. The next two followed those jobs. All four agreed on every
non-timing field. There were 364 candidates per frame before the
cut and 366 after it, 5.361587 J released, first contact on frame
103 and 35 starts by tick 240. Every run cleared the 60 Hz allowance
on every frame with zero outstanding work.

| Run | Worst CPU ms (frame) | Worst wall ms (frame) | 5 ms peak / final outstanding, ms | 5 ms recovery |
|---|---:|---:|---:|---:|
| [Concurrent A](burst-333-busy.csv) | 9.457 (119) | 14.932 (111) | 60.194 / 60.194 | unconfirmed |
| [Concurrent B](burst-333-busy-repeat.csv) | 10.098 (117) | 10.288 (117) | 35.768 / 35.768 | unconfirmed |
| [Repeat A](burst-333.csv) | 5.080 (107) | 5.087 (107) | 0.087 / 0 | unconfirmed |
| [Repeat B](burst-333-repeat.csv) | 5.021 (107) | 5.020 (107) | 0.020 / 0 | 216.667 ms |

Repeat A cleared its last overrun on frame 118, with only three
frames left to observe. These are short headless runs. Sustained
recovery under load and complete display timing remain open.

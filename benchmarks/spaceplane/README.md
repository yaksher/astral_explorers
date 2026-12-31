# Civilian flight, assembly and runway diagnostic

Run from the repository root with the normal desktop dependencies and **stock assets**.
No downloaded craft, game save, network or hardware counters are needed.

```sh
cargo build --release --frozen --bin astral-explorers
python3 benchmarks/spaceplane/profile.py target/profile-1 --vulkan target/release/astral-explorers
# CPU-only, including on macOS/Windows:
python3 benchmarks/spaceplane/profile.py target/profile-cpu
```

Use a fresh output directory. The driver runs three fresh non-test release processes with the opt-in
`civilian-profile` feature. No test-only exhaustive terrain oracle runs. In each
case the first 30 frames/ticks are excluded and the next 360 are retained individually.
See `samples.csv.gz` for the raw thread-CPU and monotonic-wall nanoseconds;
`end-states.csv` verifies the trajectory repeats across processes. CPU measures:

* **Bay:** draw the stock craft in the unchanged editor (separately, with its cached wind
  chart open), through the actual Rust callback, glyph expansion and frame packet.
  Uses the test font advances and a fixed 1440×900 logical viewport; excludes font
  rasterization and GPU submission. It does not measure the cost of editing a wing
  or recomputing the polar.
* **Ascent:** use the stock launch, Stage command and 390 actual 60 Hz control ticks.
  Time the authoritative tick, publication of the complete run, and the frame packet
  separately. The presentation sees the published boundary and cannot step it again.
* **Ascent map:** repeats the same ticks through the flight map and checks that the final state matches the pilot view.
* **Ground:** apply forward pedal to the stock solo rover on the step course for 390
  ticks. This is contact plus suspension and steering; it is not aircraft wheel physics.

For Vulkan, create one 1440×900 4×MSAA stock capture per scenario (bay, flight and map at
1 s, paired rover at 8.6 s). Each fresh replay process first warms up twice and then
times eight **identical** frames including readback. The driver reorders scenes between
blocks and checks capture/replay PNG equality; the native backend compares all
readbacks byte for byte. With `ASTRAL_EXPLORERS_VERIFY_REPLAY=N` and
`ASTRAL_EXPLORERS_REPLAY_TIMINGS=1`, stderr rows are
`replay_ns,i,through_submit_ns,fence_wait_ns,verified_total_ns`.
All three are **host wall** intervals. Total includes map, byte comparison and unmap,
excludes device/setup/PNG. Replay forces sky generation per outdoor frame. The live
window can reuse sky and overlap CPU with GPU. Fence wait includes driver scheduling
and completion; it is not a GPU timestamp or a live FPS result.

Always identify the backend and actual GPU/device. Pin the same KFR, resolution,
device/driver, MSAA, build profile and thread settings before comparing renderer
versions. Consult [T00/T08 validation](../../design/validation.md) for performance
decision thresholds. These small runs locate expensive work, not reliable p99
regressions or a hardware qualification.

## Whole-mission and mixed CPU samples (baseline)

At baseline `6a1f56c` on Linux x86-64 (AMD EPYC 9V74 VM, Rust 1.95 release),
three GNU gprofng samples of the production `--mission` run ended at T+21488.4 s,
Lune, 48.0% fuel, 1.50 m/s touchdown. Intercraft `Workspace::propagate` accounted
for 62/67/70% inclusive; loaded active flight 39/33/41%, debris stepping
27/27/25%. These shares are nested. The runs had only 100/86/92 sample hits;
interpret them as leads, not estimates of an achievable speedup.

Separate sampling of all six CPU scopes in the release diagnostic
(1,147 sample hits) attributed 89.5% inclusive to `landscape::Observer::visit`:
47.9% self in `Observer::lod`, 32.0% self in `visit`, 3.1% inclusive in new
`Patch::generate`. That covers per-vertex LOD/morph and terrain emission as well
as traversal, not just how many quadtree nodes were reached. Start by measuring
how often consecutive frames recompute LOD and re-emit unchanged data; reducing
terrain quality is not an equivalent-work optimization.

Reproduce the **historical** two sampling targets separately. The test build
also evaluates an exhaustive terrain correctness oracle inside `visit` for uniform
tiles. Its 89.5% is **not** a production CPU share. Use the release test executable
path Cargo prints for your build, and fresh experiment directories:
```sh
gprofng collect app -p 1 -o mission.er target/release/astral-explorers --mission
cargo test --no-run --release --frozen --bin astral-explorers
gprofng collect app -p 1 -o combined.er <release-test-executable> civilian_workloads --ignored
gprofng display text -metrics i.%totalcpu:e.%totalcpu:name -sort i.%totalcpu -limit 50 -functions combined.er
```

### Measured distributions

[Raw baseline series](baseline.csv.gz), three fresh release processes, 360
post-warmup samples per CPU row per process. Production-render callbacks use
fixed inputs; this was a shared VM, not a physical display or dedicated lab host.

| Thread CPU (ms) | p50 | p95 | p99 |
|---|---:|---:|---:|
| Flight packet (early ascent) | 11.270 | 13.566 | 31.571 |
| Authoritative ascent tick | 0.067 | 0.143 | 0.249 |
| Publish ascent snapshot | 0.009 | 0.012 | 0.039 |
| Stock assembly packet | 0.097 | 0.147 | 0.272 |
| Cached wind preview packet | 0.023 | 0.039 | 0.077 |
| Solo rover step-course tick | 0.142 | 0.496 | 1.404 |

In all three processes the stock vehicle reached 195.065 m at 6.5 s with
94.7800% fuel; the rover traveled 40.481 m. The portable CPU report doesn't
include any compiler time, graphics driver time or device work.

The only Vulkan device here was Mesa **llvmpipe** 25.0.7 (LLVM 19.1.7, CPU device).
For 24 verified post-warmup serial 4× readbacks per scene the median total was
197 ms (bay), 957 ms (1 s stock ascent), and 738 ms (paired track). Median host
time through submit was 0.41/2.79/1.99 ms; fence waits were 194/955/735 ms.
The corresponding verified totals at p95 were 267/1648/1268 ms, drawn from only
24 samples each. These figures isolate this software-rendered readback workload;
they do not estimate a discrete GPU frame rate.

## Combined Survey Plane acceptance

For the cold engines see the [Dove Jet departure and short hop](dove.md)
and [Caravan Pusher departure and landing checks](caravan.md). Both use
the original flight limits. See [the model 463 recordings](../mission/README.md#cold-engine-starts)
for the current hop.

### Instant-power reference

The following results and capture tick describe the earlier aircraft.
Use the [temporary recorder path](dove.md#reproduce) for a new check.

```sh
cargo test --frozen --bin astral-explorers platform::survey_acceptance -- --nocapture
cargo run --release --frozen -- --capture target/survey-hangar.png hangar
cargo run --release --frozen -- --capture target/survey-runway.png runway
cargo run --release --frozen -- --capture target/survey-hop.png recording benchmarks/spaceplane/short-hop.kmr --tick 438
```

The hangar opens with the [Dove Jet](../../examples/ducted-jet.craft).
At idle the jet sits 0.78° nose up with the nose and main wheels at the
same runway elevation. The player traces open **H**, press **Enter** for the runway and apply
**Z** throttle. The controlled departure and landing rotate after 62 m/s
with the pitch keys, targeting 3.4° nose up. The JT8D nozzle stays fixed.
The mirrored Skyhawk wings keep 4° incidence through a design round trip.
The forward fuselage carries about 933 kg of fuel. The aft tank starts empty.

The controlled departure clears 1 m after 288.32 m of travel, then stays
above it for 120 ticks, climbing to 11.17 m at 97.88 m/s. Full throttle with
no steering also clears 1 m after 427.91 m. The aircraft needs pilot input
to control its pitch as it accelerates. The original Survey Plane remains a
separate departure fixture.

On the short hop the controls start levelling the nose at 0.05 m clearance.
Throttle and fuel use stop at 0.15 m. The trainer reaches 1.63 m clearance
and touches down at T+8.650 s at 70.42 m/s on the strip
(runway X=204.95 m, Z=65.00 m, centreline Z=65 m). It rolls beyond the
pavement and stops at T+24.167 s. All thirteen parts remain undamaged
with a fuel fraction of 0.99238.

The [gear recording check](../mission/README.md#aircraft-gear-and-mounts)
regenerates the hop alongside the five mission recordings. Models 459
and 461 both reach the peak at tick 438. The first differing pitch
release moves from tick 445 to 444. The new run stops at tick 1,450,
three ticks later. Replaying the recording reproduces its suspended
snapshot byte for byte.

## Wren short hop

On model 463 the same airspeed cues still work. The 37.0 m/s cue
came at tick 817. Across both starts and all four delays, the wheels
returned on the strip at X = 147.85–232.37 m, with rest at X =
329.53–377.89 m beyond the pavement. With the 11° wing the 32.0 m/s
cue came at tick 649. All ten stops stayed on the runway at X =
180.85–212.26 m with at least 20.41 m end margin and 4.13 m side
margin around the full vehicle. The following tables retain the
earlier model 457 observations.

The [stock Wren](../../examples/wren-trainer.md#short-hop-and-landing)
touches down on the runway and stops on terrain beyond it. On model 457
with 8% fill, press **Z**, then **X** when **AIRSPEED** first displays
37.0 m/s. Leave Pilot and SAS off and centre all controls. The first
centimetre of clearance came at 13.40 s after 294.5 m of travel. The
airspeed cue came three ticks later, at tick 807.

These are the immediate-start results at 60 Hz. Delay measures the time
from the cue to **X**. Times in the wheel and stop columns run from **Z**.
The two approach speeds are horizontal and downward ground-relative speed
at the last tick before impact. Closing speed is the wheel's actual
normal speed from the contact event.

| Delay (s) | Cut (m/s) | Peak gap (m) | Wheel (s) | Wheel X (m) | Approach (m/s) | Closing (m/s) | Exit (m/s) | Stop (s) | Stop X (m) |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0.0 | 36.96 | 0.19 | 15.53 | 146.91 | 34.09 / 0.54 | 0.58 | 26.06 | 25.18 | 329.04 |
| 0.2 | 37.22 | 0.47 | 16.40 | 177.19 | 33.50 / 0.94 | 1.01 | 27.87 | 25.62 | 345.68 |
| 0.4 | 37.47 | 0.90 | 17.21 | 205.42 | 32.96 / 1.44 | 1.53 | 29.47 | 26.05 | 361.93 |
| 0.6 | 37.71 | 1.48 | 17.97 | 231.60 | 32.50 / 2.01 | 2.09 | 30.78 | 26.46 | 377.46 |

The runway spans Earth-fixed X = −240 to +240 m, Z = 53 to 77 m.
All eight first wheel contacts, including the same four delays after
180 idle ticks, were within 0.10 m of the centreline at Z = 65 m. Exit
speed uses the first tick with the mass centre beyond +240 m. At rest
the centre was 89–137 m beyond the strip, still within 1.5 m of the
extended centreline.
Peak hull clearance sampled at tick ends after contact was at most
0.11 mm. This allows small motions of individual wheels between ticks.
The projected propeller disk cleared the level strip by at least 0.86 m.
All parts stayed attached. Impact and structural damage stayed at zero.
Shaft power and fuel use stayed at zero after cutoff.

Run the [headless checks](../../tests/wren_trainer.rs) under the
[shared build lock](../../tracker/31.md#wren-short-hop-and-landing).
The default test covers the 0.2 s delay after settling. Include the
optional sweep for all eight combinations and an independent repeat.
Every recording replay matched the suspended stop snapshot byte for byte.
The repeated flight also matched in recording and snapshot bytes.

```sh
cargo test --frozen --no-default-features --profile play --test wren_trainer -- \
  wren_short_hop --include-ignored --nocapture --test-threads=1
```

### Full stop with one wing adjustment

Follow [Stop on the runway](../../examples/wren-trainer.md#stop-on-the-runway).
On model 457 the original two-seat Wren needs only one mirrored edit.
The [hangar test](../../src/editor/gizmo.rs) picks the right Skyhawk wing
from above and behind, presses **Shift+A** six times in **Rotate** with
relative axes, then reselects each wing. The inspector reads +11° on the
right and −11° on the left. Saving and decoding yields exactly the design
in the [flight test](../../tests/wren_trainer.rs), including both braces,
three wheels, 140 kW tractor and 8% fill. All three control groups retain
full hinge travel.

With **Z** and centred controls, clearance first reached 1 cm after
192.7 m at 10.52 s. **AIRSPEED** first rounded to 32.0 m/s eight ticks
later, at 10.65 s. These immediate-start runs delay **X** from that cue.
The columns use the same ground frame and wheel event as the stock hop.

| Delay (s) | Cut (m/s) | Peak gap (m) | Wheel (s) | Wheel X (m) | Approach (m/s) | Closing (m/s) | Stop (s) | Stop X (m) |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0.0 | 31.954 | 0.225 | 12.701 | 36.36 | 29.42 / 0.57 | 0.637 | 21.425 | 180.36 |
| 0.1 | 32.119 | 0.396 | 13.218 | 52.04 | 29.09 / 0.86 | 0.919 | 21.667 | 188.27 |
| 0.2 | 32.280 | 0.623 | 13.713 | 66.91 | 28.80 / 1.15 | 1.232 | 21.925 | 196.29 |
| 0.3 | 32.439 | 0.912 | 14.184 | 81.02 | 28.52 / 1.48 | 1.567 | 22.167 | 204.09 |
| 0.4 | 32.593 | 1.262 | 14.634 | 94.38 | 28.28 / 1.83 | 1.923 | 22.417 | 211.81 |

Repeating all five delays after 180 idle ticks gave ten undamaged stops
in total. Each reached `Landed` below 0.05 m/s relative to the surface.
At each tick from power application through rest, a sphere about the mass
centre enclosing the flexed hull box, gear and propeller sweep left at
least 20.8 m to the far end and 4.1 m to the nearer side. Projected disk
clearance exceeded 0.84 m. The largest sampled gap after wheel contact
was 0.13 mm. All ten decoded recordings reproduced the suspended final
snapshots byte for byte.

The samples bracket a useful cue for this straight hop. A separate cut
12 ticks early gave just 5 cm of lift. Waiting for the first 33.5 m/s
reading put the mass centre at X = 254.47 m, beyond the +240 m end.
The tests supply inputs at 60 Hz and do not measure screen or key latency.
Run both checks under the [shared build lock](../../tracker/31.md#wren-runway-stop).

```sh
cargo test --frozen --bin astral-explorers -- wren_short_field_edit
cargo test --frozen --no-default-features --profile play --test wren_trainer -- \
  wren_short_field --include-ignored --nocapture --test-threads=1
```

## Production CPU and Vulkan window diagnostics

```sh
cargo build --release --frozen --features civilian-profile --bin astral-explorers
# Sampling profiler can run one case without mixing it with the others.
target/release/astral-explorers --profile-civilian ascent  # also: map, bay, rover, all
python3 benchmarks/spaceplane/profile.py target/current --cpu-bin target/release/astral-explorers
```

The probe uses stock content, constant test font advances and the production
simulation and render callback. Starts include cold cache generation; distribution
rows discard the first 30 ticks. Sampling profiles of an entire process also see
cold work and result printing. For steady-state packet decisions prefer the
post-warmup CPU and wall distributions. No CPU row includes rendering on a device.

Read the [matched production timings and sampled paths](hotpaths/README.md).

For the Vulkan **window** (not KFR readback), set both of these for a
bounded trace; measurements are buffered until exit to avoid per-frame I/O:

```sh
ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES=28 ASTRAL_EXPLORERS_VULKAN_WINDOW_TIMINGS=1 \
    target/release/astral-explorers 2>window.log
```

Each `window_ns` row gives zero-based submission, drawable pixels W/H, scene ID,
then **host wall nanoseconds**: successful loop from poll through submit;
command-buffer plus swapchain acquisition; Rust callback; command encoding
including blit and input reset; final submission. Residual includes event handling
and render-target setup. The loop measures only iterations with a drawable;
skipped/minimized loops are not included. Swapchain backpressure can fall in
acquire or submit. No GPU timestamps, scanout events or physical presentation
intervals are measured. Never use this trace as a standalone display FPS claim.

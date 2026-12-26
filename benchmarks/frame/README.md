# Full-panel frame timing

The [VIEW workload](view.md) adds a repeatable population to the
launch and orbital cameras and checks the retained draw list.

On macOS, build with `cargo build --release --locked`. The optional profile uses the regular capture arguments for the starting view. Run both tests with the same scene and build.

```sh
ASTRAL_EXPLORERS_PROFILE=300 target/release/astral-explorers --capture target/ascent.png flight 45 >target/offscreen.csv
ASTRAL_EXPLORERS_PROFILE=300 ASTRAL_EXPLORERS_PRESENT=1 target/release/astral-explorers --capture target/ascent.png flight 45 >target/present.csv
```

Each of the two runs above advances the simulation by a fixed 1/60 s per callback, discards 30 warmup frames, then records 1–36,000 requested frames. Use `pad`, `flight 300`, or `map 1500` for other views. The logical canvas is 1728 × 1117 points. Each frame checks color, depth and output textures against 3456 × 2234. The serial test waits after every submission, then saves the last frame as a PNG outside the timed region. Presentation opens a temporary borderless window on the built-in display when available, requests 60 Hz, ignores manual flight controls, drains the asynchronous callbacks and closes automatically. Its capture path argument is unused. A stalled run with no progress for five seconds fails.

CSV rows follow submission order. Times are milliseconds. `callback_ms` includes simulation, terrain, forecasts and UI. `submit_ms` covers buffer waits, uploads, encoding and commit. `gpu_ms` measures the command buffer's GPU start to end. `ready_ms` goes from frame start through GPU completion, including drawable acquisition and any queued work. `in_flight` counts submitted frames including this one whose GPU work was unfinished at commit. `patches` counts terrain instances.

Offscreen `end_to_end_ms` runs from callback start through the completed GPU wait. Onscreen it runs from drawable acquisition start to actual presentation, including queue latency. `gpu_end_ms` and `presented_ms` use the first measured frame's start as origin. `interval_ms` measures successive presentations including the last warmup frame. Zero presentation fields mean offscreen or dropped. Count dropped frames separately. `hitch` flags intervals over 33.33 ms or the equivalent serial elapsed time.

Use presentation intervals for cadence. CPU and GPU work overlap, so adding stage percentiles gives misleading frame times. Save stderr for device and attachment details. Record the display mode, OS, driver, power and thermal state alongside the CSV as described in the [validation plan](../../design/validation.md). These single-craft samples cover a subset of that plan.

### Render thread CPU time

Set `ASTRAL_EXPLORERS_PROFILE_CPU=1` alongside `ASTRAL_EXPLORERS_PROFILE` to append
`callback_cpu_ms`, `submit_cpu_ms` and the diagnostic fields below. For a paired comparison, add
`--cpu` to `compare.py`. Both executables must support these readings.
The two CPU columns use the current thread's CPU clock at callback entry, after
Rust returns and just after commit. This includes the simulation in
fixed-clock captures. Live physics, compiler, driver and other worker
threads are outside this clock. The corresponding elapsed columns include
time waiting for a buffer or another thread and time off CPU. A gap alone
cannot identify its cause. Keep elapsed times for the acceptance criteria.

- `frame_ms` measures callback start to callback start, including the gap from the last warmup frame. This matches the live HUD clock.
- `acquire_ms` measures draw entry through callback start, including drawable acquisition. It is zero offscreen.
- `idle_ms` measures the previous submission's return to this draw's entry. It can include scheduling, throttling or a serial GPU wait.
- `queue_ms` measures commit start to GPU start. This can overlap the end of submission.
- `target_ms` measures draw entry to the requested presentation time. Zero means there was no explicit target.
- `visible` records the macOS window visibility bit at draw entry. It can lag a transition and is always zero offscreen.
- `drawable_ms` measures the render pass and drawable requests within `acquire_ms`.
- `slot_wait_ms` measures the wait for the upload buffer's previous reader within `submit_ms`.
- `completion_ms` measures GPU end to entry into the command buffer's completion handler. This can overlap the serial wait.

For an example of how to separate these clocks, see the [recorded flight
diagnostic](../mission/FRAMES.md#presentation-and-landing-diagnostic). Its
optional `--cover` sets `ASTRAL_EXPLORERS_PROFILE_COVER=1` on the paced
process to cover the game with its own window for two seconds.

```sh
ASTRAL_EXPLORERS_PROFILE=360 ASTRAL_EXPLORERS_PROFILE_CPU=1 target/release/astral-explorers --capture target/load.png flight 295 >target/load.csv
```

For a transport check, pass the same build twice to the
[paired driver](#paired-release-builds) with `--cpu --pairs 2 --frames 60`
and the scenes `flight 295` and `track 8.6 pair`. On the M3 Max all 480
rows carried finite nonnegative samples. In the first flight set the
callback had p95 4.974 ms on CPU and 4.986 ms elapsed. The original
columns stay in the same order when profiling without `--cpu`.

## Uncapped interactive path

`ASTRAL_EXPLORERS_PROFILE=360 ASTRAL_EXPLORERS_PRESENT=uncapped target/release/astral-explorers --capture target/ascent.png flight 45 >target/live.csv` uses the manual Metal draw loop and live 60 Hz worker. The two fixed-rate comparison modes above remain available. The worker starts at the first callback. Standard error reports elapsed time, mission time, ticks and total physics time including warmup and the final drain. Keep at most two GPU submissions in flight. The normal window suspends drawing while occluded. This benchmark also requests drawables while occluded, so check the display state before interpreting the results.

The M3 Max completed 360 measured frames at 119.97 GPU completions/s, from the first and last GPU timestamps. GPU p95 was 5.38 ms. The 197 physics ticks took 4.58 ms total and advanced the mission 3.283 s over 3.287 s wall time. The built-in panel was asleep, so there were no physical presentation samples. This measures rendering throughput only.

## Flight measurements

The 120 Hz panel can present successive frames 8.33 and 25 ms apart even when the app averages 60 fps. At half the display's maximum rate, the renderer requests presentation on a regular clock with one frame for rendering and an extra refresh for composition. It resets the clock when timing slips by more than half a frame. Other rates keep the ordinary Metal presentation path.

On the built-in M3 Max panel, a paced High-quality trial with `flight 295` displayed all 300 measured frames in 5.00 s. The p99 interval was 16.67 ms. Three intervals were 25 ms and three were 8.33 ms. Median callback-to-presentation latency was 36.54 ms, including display queuing. GPU p95 was 7.86 ms and p99 readiness was 13.65 ms. This trial preceded the selector. The display was asleep during the final Balanced presentation check and no drawables arrived.

For a repeatable offscreen run, use the same scene arguments in the serial command above with `ASTRAL_EXPLORERS_CLOUDS=balanced ASTRAL_EXPLORERS_PROFILE=600`. The Mac reported macOS 27.2.1 (26B131), 36 GiB, nominal thermal state, low power mode off and 3456 × 2234 color, depth and output with 4× MSAA.

| Start | GPU p95 | End-to-end p99 | Maximum |
|---|---:|---:|---:|
| `pad` | 1.67 ms | 2.88 ms | 2.91 ms |
| `flight 20` | 1.96 ms | 2.98 ms | 3.39 ms |
| `flight 36` | 1.81 ms | 3.44 ms | 3.87 ms |
| `flight 295` | 1.79 ms | 5.61 ms | 9.44 ms |
| `flight 365` | 1.52 ms | 2.26 ms | 2.33 ms |
| `map 540` | 0.98 ms | 1.68 ms | 1.71 ms |

A longer serial launch with `ASTRAL_EXPLORERS_CLOUDS=balanced ASTRAL_EXPLORERS_PROFILE=10000 target/release/astral-explorers --capture target/launch.png flight 0 >target/launch.csv` had p99 GPU time of 3.75 ms, readiness of 5.42 ms and end-to-end time of 5.73 ms. One frame took 19.14 ms through the CPU wait. Its GPU work finished at 11.00 ms. No serial frame exceeded 33.33 ms. The serial results used the render paths at 0d3b972 and the deterministic capture clock. The live simulation worker, competing GPU loads and larger craft need separate timing.

## Zoom in normal flight

To exercise the flight camera, use the release build with default terrain (0.5°) and Balanced clouds. The following commands run the live physics clock and full window render loop. Check stderr for display state and count zero presentation timestamps before interpreting intervals.

```sh
profile_zoom() {
    ASTRAL_EXPLORERS_PRESENT=uncapped ASTRAL_EXPLORERS_PROFILE_CPU=1 ASTRAL_EXPLORERS_PROFILE=480 \
        target/release/astral-explorers --capture "target/zoom-$1$2.png" "$@" >"target/zoom-$1$2.csv"
}
ASTRAL_EXPLORERS_FLIGHT_SWEEP=1 profile_zoom pad
for t in 28 48 90; do ASTRAL_EXPLORERS_FLIGHT_SWEEP=1 profile_zoom flight "$t"; done
ASTRAL_EXPLORERS_MAP_SWEEP=1 profile_zoom map 90 0 21 1
```

After warmup the flight sweep feeds the usual input handler 40 callbacks of −3 wheel units followed by 40 of +3 at (864, 518). This travels from the rocket to a planetary view and back. The map sweep uses its own 30-frame cycle. For a stationary control omit both sweep variables.

The M3 Max test used the 120 Hz built-in display, macOS 27.2.1, nominal thermal state, low power mode off and 3456 × 2234 with 4× MSAA. Times are nearest-rank p99 in ms. The first two builds had an awake panel and 400 and 480 measured frames per start respectively. The last column uses the rebuilt app with the forecast scheduling change, 480 frames per start. Metal reported no presentations on that pass, so only the live callback intervals are available. The final pass cannot establish displayed fps.

| Start | Original callbacks | Terrain and camera fixes | Original display | Display after terrain and camera fixes | Final callbacks |
|---|---:|---:|---:|---:|---:|
| Pad | 56.94 | 13.02 | 62.50 | 16.67 | 9.53 |
| Flight 28 s | 18.10 | 11.04 | 25.00 | 8.34 | 9.28 |
| Flight 48 s | 16.70 | 17.40 | 16.67 | 16.67 | 9.26 |
| Flight 90 s | 15.76 | 11.03 | 16.67 | 16.67 | 9.45 |
| Map 90 s | 8.80 | 8.73 | 8.34 | 8.34 | 9.45 |

On the pad, the camera briefly moved inside a ridge at 7.2 km zoom. The planet disappeared and the old cache dropped its grids. In one trace the next callback spent 59.02 of 59.16 ms rebuilding terrain, sampling 2,391 grids. GPU work took 8.10 ms. Rechecking clearance at the lifted eye keeps the planet visible. Flight now admits 160 new grids per frame, always allowing roots, and exposes complete levels together. Zoom reversals reuse grids from recent views. The cache trims in batches above 12,288 grids across all bodies (about 68 MiB of samples plus overhead), protecting the preceding view so even larger views can finish refining. Fast pulls can temporarily show coarser terrain. The final mesh and trees match a single settled capture. The on-screen pad sweeps went from 78 intervals over 17 ms and 10 unpresented frames to zero of each.

### Forecast scheduling and the earlier p99 increase

In the [two-layer comparison](../sky/README.md#two-layer-comparison), serial p99 rose from 10.05 to 14.38 ms while GPU p99 fell from 6.58 to 6.45 ms. Of the slowest 19 two-layer frames, 15 were in frames 101–146 of a single run starting at 51 s. The worst took 30.04 ms, including 24.66 ms in the callback and 4.65 ms on the GPU. Those logs did not measure individual waits.

After the terrain fix a 48.70 ms callback in flight used just 1.01 ms of render-thread CPU. Timing the coast prediction during a build showed the worker taking 28.60 ms to start a 1.18 ms forecast. Drawing waits for this result every time a forecast is requested. The dedicated thread now requests interactive QoS once on startup. The calculation, buffer reuse and same-frame join are unchanged. In two 1,850-frame stress runs starting at 44 s, waits over 4 ms fell from 208 to one. Compiler load and display state differed across runs. A second test held display state constant and alternated priority in four 1,080-frame runs during release compilation. Default priority had 0 and 42 waits over 4 ms. Interactive priority had zero in both runs. The delay was intermittent even at default priority.

Repeating the original six-scene serial workload with both layers and all fixes gave 11.86 ms p99, 13.06 ms maximum and zero frames over 16.67 ms in 1,800. GPU p99 was 7.66 ms. This includes the CPU clocks and excludes presentation.

### Cloud coverage experiment

Before the terrain changes, two passes in opposite order sampled 240 serial frames per setting in each of the three flight sweeps and the map sweep above (1,920 frames per setting). A test shader reduced humidity by 0.075 and multiplied the high-cloud ice field by its mask again. This kept the same ray steps. Across 6,144 equal-area directions, the fraction of low-cloud columns above 10% opacity fell from 25.7% to 14.0%. The sparse variant was only used for measurement.

| Clouds | Median GPU | Render-thread callback CPU p99 | Serial p99 |
|---|---:|---:|---:|
| Balanced | 2.67 ms | 15.94 ms | 21.64 ms |
| Sparse | 2.72 ms | 16.04 ms | 22.26 ms |
| Off | 2.02 ms | 16.08 ms | 22.42 ms |

Sparse weather still requires sampling the cloud layer and can delay early termination on opaque rays. There was no consistent benefit from reducing coverage. Turning clouds off saved about 0.65 ms of median GPU time but left the CPU spikes. Both weather layers and rendering quality are unchanged by the zoom fixes.

## Upper-atmosphere map zoom

A fixed lens after warmup misses the cost of changing terrain levels. Run a release build with the default 0.5° terrain setting and Balanced clouds.

```sh
for t in 200 220; do
    ASTRAL_EXPLORERS_MAP_SWEEP=1 ASTRAL_EXPLORERS_PROFILE=120 target/release/astral-explorers --capture "target/zoom$t.png" map "$t" 0 21 1 >"target/zoom$t.csv"
done
```

The current capture times sample the upper atmosphere during ascent. The historical table below used 85 and 100 s on an earlier trajectory.

After the usual 30 warmup frames, the test puts the cursor over the map and repeats 15 frames at +3 wheel units and 15 at −3. It reaches the 48× lens four times. For the baseline, apply just the sweep instrumentation in `native/host.m` to `150fd31`. These are paired pilot runs on that revision with and without the terrain changes on M3 Max at 3456 × 2234 with 4× MSAA. All times are in ms. Offscreen elapsed time includes CPU work, submission and the GPU wait. The in-game HUD instead measures time between callbacks.

| Start | Map terrain | CPU callback p95 | GPU p95 | Elapsed p95 | Elapsed p99 | Max patches |
|---|---|---:|---:|---:|---:|---:|
| 85 s | Original | 81.54 | 11.20 | 91.19 | 159.32 | 8,390 |
| 85 s | Streamed | 6.68 | 5.83 | 12.84 | 14.85 | 1,207 |
| 100 s | Original | 77.77 | 11.17 | 87.72 | 148.73 | 7,399 |
| 100 s | Streamed | 6.99 | 2.84 | 10.44 | 10.98 | 1,154 |

The lens used to request fine grids across the foreshortened limb and generate every missing patch immediately. The map now estimates projected area using the local normal and builds up to 112 new grids per frame across both bodies, always allowing the six roots per visible body. Levels become visible together to keep shared edges closed. During a fast camera move the terrain can briefly look coarser. One-shot captures render the settled mesh. Run `cargo test --bin astral-explorers streamed_map` to check lower-edge coverage throughout refinement and exact convergence in a paused 48× view.

## T08 Metal draw and layout

On a Mac with Metal and the SDK, run from the repository root.

```sh
MTL_DEBUG_LAYER=1 RUSTC_WRAPPER= cargo test --frozen --release --bin astral-explorers t08_metal -- --ignored --nocapture
```

The [Rust check](../../src/metal_contract.rs) compiles an isolated
[Metal helper](contract.m) and passes it the game shader library plus a
[test kernel](contract.metal). Neither the helper nor that kernel ships with
the game. Color and depth use the production shape pipeline's shader
functions, 64 × 64 linear RGBA8 and Depth32Float with one sample and no
blending. The near triangle is drawn before a second overlapping triangle.
Oriented edges and barycentric weights at pixel centers predict all four
channels to within one level. Viewport depth must match exactly at every
pixel. No edge crosses a sample center.

The test sends 65,537 distinct 128-byte records containing the real Rust
vehicle vertex, a column-major matrix and four integer tags. The input
starts 256 bytes into its buffer and output starts 512 bytes in. There
are 257 workgroups of 256 threads. The last group has one valid thread.
The GPU reverses the order after record zero, multiplies by a fixed vector
and writes 16 words per record. All words must match. Both ends of both
buffers have guard bytes. A second dispatch swaps the color and flags
words on every input after record zero while preserving stride.

On the Apple M3 Max with Metal API validation enabled, both dispatches
preserved every guard. All correct records passed and all 65,536 swapped
records were detected. The 2,342 background, 602 near-only, 526 far-only
and 626 overlapping pixels had exact depth and zero channel error.

### Window lifecycle

With an awake Mac display, run

```sh
MTL_DEBUG_LAYER=1 RUSTC_WRAPPER= cargo test --frozen --release --bin astral-explorers t08_window -- --ignored --nocapture
```

[window.m](window.m) opens a small temporary AppKit window and runs
the regular Metal view and its two-submission loop. A frame counts only
when the drawable has a positive presentation timestamp at the expected
size. Each resize checks the depth and color attachments against that
drawable and the callback's logical size against the window. No new
submission is allowed for 150 ms after minimization and occlusion,
including an explicit frame request. Each step times out after 5 s.

The M3 Max on the built-in 2× display presented at 640 × 400, resized
to 906 × 538, stopped while hidden, presented at 906 × 538 on restore
and returned to 640 × 400. Metal validation was enabled. The window
test measures availability and correct sizing. Use the full-panel
profiles above for timing.

### Pilot and map agreement

Run `cargo test --frozen --bin astral-explorers t30_pilot -- --nocapture` at the
repository root. At T+45.25, 540.375, 20,999.625 and 21,474.75 seconds,
the test cycles the pilot view, switches to the tilted 12× map, then
returns to flight and resets the camera. It reconstructs the mass center
from the pilot view's local vertical, altitude and radius. It projects
that point using the map's packed eye-relative primary center and view
axes. The ship marker must remain centered in craft focus.

The largest position error in the packed flight data was
0.01144 m across both primaries. The largest map discrepancy was
0.000175 pixels at 3456 × 2234. The original state and the next 60 Hz
step matched a separate flight with no camera input in epoch, primary,
position, velocity, coast epoch, mass, attitude direction and spin.

### Camera motion near Lune

The same `t08_metal` run uses [lunar.m](lunar.m) and the production
flight camera to draw [Vernier](../../examples/vernier.craft) at
T+24,000 s, roughly 67 km above Lune. The camera and craft travel
together across a single-precision rounding boundary at a distance
of over 12,000 km from the inertial origin. The CPU check also runs
with `cargo test --frozen --bin astral-explorers t08_centimeter`. It checks the
pilot sight line, the camera-relative basis and translation, and the
centimeter of motion relative to the ground.

Only the hull writes depth. Compare sample zero of every pixel in
3456 × 2234 Depth32Float, with the production 4× MSAA pipeline and
reversed depth. All 267,649 covered pixels stayed in place on the M3
Max with Metal validation enabled. As a negative control, rounding the
two absolute vehicle positions to single precision before differencing
them gave a one-meter step. With the camera still moving accurately
this changed 230,880 pixels and shifted the centroid 118.239 pixels
vertically.

### Upload buffers and resizing

The same command also builds [turnover.m](turnover.m) with the game host.
The fixture starts the three upload buffers at four terrain instances
each. A shared event holds the GPU while the host submits five patches
and then one in a different position. It changes the width from 192 to
208 pixels, replaces the vehicle mesh and indices, changes the overlay
and overwrites the source arrays before releasing the GPU.

Each patch has a unique depth. The fixture checks all pixels against
the expected depth, excluding only the diagonal through the hull's
edge pixels. A separate BGRA sample checks the HUD over the hull.
While both submissions are outstanding, a test allocator fails the
vertex, index, upload and three sky texture allocations one at a time.
The old resources must stay valid. The test then retries at 224 pixels
and alternates one and five patches over two more turns of the ring.
It also draws a fireball behind a terrain tile, checks occlusion and
unchanged scene depth, compares fragments, scrape sparks, tank fire and
leaking propellant in vacuum, and verifies that smoke lingers only in air.
Expired sparks, mist and smoke must leave the original pixels intact.
Run at one sample and, when available, 4× MSAA. All attachments in this
check are offscreen.

## Isolating render cost

Use the [KFR recipe](FORMAT.md#desktop-capture-and-replay) to hold scene
data fixed across frames. Replace `track 8.6 pair` with the other scene
arguments in the table. The M3 Max used 4× MSAA, default settings, 30
warmup frames and 360 measured offscreen frames for each full-panel
recording. The last PNG in each replay matched the source image exactly.

| Input | KFR bytes | Terrain patches | GPU p95 | End-to-end p95 | End-to-end p99 |
|---|---:|---:|---:|---:|---:|
| `flight 45` | 3,620,312 | 945 | 3.72 ms | 4.26 ms | 4.48 ms |
| `map 540` | 842,532 | 222 | 2.36 ms | 2.83 ms | 3.02 ms |
| `track 8.6 pair` | 3,610,444 | 1,129 | 5.29 ms | 5.77 ms | 5.86 ms |
| `rendezvous 30` | 3,799,108 | 836 | 3.63 ms | 4.06 ms | 4.23 ms |

The same 360-frame track run with normal view generation produced an
identical frame record. Its callback p95 was 1.684 ms, versus 0.002 ms
for replay. End-to-end p95 was 7.10 ms. Both include command encoding,
uploads and the GPU wait. These are fixed views without presentation or
a live physics worker. Compare frame generation and GPU costs separately.

## Paired release builds

Keep two release executables compiled with the same toolchain, optimization
and features. Both need the frame recorder. From the project root, choose
a new output path and run on macOS with Python 3 and Metal.

```sh
python3 benchmarks/frame/compare.py target/frames.csv.gz \
    --compare target/before/astral-explorers target/after/astral-explorers \
    --scene 'track 8.6 pair' --scene 'flight 295' --scene 'flight 45' --scene 'map 540' \
    2>target/frames.log
python3 benchmarks/frame/compare.py target/frames.csv.gz
```

The first command randomizes the order of 30 pairs per scene, with each
build running first 15 times. The default seed is 481. Each fresh process
uses default quality and the serial full-panel clock, with 30 warmup
frames and 360 measured frames. The driver removes inherited `ASTRAL_EXPLORERS_*`
settings. Keep the log for OS, GPU, thermal state, power and attachment
sizes. A short `--pairs 2 --frames 30` run is useful for setup checks.

Both builds must emit the same patch counts for every frame and an
identical final KFR. If PNG bytes differ, the driver retains both PNGs
and their common frame beside the series, finishes the schedule and
returns a failure for inspection. The directory suffix is the schedule
number printed with the scene, pair and first build. Inspect the images
and repeat the immutable frame before interpreting a timing difference.
The second command reads timings only.

### Paired mission windows

Use `--scene 'timeline FILE START_TICK [--map]'` to replay equal windows
of a [mission recording](../mission/FRAMES.md). For example, a short
check of the complete impact branch on two compatible Metal builds is

```sh
python3 -B benchmarks/frame/compare.py target/impact.csv.gz \
    --compare target/before/astral-explorers target/after/astral-explorers \
    --scene 'timeline benchmarks/mission/impact.kmr 0' --cpu --frames 68 --pairs 2
```

The first measured frame publishes tick `START_TICK + 1`. The preceding
30 frames advance the recording where possible and hold tick zero for
any remaining warmup. Both processes must produce a fresh trace with
every expected frame and tick. Compare all fields through collision
starts, including the exact simulation time and body, before using the
timings. Only the two step clocks may differ. The patch counts and
final KFR and PNG checks above still apply. The temporary traces are
discarded after validation. For a 10,000-frame sample of this short
recording, use 148 pairs (10,064 measured frames per build).

### Paired frame replays

Use repeatable `--replay FILE.kfr` arguments to measure submission
and rendering of immutable inputs. Each file needs a distinct name,
full-panel dimensions and a format supported by both executables.
Keep captures and replays in separate series. For a short harness
check, use the same binary on both sides.

```sh
bin=target/release/astral-explorers
ASTRAL_EXPLORERS_PANEL=1 ASTRAL_EXPLORERS_RECORD_FRAME=target/launch.kfr \
    "$bin" --capture target/launch.png flight 45
python3 -B benchmarks/frame/compare.py target/check.csv.gz \
    --compare "$bin" "$bin" --replay target/launch.kfr --cpu --pairs 2 --frames 5
python3 -B -m unittest discover -s benchmarks/frame
```

Both modes require a fresh nonempty PNG from each run. A differing
PNG keeps both images and the input KFR for inspection. A replay
does no simulation or live scene extraction. Its callback can be
very short. Compare GPU, submission CPU and end-to-end timings.

Each gzip CSV row retains the profile's frame number, callback, submission,
GPU and end-to-end times in milliseconds and patch count. Build 0 is the
baseline. The report gives pooled nearest-rank percentiles and maxima.
For each paired process block it computes the percentage change in that
block's p95 and p99. It reports their median and 95% percentile intervals
from 10,000 paired bootstrap draws with seed 733. The report flags
and omits zero baselines for the optional GPU and submission CPU
ratios. A zero baseline for callback or end-to-end time invalidates
the series. Negative values mean faster. This keeps correlated frames together. Use the
[performance criteria](../../design/validation.md#when-to-adopt-a-faster-path)
on representative and stress traces. Offscreen measurements exclude
physical presentation and the live simulation worker.

### Paired Vulkan replays

Build both executables with Vulkan support. Use `--replay` with one
or more immutable KFR files, as in the [VIEW matrix](view.md).
Choose one sample count per output file. Use the same driver and
device for both builds.

```sh
python3 -B benchmarks/frame/compare.py target/vk-4.csv.gz \
    --compare "$BEFORE" "$AFTER" --vulkan-msaa 4 --pairs 30 --frames 360 \
    --replay target/view/matrix/orbit-2048-1.kfr \
    --replay target/view/matrix/launch-2048-95.kfr
python3 -B benchmarks/frame/compare.py target/vk-4.csv.gz
python3 -B -m unittest discover -s benchmarks/frame
```

Use `--vulkan-msaa 1` for a single sample. Every process checks
all frames, including 30 warmups, against its first BGRA readback.
The driver checks both PNGs, driver name, sample count, frame order,
timing bounds and verification count. Only measured frames enter
the CSV, starting at zero. The native limit is 36,000 including warmup.

The [native clocks](../../native/vulkan/host.c) measure elapsed wall
time. `replay_submit_ms` starts before the callback and runs through
command buffer submission, including the requested texture download.
`fence_wait_ms` measures the following wait. `readback_total_ms` spans
both plus fence release, mapping, comparison and unmapping. PNG encoding
happens afterward. The report applies the same paired statistics as the
Metal driver. A zero baseline for submit or total invalidates the series.
Fence waits can overlap work submitted earlier. GPU timestamps, CPU
thread time, presentation, simulation and frame production need separate
measurements.

## Atmospheric forecasts

For a recorded mission, use `--recording FILE`. The probe times each
recorded control tick and a fresh passive forecast separately. Frame
zero follows the first tick. All ticks are included so a collision
during the first 30 frames stays visible. Use `--trace` and compare the
files with `cmp` to check every forecast sample, patch and turn.

```sh
RUSTC_WRAPPER= cargo build --frozen --release --no-default-features --example forecast_perf
target/release/examples/forecast_perf --recording benchmarks/mission/impact.kmr
target/release/examples/forecast_perf --recording benchmarks/mission/impact.kmr --trace >target/impact-knots.txt
```

To measure flight dynamics without drawing, run the [headless forecast
probe](../../examples/forecast_perf.rs). It advances the default Kestrel
at 60 Hz, runs 30 warmup frames, then times 360 simulation and forecast
updates separately. `--burn` plans an impulse 9.125 s after the requested
start, with 12 m/s prograde, −7 m/s normal and 5 m/s radial. The probe
keeps the impulse out of the real flight.

```sh
cargo run --frozen --release --no-default-features --example forecast_perf -- 295 --burn
cargo run --frozen --release --no-default-features --example forecast_perf -- 295 --burn --trace >target/knots.txt
cargo test --frozen --lib forecast_first_drag
```

`--trace` includes warmup and prints the live state, dropped bodies and
every forecast sample, apsis, patch and maneuver. Compare the two output
files with `cmp`. With and without sharing the first drag sample, all
2,730 forecasts were byte-identical at starts 0, 45, 295 and 540 s and at
the last three starts with a planned burn. The library test checks entry
from vacuum and a low hypersonic pass against a fresh force at each
integration stage, through a planning impulse and surface contact.

The [paired frame timings](forecast.csv.gz) use commit `f7f7411` with
`native/host.m` and `native/pipeline.metal` from `895fa05` in both builds.
Build 1 adds only the drag change. This isolates the physics edit from
concurrent work on landing gear and rendering. Use Rust 1.95.0 with default features,
ThinLTO and one codegen unit. To reconstruct the original builds, run
`git show e65d933:benchmarks/frame/README.md` and find **Atmospheric
forecasts**. Use the comparison driver from that revision. Run
`git show e65d933:benchmarks/frame/compare.py > target/compare-historical.py`
after creating `target`, then substitute that script in the recipe.

Apple M3 Max, 36 GiB, macOS 27.2.1 (26B131), nominal thermal state,
low power off. All 320 runs used 3456 × 2234 offscreen with 4× MSAA.
Every paired patch sequence, final KFR and final PNG matched. There
were 14,400 warm frames per build per case. The table gives pooled
end-to-end p95 in milliseconds, median paired changes with 95% intervals,
and the count of serial frames over 33.33 ms.

| Start | p95 before → after | Paired p95 change | Paired p99 change | Hitches |
|---|---:|---:|---:|---:|
| 295 s, planned burn | 17.280 → 15.585 | −13.36% [−14.21, −11.99] | −9.72% [−12.17, −8.38] | 29 → 1 |
| 295 s | 10.713 → 9.683 | −1.16% [−3.34, +0.50] | −7.31% [−11.20, −3.65] | 0 → 2 |
| 45 s | 9.061 → 8.479 | −10.55% [−11.20, −8.85] | −8.83% [−9.42, −7.32] | 3 → 1 |
| Map, 540 s | 3.284 → 3.278 | −0.45% [−1.59, +0.62] | −0.30% [−2.10, +0.87] | 0 → 0 |

The planned-burn view computes both the coast and the maneuver. It
meets the 10% p95 target. None of the p99 intervals reaches a 5% loss.
The 295 s view without a burn had a 15.25% paired callback improvement
at p95 but a small, uncertain change in elapsed frame time. Its slowest
frame rose from 14.75 to 88.70 ms. The planned burn still took over
16.67 ms on 230 of 14,400 frames. This is a serial benchmark with a
fixed clock. Presentation and the full fleet budget remain separate checks.

## Repeated vehicle draws

The [readback check](FORMAT.md#repeated-readback) exposed occasional changes
in vehicle shading at 4× MSAA on the M3 Max. The same ascent frame had up to
12 levels of variation in a channel on one run. With the model hidden, 400
repeats matched. With a single sample, 500 repeats matched. These controls
narrow the problem but do not identify a hardware cause.

At the time of this benchmark the vehicle shader rejected transparent
plume fragments before they could write depth. [KFR v17](FORMAT.md)
moves all exhaust to the depth-tested effects pass, which never writes depth. The ground at the end of the course's primary draw
uses its own opaque pipeline. It can skip hidden fragments without running
the vehicle shader. The host finds this range once per mesh revision and
keeps each triangle in its original order. All secondary draws use the
vehicle pipeline.

This changes rasterized colors at some edges. Comparing one full-panel
readback to the earlier shader on the same input, 2,346 pixels changed at
`flight 45`, 1,971 at `flight 295` and 494 at `track 8.6 pair`, out of
7,720,704 each. The largest per-channel changes were 59, 21 and 16.
Repeatability comparisons use the same shader for every frame.

With Metal API validation on, every BGRA byte matched frame zero of its
sequence. The four profiled inputs used `ASTRAL_EXPLORERS_PROFILE=360` to record the
last frame. Other recordings used `ASTRAL_EXPLORERS_PANEL=1` and a single capture.

| Recording | Repeats including frame zero |
|---|---:|
| Profiled `flight 45` | 1,000 |
| Profiled `flight 295` | 500 |
| Profiled `track 8.6 pair` | 1,200 |
| Profiled `map 540` | 160 |
| `bay` | 600 |
| `entry 52` | 250 |
| `jets 1` | 250 |

Without validation, a pilot with four fresh 360-frame replay processes
per build measured GPU p95 at 6.55 and 5.05 ms on the paired track, 4.07
and 4.06 ms at 45 s, and 3.61 and 3.72 ms at 295 s, old shader first.
The pilot checks cost during a correctness fix. It is too short to
establish a performance improvement.

## Repeated terrain and sky views

The landscape can retain a completed view across draws. Its key covers
the terrain revision, both eye positions and the entire view. It keeps
refining an incomplete map. When the view changes, a patch fully snapped
to its parent projects 25 distinct points into the original 81 slots.
In tests the per-vertex implementation checks every emitted field.

The Metal sky pass compares all 92 scene words, including the simulated weather phase.
A matching image must have the right dimensions and a completed or
already submitted producer on the same queue. The renderer never waits
for that producer on the CPU. Fixed-frame replay forces a fresh sky pass
so comparisons still include rendering the sky.

```sh
cargo test --frozen --bin astral-explorers landscape::
MTL_DEBUG_LAYER=1 cargo test --frozen --release --bin astral-explorers t08_metal_resource_turnover -- --ignored --nocapture
```

The turnover check covers each of the 92 scene words, an unsubmitted
producer, in-flight and completed producers, resizing and forced
regeneration. It compares resolved images at 1× and 4× MSAA.

For the [paired measurements](world.csv.gz), both builds used the same
physics and CPU timing instrumentation. Use the original commands under
**Repeated terrain and sky views** in
[`e65d933`’s benchmark instructions](#atmospheric-forecasts).

M3 Max, 36 GiB, macOS 27.2.1 (26B131), nominal thermal state, low power
off. All 480 processes used 3456 × 2234 with 4× MSAA. Each build had
21,600 measured frames per scene. Every patch count sequence, final KFR
and PNG agreed. Times are pooled serial elapsed p95 in ms, paired median
changes with 95% intervals, and counts over 33.33 ms.

| Scene | p95 before → after | Paired p95 change | Paired p99 change | Hitches |
|---|---:|---:|---:|---:|
| Fixed two-rover view | 6.929 → 5.277 | −23.24% [−23.42, −22.84] | −23.66% [−27.74, −22.85] | 6 → 0 |
| Flight, 295 s | 9.075 → 8.916 | −2.15% [−2.49, −1.01] | −1.64% [−2.55, −0.89] | 2 → 7 |
| Flight, 45 s | 8.577 → 8.405 | −4.28% [−5.09, −3.71] | −3.92% [−5.16, −2.92] | 2 → 3 |
| Map, 540 s | 3.287 → 3.357 | −0.86% [−1.38, +0.31] | +1.48% [+0.40, +2.26] | 0 → 0 |

The fixed view meets the 10% p95 target. Its callback p95 fell from
1.668 to 0.021 ms. Under motion every paired p99 interval is within
the 5% regression limit. Rare stalls remain. In the 295 s flight, the
slowest new frame took 130.013 ms. Of its 124.888 ms callback, the
render thread spent 5.694 ms on CPU. These measurements cannot identify
the cause of the remaining delay.

### Physical panel under motion

On the same Mac with the built-in 120 Hz display awake, the two runs
below used the terrain and sky change on the mission at `c9c15cc`
with the same native host and shader as the paired test. Use the original
commands under **Physical panel under motion** in
[`e65d933`’s benchmark instructions](#atmospheric-forecasts).

| Mode | Displayed | Display rate | GPU p95 | Ready p99 | Interval p99 | Longest interval |
|---|---:|---:|---:|---:|---:|---:|
| [Paced flight](panel-motion-paced.csv.gz) | 360/360 | 60.00 fps | 6.495 ms | 12.387 ms | 16.670 ms | 25.003 ms |
| [Live planned burn](panel-motion-live.csv.gz) | 581/600 | 112.26 fps | 6.388 ms | 22.853 ms | 16.668 ms | 25.000 ms |

The paced run had 35.825 ms median acquisition-to-presentation latency.
With the live clock, GPU completion was 115.80 fps. The worker advanced
343 ticks in 5.640 ms of step time, covering 5.717 s of mission time in
5.721 s wall time including warmup. Neither run had a presentation gap
over 33.33 ms. The live run still exceeds 16.67 ms readiness at p99.
These short runs do not qualify the fleet workload.

## Concurrent forecasts

When the last coast predicted an impact with at least 32 samples and
the craft is at Vale, the chart can overlap its next coast calculation
with preparing the pilot view or computing a maneuver path. A single
worker takes a copy of the active airframe and kinematics. Both paths
use the same atmospheric model and instant. The previous path only
guides scheduling. The frame joins its own result before drawing.
Failure to start or receive falls back to local computation.

```sh
cargo test --frozen --lib forecast_input_keeps_one_instant
cargo test --frozen --bin astral-explorers forecast_worker::
```

Use the original commands under **Concurrent forecasts** in
[`e65d933`’s benchmark instructions](#atmospheric-forecasts).

[Full-panel comparison](worker.csv.gz) on the same M3 Max, macOS 27.2.1
(26B131), 3456 × 2234, 4× MSAA. Each scene used 50 randomized pairs
of processes, 30 warmup frames and 360 measurements per process.
Times are pooled serial elapsed p95 in ms, paired median changes
with 95% intervals and counts over 33.33 ms. The CPU counter measures
the render thread alone. It excludes work done on the coast thread.

| Scene | p95 before → after | Paired p95 change | Paired p99 change | Hitches |
|---|---:|---:|---:|---:|
| Flight, 295 s with node | 16.118 → 10.813 | −34.63% [−35.68, −34.08] | −32.19% [−34.99, −28.43] | 22 → 5 |
| Flight, 295 s | 8.965 → 8.713 | −2.88% [−3.68, −2.57] | −6.17% [−6.87, −5.28] | 1 → 1 |
| Flight, 45 s | 8.496 → 7.630 | −8.18% [−9.45, −7.75] | −7.44% [−7.88, −6.75] | 4 → 0 |
| Map, 540 s | 3.573 → 3.606 | +0.03% [−0.47, +0.64] | +0.12% [−0.72, +1.00] | 0 → 0 |
| Map, 295 s with node | 16.884 → 12.384 | −30.69% [−31.97, −28.52] | −25.87% [−26.91, −23.40] | 31 → 5 |

All 250 pairs agreed on the patch sequence, final KFR and PNG. Every
process reported nominal thermals with low power off. The two planned
burns both clear the 10% p95 target. Frames over 16.67 ms fell from 513
to 54 in the pilot view and from 1,334 to 65 on the map. The longest
new frame took 83.169 ms on this map. Callback time was 80.162 ms
including 11.674 ms of main thread CPU time. The remaining delay can
include the coast worker and scheduling. The idle map did not start
a worker. Its 95% interval still admits a 1% increase in p99 frame time.

## Ballistic airframe geometry trial

**Decision** — Keep the existing forecast implementation. The
[experimental patch](pose.patch.gz) stays out of the game.

A ballistic forecast holds attitude, mass distribution, angular velocity
and fin commands fixed. On first use it computes the velocity due to spin
at each site, candidate blocker geometry and fin strip directions. The
cache expires with this forecast. Every integration stage still recomputes
relative wind, wakes, pressure, Mach effects and stall. The flight solver
continues to take current geometry, including flex and damage.

```sh
git show e65d933:benchmarks/frame/README.md
```

First make the `work` directory and `worker`
binary in the historical instructions under **Repeated terrain and sky
views** and **Concurrent forecasts** at `e65d933`. These use the release
target and environment names from that revision. Apply only this change
to its simulation sources and use the driver from that same revision.

```sh
gzip -dc benchmarks/frame/pose.patch.gz | (cd "$work" && git apply)
(cd "$work" && RUSTC_WRAPPER= cargo test --frozen --lib t07_ballistic_force)
(cd "$work" && RUSTC_WRAPPER= CARGO_TARGET_DIR=target cargo build --release --frozen --bin klone)
git show e65d933:benchmarks/frame/compare.py > target/compare-historical.py
python3 target/compare-historical.py target/pose.csv.gz \
    --compare "$work/worker" "$work/target/release/klone" --seed 2381 --pairs 50 --cpu \
    --scene 'flight 295 --node 304.125 12 -7 5' --scene 'flight 295' \
    --scene 'flight 45' --scene 'map 540' \
    --scene 'map 295 71 38 12 --node 304.125 12 -7 5' 2>target/pose.log
python3 target/compare-historical.py target/pose-control.csv.gz \
    --compare "$work/worker" "$work/target/release/klone" --seed 4093 --pairs 80 --cpu \
    --scene 'map 540' 2>target/pose-control.log
python3 benchmarks/frame/compare.py benchmarks/frame/pose.csv.gz
```

[Full-panel timings](pose.csv.gz) on the M3 Max with 36 GiB, macOS
27.2.1 (26B131), Rust 1.95.0, 3456 × 2234 offscreen at 4× MSAA.
Each scene had 50 randomized process pairs, 360 frames per build
after 30 warmups. The idle map has 80 more pairs, numbered 50–129. The table gives pooled elapsed p95 in ms,
median paired changes with 95% intervals and counts over 33.33 ms.
The render thread CPU clock excludes the coast worker.

| Scene | p95 before → after | Paired p95 change | Paired p99 change | Hitches |
|---|---:|---:|---:|---:|
| Flight, 295 s with node | 13.931 → 11.883 | −12.30% [−16.32, −10.51] | −13.37% [−18.52, −9.13] | 47 → 16 |
| Flight, 295 s | 11.298 → 9.924 | −13.24% [−17.33, −9.91] | −16.34% [−20.64, −12.54] | 18 → 13 |
| Flight, 45 s | 9.523 → 8.655 | −12.93% [−15.81, −11.04] | −13.49% [−15.74, −11.24] | 19 → 22 |
| Map, 295 s with node | 13.733 → 12.060 | −14.76% [−18.60, −10.95] | −12.47% [−18.29, −8.75] | 79 → 53 |
| Map, 540 s | 3.305 → 3.388 | +0.30% [−0.98, +1.94] | +2.14% [−0.91, +5.34] | 2 → 5 |

All 330 pairs matched on patch counts throughout, final frame record
and PNG. The separate forecast probe also matched all 2,730 traces.
Of 660 processes, 447 reported nominal and 213 fair thermal state,
all with low power off. The longest experimental frame took 159.635 ms
on the map with a planned burn. Its Rust callback lasted 146.800 ms,
including 7.710 ms of render thread CPU time.

The first 50 idle map pairs gave a p99 change of +1.74% [−2.07, +6.36].
The repeat alone gave +3.02% [−1.82, +6.30]. Across all 130 pairs
the upper bound still exceeded the 5% regression limit. The callback
itself measured −0.15% [−2.29, +2.47] at p99. The data do not show
a definite slowdown, but the full-frame evidence remains inconclusive
under the [adoption rule](../../design/validation.md#when-to-adopt-a-faster-path).

## Live shader replacement

The [development menu](../../README.md#edit-metal-shaders-during-play)
builds a new Metal library, fifteen draw pipelines, the sky compute pipeline
and six procedural textures. The new textures contain optical depth,
cloud noise, ground noise, weather, cirrus and tree silhouettes. Four of
the draw pipelines share the [terrain fragment shader](../../content/terrain/reflectance.md)
and specialize it for different sets of visible bodies. The compiler
uses a private command queue. It waits for the bake, checks an actual HUD
color and reversed-depth vehicle projection, then rereads all sources to
detect changes during the build. It compares argument types, names,
slots, access, sizes, alignment, field offsets and texture shapes against
the embedded shader's reflection. Current bridge structs are flat.
Adding nested layouts or changing a binding requires a rebuild.

The main queue accepts only the last request and publishes it before
drawing. A later request invalidates any unpublished candidate, even if
that later build fails. The [test helper](reload.m) modifies private copies
of the Metal sources. The Metal API validation run covers both 1× and
4× MSAA, draws during compilation, coalescing, three old draws held on
a shared event, release after the final completion, a shader-only edit
and a visible optical texture change. It rejects nine edits per sample
count including a missing entry point, a compilation error, swapped
same-size fields, stride and binding changes, a metre-to-millimetre
error and a wrong HUD color. Both the last good pixels and the successful
return to the embedded sources are checked.

```sh
export RUSTC_WRAPPER=
MTL_DEBUG_LAYER=1 cargo test --release --frozen --bin astral-explorers t08_metal_shader_replacement -- --ignored --nocapture
cargo test --release --frozen --bin astral-explorers t09_shader_replacement_stress -- --ignored --nocapture
ASTRAL_EXPLORERS_REUSE_SHADERS=1 cargo test --release --frozen --bin astral-explorers t09_shader_replacement_stress -- --ignored --nocapture
cargo build --release --frozen --features dev-shaders --bin astral-explorers
! strings "${CARGO_TARGET_DIR:-target}/release/astral-explorers" | grep -E 'ASTRAL_EXPLORERS_SHADER_DIR|reloadShaders:|publishShaders|buildRequestedShaders'
```

The [stress check](reload_trials.h) alternates the first renderer to see
the edit between a live renderer and a new process. Each row requires
the 192 × 96 resolved BGRA image and all 32,768 optical texels to agree,
the output to change and the previous shader set to be released. The
new process loads the same fixed scene without sharing native objects.
Times run from the reload request or child launch through draw and
readback. Publication measures the main-thread install alone. The
helper uses an already built native executable. These times exclude
building or signing the application and do not qualify a physics swap.

M3 Max, 36 GiB, macOS 27.2.1 (26B131), 4× MSAA, API validation off for
timing. All 200 replacements agreed with fresh processes. Times in ms
include the initial compilations.

| Changes | Live p50 / p95 / p99 | Fresh p50 / p95 / p99 | Publish p99 / max | Resident MB, first → last |
|---|---:|---:|---:|---:|
| [100 distinct source edits](reload-trials.csv) | 1226.81 / 1275.92 / 1291.37 | 1367.63 / 1450.18 / 1563.61 | 1.485 / 2.365 | 29.21 → 56.74 |
| [100 changes alternating two edits](reload-reuse.csv) | 12.68 / 20.78 / 1213.30 | 148.99 / 165.52 / 1357.52 | 0.387 / 0.397 | 29.36 → 26.07 |

The first two alternating changes each took over a second. The next
98 took at most 21.46 ms live. In both tests Metal reported 17.33 MB
allocated at the end, unchanged since the second edit. Resident memory
grew across unique edits despite verified set retirement. The two-source
control peaked at 30.13 MB. The measurements do not establish a bound
for continued editing or identify the owner of the extra memory.

[Memory after shader edits](reload_memory.md) compares the resident
increase with the physical footprint after renderer retirement and
isolates the file-backed growth during library compilation.

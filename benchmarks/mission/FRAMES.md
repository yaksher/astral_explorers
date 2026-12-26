# Frame timing through recorded flight events

The original 3,779 offscreen frames all finished inside 16.67 ms. Metal
reported **1,178 of the matching paced drawables as undisplayed**. A
second pass through the five affected windows missed 715 of 1,800. Every
recorded simulation step including publication fit the budget in both
runs. These measurements leave sustained 60 Hz presentation unverified.

## Reproduce

From the repository root, use Python 3.10 or later and the macOS release
build. Choose new output paths. The paced tests open temporary windows
on the main display.

```sh
RUSTC_WRAPPER= cargo build --release --frozen --bin astral-explorers
bin=target/release/astral-explorers
python3 benchmarks/mission/frames.py target/frames.csv.gz --run "$bin"
python3 benchmarks/mission/frames.py target/confirm.csv.gz --run "$bin" \
  --case launch --case ascent --case descent --case landing --case map
```

For simulation and rendering costs without a window, use the same
executable with `--offscreen`. Each frame waits for GPU completion.
This run measures serial debt and cannot measure display cadence.

```sh
python3 -B benchmarks/mission/frames.py target/serial.csv.gz --run "$bin" --offscreen
python3 -B benchmarks/mission/frames.py target/serial.csv.gz
```

Offscreen archives label every row `offscreen`. The usual paired format
still requires both `serial` and `paced` for every case. An interrupted
capture leaves the requested output path free for a retry. The driver
validates all requested cases before publishing and refuses to overwrite
an existing series.

Live runs center the two stage separations, the switch to Lune in both
views and the start of the descent burn on their [checkpoint ticks](checkpoint_images.py).
When regenerating the tapes, copy those ticks from the [mission replay log](README.md)
into `CASES`. The driver checks each transition against the live timeline.
It reads each recording's length to capture the last 360 ticks on Lune
and all ticks of each orbital encounter.
The archived runs below used an earlier flight. The driver checks that
both display modes and every case in one file use the same schedule.

Read the [first pass](frames.csv.gz) and [repeat](confirm.csv.gz)
without opening a window or compiling the game.

```sh
python3 benchmarks/mission/frames.py benchmarks/mission/frames.csv.gz
python3 benchmarks/mission/frames.py benchmarks/mission/confirm.csv.gz
```

The [driver](frames.py) runs each window twice in separate processes,
first offscreen waiting for each command buffer, then paced at a requested
60 Hz. Both use the full 3456 × 2234 panel, scene and depth buffers with
4× MSAA. The reference machine was an M3 Max with 36 GiB on macOS
27.2.1 (26B131), Rust 1.95.0. The built-in Retina display was awake at
1728 × 1117 points, 2× scale, up to 120 Hz. Low power mode was off.
The host reported thermal state 0 throughout the first pass and for both
launch processes in the repeat, then 1 for the remaining eight processes.

## What the clocks measure

`--capture OUT.png timeline FILE.kmr TICK TRACE.csv [--map]` takes the last
completed tick before measured frame zero. Set `ASTRAL_EXPLORERS_PROFILE`
to the number of measured frames. The [timeline](../../src/mission_profile.rs)
replays the prefix before timing, then spends the 30 warmup frames on
the preceding 30 ticks. Shorter prefixes hold the initial shot for the
extra warmup frames. This keeps both early impacts in view.

Each measured frame advances one recorded 60 Hz control tick, including
its warp commands, irrespective of the display interval. The step timer
covers playback, simulation, copying the display snapshot and updating
the trail. This runs synchronously inside the render callback. It measures
the cost of doing both jobs on one thread. Live play uses a separate
writer and can overlap them. The trace is buffered until rendering ends.

The driver checks the tick, simulation time, primary, status, stage and
part counts, debris, topology revision, contact counters and terrain
patch count across each pair. It also compares the final KFR render
record byte for byte. All 13 pairs and all five repeats matched. The
repeated windows also matched their original trace fields on every tick.

- Serial elapsed time ends after the GPU wait. Ready time ends at the
  GPU completion timestamp. Both start at the beginning of the frame.
- Debt starts at zero in each window. Add the elapsed cost, subtract
  1000/60 ms and clamp to zero each frame. The report gives peak step
  debt and peak and final serial frame debt.
- Paced intervals use successive nonzero Metal presentation timestamps.
  Missing timestamps count separately. An interval across a gap retains
  the entire gap. Missing frames at the end have no subsequent interval.
  The report counts intervals over 25 ms and flags hitches over 33.33 ms.
  Percentiles use nearest rank, so a sparsely displayed window can have
  a low interval p99 even when most of its drawables went undisplayed.

## Results

All times below are milliseconds. N is frames per mode. The step, ready
and interval columns are from the paced pass. The last five rows repeat
only the affected windows, in the same order.

| Window | N | Serial p99 | Serial max | Step max | Ready p99 | Interval p99 | Interval max | Undisplayed |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| launch | 360 | 5.923 | 6.427 | 0.073 | 11.954 | 33.333 | 408.331 | 205 |
| ascent | 360 | 10.933 | 12.315 | 0.061 | 16.445 | 30.934 | 345.828 | 2 |
| atmosphere | 360 | 12.047 | 12.305 | 0.106 | 14.248 | 16.672 | 25.000 | 0 |
| stage1 | 360 | 6.101 | 7.878 | 0.035 | 13.879 | 16.673 | 54.166 | 0 |
| stage2 | 360 | 7.126 | 14.662 | 0.192 | 10.150 | 25.000 | 37.500 | 0 |
| entry | 360 | 1.891 | 2.146 | 0.123 | 5.274 | 16.673 | 33.333 | 0 |
| descent | 360 | 6.578 | 11.410 | 8.699 | 11.250 | 16.668 | 16.668 | 335 |
| landing | 360 | 7.035 | 7.346 | 0.494 | 15.100 | 5498.603 | 5498.603 | 308 |
| map | 360 | 3.101 | 3.136 | 0.063 | 4.307 | 25.000 | 25.000 | 328 |
| formation | 145 | 5.865 | 7.280 | 0.047 | 9.757 | 16.672 | 16.672 | 0 |
| closing | 92 | 5.637 | 5.637 | 1.516 | 10.373 | 16.672 | 16.672 | 0 |
| impact | 68 | 5.147 | 5.147 | 0.253 | 9.915 | 16.672 | 16.672 | 0 |
| avoid | 234 | 4.561 | 4.816 | 0.078 | 9.553 | 16.671 | 16.672 | 0 |
| launch (repeat) | 360 | 7.993 | 9.534 | 0.102 | 10.841 | 16.667 | 16.667 | 317 |
| ascent (repeat) | 360 | 7.549 | 7.751 | 0.159 | 11.718 | 29.166 | 29.166 | 324 |
| descent (repeat) | 360 | 8.517 | 10.960 | 7.166 | 15.640 | 37.499 | 1531.231 | 74 |
| landing (repeat) | 360 | 26.904 | 33.752 | 0.288 | 11.597 | 16.672 | 25.000 | 0 |
| map (repeat) | 360 | 3.357 | 3.480 | 0.029 | 3.886 | 16.671 | 25.003 | 0 |

The stage1 window spans main engine cutoff at tick 21,502. The stage2
window spans separation at 65,718, when the active part count falls
from ten to four. Entry and map cover the same switch to Lune at 994,304.
These measurements used touchdown at tick 1,289,236. The [revised recording](README.md#driven-rotation-timing) lands six ticks earlier.

The first pass had 18 intervals over 25 ms, including 12 hitches. The
repeat had 12 and six respectively. The slowest step took 8.699 ms on
tick 1,287,537 as the seventh debris contact started. The largest gap
between displayed frames was 5,498.603 ms during landing. On the repeat,
all landing frames were displayed, but 21 serial landing frames exceeded
budget, with 41.047 ms peak debt and zero at the end. Two exceeded
33.33 ms. At tick 1,289,043 the callback took 29.904 ms elapsed and
9.005 ms thread CPU. At tick 1,289,092 the GPU finished at 12.465 ms
and the serial wait returned at 33.669 ms.

The traces localize the outliers without establishing their cause.
For example, the first launch at tick 160 took 1.816 ms in the callback
and 6.270 ms executing on the GPU, yet reached GPU completion after
1,037.755 ms with no presentation timestamp. The offscreen timings alone
cannot predict the display result. These short fixed-input runs leave
live worker scheduling, long sessions and larger fleets unmeasured.

## Presentation and landing diagnostic

The [delay report](frame_delays.py) checks the archive before reporting
each gap and the first missed deadline of each slow serial frame.
Reproduce the [visible pass](visible.csv.gz) and the
[covered landing](covered.csv.gz) with the same release build.

```sh
python3 -B benchmarks/mission/frames.py target/visible.csv.gz --run "$bin" \
  --case landing --case launch --case ascent --case descent --case map
python3 -B benchmarks/mission/frames.py target/covered.csv.gz --run "$bin" --case landing --cover
for name in frames confirm visible covered; do
  python3 -B benchmarks/mission/frame_delays.py "benchmarks/mission/$name.csv.gz"
done
```

The control opens an opaque window in front of the benchmark after
1.5 seconds and removes it two seconds later. On the reference Mac
above, both runs used the model 307 flight at `8b2e106a` with the
[additional profile fields](../frame/README.md#render-thread-cpu-time),
thermal state 0 and low power mode off. All six serial and paced pairs
matched on the simulation clocks and final KFR bytes.

- **Visible.** All 1,800 drawables were presented. The GPU finished
  at least 6.56 ms before every requested presentation time. The 22
  intervals over 25 ms peaked at 25.004 ms. Landing had a serial
  maximum of 3.599 ms. No serial window missed budget.
- **Covered.** Landing frames 65–177 went undisplayed. The gap to the
  next presentation was 1,933.324 ms. Of the 113 missing frames, 106
  reported occlusion at draw entry. Visibility can change before
  presentation. Only frame 86 missed its requested time. It spent
  41.049 ms acquiring the drawable and 0.328 ms in the GPU queue.
  The other 112 finished on the GPU within one period.

In each of the seven original gaps of at least three frames, the third
frame took longest to reach GPU completion. Subtracting callback,
submission and GPU execution from ready time leaves at least 186.594
to 1,185.289 ms in acquisition and queueing. This is a lower bound
because submission can overlap GPU work. Occlusion can reproduce
missing presentations with the same flight. The older traces lack
visibility, drawable and target clocks, so their exact trigger is unknown.

The 21 serial overruns on the original landing repeat have a different
breakdown. At 16.67 ms, three were in the callback, one in submission,
nine still awaited GPU completion and eight had finished both submission
and GPU work. The longest wait after both finished took 22.648 ms at
tick 1,289,072. These stalls include time off the render thread and
after the GPU has finished. The new completion-handler clock helps
separate handler delivery from a late return to the waiting thread if
they recur. These short windows leave sustained live cadence open.

# Flight shoreline grid reuse on ordinary Metal releases

**Keep the renderer unchanged.** At 250 m/s, reuse lowered p95 offscreen
time by 11.63% in the two-Saturn V crash. At 500 m/s it saved 2.40%,
well short of the 10% target. The slowdown near breakup persists.
At 500 m/s, zero-based frame 32 was the slowest in every process.
The median fell from 37.02 ms in stock to 36.53 ms with reuse. The
candidate's actual peak was 37.39 ms at that frame, slightly above the
stock peak. The replay and publication step alone at frame 32 took
22.73 → 22.74 ms.

The [candidate](../shore-charge/candidate.patch) lets flight reuse an
unchanged Earth grid within a draw, charging it at its original admission.
This preserves the order of displayed work at the four frames where
the [unrestricted CPU study](../shore-grid/README.md) found different
frame packets and visible levels. That study did not compare pixels.
The Metal pilot matched frame packets and PNGs at all four recreated
endpoints. The [earlier observer](../shore-charge/README.md) saw 5,434
such hits at 250 m/s and 2,418 at 500. These counts explain why we tested
both speeds.
We did not instrument or count cache hits in the timed releases.

## Full offscreen frames

Milliseconds are medians of 12 process values per arm. Savings are
medians of paired percentages, positive for faster reuse. Each interval
is a 95% percentile interval from 10,000 whole-pair bootstrap samples.
The last columns split by first arm, six pairs each. Each process contributes
181 measured frames, so nearest-rank p99 is its second slowest frame.
Total is the sum of those 181 frame times, excluding startup and capture I/O.

| Case | Measure | Stock → reuse | Saved % [95%] | Stock first % | Reuse first % |
|---|---|---:|---:|---:|---:|
| 500 | p95 | 22.242 → 21.782 | 2.397 [1.33, 2.90] | 2.74 | 2.31 |
| 500 | p99 | 29.888 → 29.425 | 1.380 [0.81, 2.51] | 2.35 | 1.06 |
| 500 | worst | 37.019 → 36.532 | 1.205 [0.19, 1.37] | 0.64 | 1.20 |
| 500 | total | 3013.990 → 2970.168 | 1.362 [1.22, 1.59] | 1.29 | 1.44 |
| 250 | p95 | 22.222 → 19.703 | 11.625 [10.88, 12.03] | 11.67 | 11.35 |
| 250 | p99 | 23.533 → 21.325 | 9.379 [8.98, 10.03] | 9.51 | 9.38 |
| 250 | worst | 24.272 → 21.683 | 10.757 [9.49, 11.16] | 10.95 | 10.46 |
| 250 | total | 3021.025 → 2886.638 | 4.575 [4.46, 4.71] | 4.56 | 4.58 |
| lune | p95 | 8.378 → 8.377 | -0.004 [-0.62, 0.15] | -0.21 | 0.04 |
| lune | p99 | 8.499 → 8.482 | 0.456 [-1.19, 0.81] | 0.80 | 0.15 |
| lune | worst | 8.593 → 8.526 | 0.403 [-0.82, 1.56] | 0.72 | 0.10 |
| lune | total | 1463.854 → 1463.625 | -0.035 [-0.15, 0.04] | -0.03 | -0.05 |

Actual maxima and strict budget misses across all 2,172 measured frames
per arm per case follow. Each peak gives milliseconds and zero-based frame.

| Case | Stock → reuse peak | >16.67 ms | >33.33 ms |
|---|---:|---:|---:|
| 500 | 37.364 #32 → 37.393 #32 | 818 → 748 | 13 → 12 |
| 250 | 24.528 #169 → 22.407 #0 | 1,087 → 1,052 | 0 → 0 |
| lune | 9.419 #15 → 9.398 #150 | 0 → 0 | 0 → 0 |

At 250, the worst frame moved from 169 in all 12 stock processes to
frame 0 in seven candidate processes and 169 in five. The large tail
improvement leaves nearly half of the frames over 16.67 ms.

## Where time changed

Paired savings in percent, p95 / p99. The replay step includes publication.
The callback contains simulation and rendering preparation. CPU clocks
cover only the calling thread. The spans overlap and cannot be added.

| Span | 500 | 250 | lune |
|---|---:|---:|---:|
| Step wall | 0.05 / -0.29 | 0.28 / -0.21 | -0.00 / -1.91 |
| Step CPU | -1.23 / 4.96 | -0.30 / 1.20 | 0.15 / -3.05 |
| Callback wall | 4.34 / 2.75 | 19.28 / 16.48 | -0.55 / 0.23 |
| Callback CPU | 10.52 / 7.50 | 21.75 / 20.87 | -0.58 / 0.22 |
| Submit wall | -1.55 / 1.43 | 0.07 / -2.98 | 1.95 / 1.19 |
| Submit CPU | -1.61 / 1.44 | 0.08 / -2.79 | 1.72 / 1.16 |
| GPU | -0.06 / 0.36 | 0.02 / 0.20 | -0.01 / 0.17 |

Callback CPU fell most. GPU and step wall p95 barely changed. No
overall p99 point estimate lost over 5%, but the control's step wall
and CPU p99 lost 6.52% and 8.15% with reuse first, on roughly 80–90 µs
durations. Submit wall p99 at 250 was 2.98% slower [−0.96, +4.24]
and submit wall p95 at 500 was 1.55% slower [+0.12, +3.86].
These small samples do not rule out tail regressions.

## Fixed frames

Entries show median milliseconds and paired savings. A star marks a former
saturation failure and U an unchanged journal with zero charged tiles in
the prior observer. The lune flight has no terrain edits.

| Case | Frame | Stock → reuse | Full frame % [95%] | Callback wall % |
|---|---:|---:|---:|---:|
| 500 | 2 U | 19.40 → 19.45 | -0.78 [-1.30, 0.37] | -0.60 |
| 500 | 32 | 37.02 → 36.53 | 1.20 [0.19, 1.37] | 1.15 |
| 500 | 33 | 29.85 → 29.35 | 1.38 [0.81, 2.35] | 2.75 |
| 500 | 37 ★ | 22.99 → 22.42 | 2.44 [1.78, 2.73] | 4.14 |
| 500 | 38 ★ | 22.24 → 21.76 | 2.40 [1.48, 2.90] | 4.36 |
| 500 | 39 ★ | 21.51 → 21.06 | 1.70 [0.30, 2.86] | 3.43 |
| 500 | 40 | 21.22 → 20.49 | 3.30 [3.16, 4.13] | 6.98 |
| 500 | 44 U | 15.88 → 15.88 | -0.13 [-1.15, 0.53] | -0.04 |
| 250 | 0 | 21.66 → 21.60 | 0.13 [-0.24, 1.35] | 0.45 |
| 250 | 2 U | 12.37 → 12.40 | -0.51 [-1.15, 0.94] | 0.51 |
| 250 | 45 | 20.72 → 20.72 | -0.02 [-3.03, 0.69] | 0.33 |
| 250 | 47 U | 15.09 → 15.16 | -0.87 [-1.89, 0.91] | 0.11 |
| 250 | 98 ★ | 20.16 → 19.29 | 4.97 [4.22, 6.00] | 8.85 |
| 250 | 101 | 21.61 → 20.89 | 3.40 [2.60, 4.84] | 5.31 |
| 250 | 102 | 20.57 → 20.22 | 1.89 [1.39, 2.45] | 3.47 |
| 250 | 169 | 24.27 → 21.35 | 11.96 [11.03, 12.95] | 19.57 |
| lune | 0 | 7.95 → 7.95 | -0.75 [-1.47, 1.63] | 1.07 |
| lune | 180 | 8.29 → 8.30 | -0.54 [-1.06, 0.56] | -0.69 |

No fixed-frame paired median exceeded the 5% loss guard on callback
wall or full-frame time. Frame 169 at 250 m/s gained 11.96%, but the
opening frame barely moved. This was one bounded pilot on a single
M3 Max. Neither the 250 result nor the absence of a measured overall
p99 guard failure establishes stable tail behavior. Visible presentation,
interactive pacing and live input remain unmeasured.

## Eligibility and scope

- [Frozen plan](PLAN.md) at `6d9247daf30b6f688768ea2d1430c21e9852de58`,
  [balanced order](order.csv), [input and executable SHA-256](identity.txt).
  The independent ordinary Moon reference was `025d49cc`. Fresh stock
  `359a62d2` and trial `f5bb8487` used Rust 1.101.0, default desktop
  features, release opt 3, ThinLTO, one codegen unit, identical compiler
  commands and one private sequential Cargo target. Neither profile
  generation nor profile use, observer code or custom timers were present.
  The native timeline counters were enabled for both arms.
- Verified the 1,178-file stock export against the retained Moon ledger
  and relevant Git trees through `e85bf475`. Both releases match all
  410 art and catalogue hashes. Only the private trial export changed
  `src/landscape.rs` and `src/terrain/edits.rs`, via the pinned patch.
  Preserved the stock binary before rebuilding. Free space after the
  first build was about 3.1 GiB.
- Checked both original parked recordings byte for byte against
  [500](../shore-grid/strike-500.kmr) and [250](../shore-grid/strike-250.kmr)
  and the [Moon study](../../encounters/profile-lunar/README.md) ledger.
  Stock, trial and independent reference matched on the three timelines.
  Steps include clock, contact and start counts, revision, flight status,
  thrust and parts. Host checks include patch counts and one in flight.
  All three matched KFR and PNG at the endpoint, including PNG replay.
  Also restarted each tape at zero and captured through each starred
  frame as the last frame, comparing every prefix row outside timing
  and the final KFR, PNG and replay across all three builds.
- Both releases reproduced the guided Moon landing (0.35 m/s, 8.5% fuel)
  and matched the recorded ordinary outputs for the paused 8 km/s small
  rendezvous at tick 480 and both angled and vertical 8 km/s Moon impacts
  at ticks 1 and 4 with flashes hidden. Map captures and replays matched
  the independent ordinary executable. These are selected visual and
  replay checks, not complete physical state or penetration traces.
- Rechecked the archived observer streams against the earlier 422 stock
  packets and the recorded 21 bidirectional checks, including manual
  edits, boundary and replacement histories. Ordinary desktop controls
  cannot inject these synthetic histories. They were not rerun here.
  Intermediate images outside the explicit endpoints, interactive camera
  transitions and other hardware remain unverified.
- Dec 29 2026, 10:32:30–10:36:13 UTC within the exclusive 350 s cap.
  Host checks found AC power, no competing builds or thermal warnings,
  94.8% and 93.3% final idle samples and 3.0 → 2.9 GiB free.
  All 72 launches used fresh homes, nominal thermal state, low power off,
  four configured physics workers and offscreen 3456 × 2234 Metal with
  4× MSAA. Each held tick zero for 30 frames then advanced 181 times.
  Frame i reaches tick i+1. No failures or replacements. Each launch
  matched reference nonclock data and endpoint bytes. Only untimed
  controls replayed the final KFR into another PNG. We hashed matching
  transient copies before disposal and retained all timing rows.

## Reproduce from the repository

[Raw evidence](evidence.zip) has SHA-256
`a439dc1186155ddc54ad7fe6ef2596bf72ab7b91efa64b8923bfda2090c5bd6a`.
It contains release manifests and compiler arguments, control and replay
ledgers, host summaries, order log and native timing CSVs. The following
offline checks reproduce the tables without Metal or a build.

```sh
d=benchmarks/frame/shore-time
out=$(mktemp -d)
unzip -q "$d/evidence.zip" -d "$out/raw"
python3 -B "$d/check_archive.py" "$out/raw"
python3 -B "$d/reduce.py" "$out/raw" "$out/result"
for file in process summary pooled maxima; do
  cmp "$out/result/$file.csv" "$d/$file.csv" || exit 1
done
python3 -B benchmarks/frame/shore-charge/reduce.py benchmarks/frame/shore-charge/streams.tar.xz "$out/recheck.csv"
cmp "$out/recheck.csv" benchmarks/frame/shore-charge/frames.csv
```

[Process data](process.csv) give each peak index and total.
[Paired estimates](summary.csv) include intervals and both orders for
every span, threshold and fixed frame, in ms even for step fields named
after the raw ns counters. Count differences are stock minus trial.
[Pooled frames](pooled.csv) give actual maxima and counts and
[peak indices](maxima.csv) give frequencies. Pooled quantiles do not
enter the paired decision.

### Original host procedure

The retained worktree is `/private/tmp/astral-51-shore-time-e85bf475-99b`.
Its `target/time` keeps the build target, both executables, full compile
logs, checks, preflight and postflight, series and two identical reductions.
The commands below document the original one-shot sequence. They require
the retained independent Moon release and inputs at the paths in
[control.py](control.py), APFS, private empty output and a separately
authorized exclusive slot for timing. Never reuse the existing output.
The live preflight and postflight used date, pmset, df, three top samples
and a process check. The preflight log must exist before the driver starts.

```sh
u=/private/tmp/astral-23-profile-lunar-b7be6886-99b/target/lunar
x=target/time
mkdir -p "$x/series"
python3 -Bu "$d/build.py" "$u" "$x" base
df -h .
python3 -Bu "$d/build.py" "$u" "$x" trial
python3 -B "$d/audit.py" "$x" "$u" > "$x/audit.txt"
python3 -Bu "$d/control.py" "$x" "$u" controls > "$x/controls.log" 2>&1
python3 -Bu "$d/reference.py" "$x" "$u" > "$x/ordinary.log" 2>&1
python3 -B "$d/run.py" "$x" "$u" check
# After live clearance and preflight, using the original UTC start
python3 -Bu "$d/run.py" "$x" "$u" reserved 2026-12-29T10:32:30+00:00 > "$x/series/run.log" 2>&1
# After postflight
python3 -B "$d/bundle.py" "$x"
```

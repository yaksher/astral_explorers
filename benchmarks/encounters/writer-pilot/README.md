# Desktop writer pilot

`23-writer-pilot` uses the original [dry-terrain observer](../writer-drift/README.md)
and reducer from `f84d44cf535471c7e205257dc3fd828d93f2856f`. No rebuild,
playable change, different simulation horizon or extra timed process is
part of this pilot. All paths below are relative to the root of
`wt-5ebeb147-cb8`.

## Outcome on 2026-12-31

**Blocked before reservation. Zero of 34 processes launched.** The first
two read-only checks starting at 20:03:42 and 20:08:49 UTC found at
most 0 and 22.136 seconds of continuous quiet respectively. The third
reached 31.691 seconds clear of build activity, heavy processes and
material indexing. At 20:13:44 UTC the four idle samples were **79.83,
82.36, 79.98 and 82.90%**. All four missed the 85% minimum. The 14
logical CPUs were active, AC power mode was normal, no thermal or
performance warning was recorded and 18,386,190,336 bytes were free.
The coordinator released the hold. No lock was requested. There is
no execution preflight or postflight, grant, launch, replacement or
partial series. Keep the original order and pin for a separately
approved future attempt.

The untimed controls do establish how far the **simulation** progressed.
Each case returned early once. Subtracting the initial epoch removes
the parked setup step. Following the frozen reducer, round nominal and
actual advances independently to nanoseconds before subtracting.

| Case | Calls | Zero-based short tick | Nominal (ms) | Simulated (ms) | Shortfall (ms) | Stop requests | Feedback IDs |
|---|---:|---:|---:|---:|---:|---:|---:|
| Parked 500 m/s | 181 | 20 | 3016.666667 | 3005.377044 | 11.289623 | 52 | 581 |
| Parked 250 m/s | 181 | 40 | 3016.666667 | 3009.904035 | 6.762632 | 34 | 612 |
| Fly | 1200 | 632 | 20000.000000 | 19994.958610 | 5.041390 | 78 | 817 |

The four desktop variants per case matched step by step, including
every event ID, originating step and time. These were four-worker
natural, four-worker observed, four-worker observed with an inert
`ResumeNode` sent and received before every step, and one-worker
natural. The input control exercised all 1,562 dispatches. Only a timed publication
can establish which stop requests actually reset the deadline. Writer
wall drift, long gaps, recovery, solve and handoff costs, repeat and
coalescing rates, event and input ages and observer overhead all remain
unmeasured. The [reproduction record](result.txt) includes the hashes of
the four raw host logs. Retain `dist/23-writer-pilot/` and the complete
original `dist/23-writer-drift/` in this worktree.

## Inputs and clearance

The [control manifest](controls.sha256) covers the pin manifest,
the exact 34-process order and all 44 CSVs from the twelve untimed
control launches. The pilot verifies all files, the arm64 executable
and its code signature, the original Python tools and the byte
content of the freshly printed order. The executable SHA-256 is
`0529ff72be7c91bd4a23a6167c31572b1b8e5650d4da3abc1b389bcac2b71c43`.
The release source is `525f8ccf`, model 457. The comparison uses the
ordinary parked 500 and 250 cases and the fly control, with no retry
to make up shortened simulation steps.

```sh
r=benchmarks/encounters/writer-pilot
d=dist/23-writer-pilot
python3 -B -m unittest discover -s "$r"
python3 -B -m unittest discover -s benchmarks/encounters/writer-drift
sh "$r/reserve.sh" verify
python3 -B "$r/screening.py" "$d" dist/23-writer-drift/final | cmp - "$r/result.txt"
```

Both suites passed normally and with `-OB` (seven pilot tests and six
observer tests). The original synthetic two-step case exercised the
additional handoff and feedback audit. Both Python modes reproduced
the same record. The live collection wrapper has not run.

The original fly replay differed from the desktop for the 120 ticks
before pitch input. The pilot retains both hashes and the 120 individual
witnesses. In every case byte 1679 changed from 0 to 128 when neutral
yaw became negative zero. Applying neutral steering to a copy reproduced
the complete desktop bytes. The event, contact and simulated time fields
agreed, as did both complete marker files from tick 120 onward. Both
parked cases matched throughout.

## Future host checks and single reservation

Only request the nonblocking shared lock after prior work releases it
and the Mac is quiet. The read-only `readiness` mode samples the queue
and host every three seconds for up to 150 seconds. It looks for 30
consecutive seconds without a lock holder or competing work, then
performs the same host screen used before and after collection.
An unsuccessful readiness check has no reservation or launches.

Run `sh "$r/reserve.sh" readiness` only when cleared for a new attempt.
Run `sh "$r/reserve.sh" reserve` only after readiness succeeds and the
coordinator allows a reservation. Report the UTC deadline while locked. Require an
explicit fresh GO from the coordinator before typing `GO` within 120
seconds. Any other response or timeout releases without starting. The
host checks require AC power, normal power mode, no thermal or performance
warning, at least 1,152 MiB free and four successive one-second CPU idle
samples at or above 85% after discarding the startup reading. Reject
compiler or benchmark activity, aggregate Spotlight activity of at least
10% of one logical CPU, active Cargo above the same threshold, or another
process using at least 85% of a CPU. Keep executable names and CPU shares,
excluding arguments. These endpoint checks cannot exclude intermittent
load between readings.

The wrapper enforces an absolute 360-second limit around the frozen
collection, including its pin recheck. The inner runner limits each
process to 60 seconds and uses private home, XDG and scratch paths.
All launches use the frozen order and four physics workers. Keep the
entire raw directory, including incomplete or failed runs. A failed gate,
identity mismatch or missing launch invalidates the screen. Never
replace or trim a launch. Notify the coordinator on every release.

## Replay after a future capture

From this checkout after a complete capture, reduce outside the quiet
window. Require identical reports in two fresh output directories.

```sh
f=benchmarks/encounters/writer-drift
c=dist/23-writer-drift/final
python3 -B "$f/series.py" report "$c" "$d/raw" "$d/report"
python3 -OB "$f/series.py" report "$c" "$d/raw" "$d/repeat"
diff -qr "$d/report" "$d/repeat"
python3 -B "$r/ledger.py" "$d/report" "$d/raw" "$c" "$d/ledger"
python3 -OB "$r/ledger.py" "$d/repeat" "$d/raw" "$c" "$d/ledger-repeat"
diff -qr "$d/ledger" "$d/ledger-repeat"
```

Keep [the original definitions](../writer-drift/README.md#reading-the-evidence)
for gaps, epochs, deadline resets, event ages and input probes. The
reader uses real desktop refresh and effects bookkeeping without drawing.
The pilot cannot establish visible frame rate or player input latency.

The [supplementary audit](ledger.py) reads these outputs without changing
the sample. It checks every recorded feedback ID, time string and reader
slot against the unmodified controls and reduction. It also checks whether
each seen cue arrived at the first read that reached its step. The delivery
ledger reconciles final reader drift in integer nanoseconds as the sum of
resume latency, next-deadline shift, residual publication lateness after
that shift, final delivery age and shortened simulated time. The age can
be slightly negative if the acquire wins the race with the producer's
timestamp *after* the swap. The ledger also sums the writer's tick,
publication and exchange durations across the launch. These are useful
for locating costs but are already inside the elapsed time. Do not add
them to drift. Tail components use the clipped, disjoint intervals from
the original reducer and include the startup gap if it exceeded 33.33 ms.

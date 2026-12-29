# Saturn V practice and contact on excavated ground

`23-strike-integrate` compares the two parked Saturn V stacks, the single
flying control and the separate high-speed cases at 60 Hz. The baseline
is `745014cf` (451/452). The [combined source and measurement procedure](combined/)
use `25136534` (453/454). The third release keeps the crater-wall response
and every other combined change except the two dry lunar spin commits.

## Release verdict

The two primary Saturn V cases changed by less than 1% at p95.
**Tick 32 at 500 m/s still exceeded 16.67 ms in every run.** The
crater-wall rule improved the measured normal lunar impact. Guarded
clearance reduced the oblique and ridge burst peaks by 29.02% and
18.19% against the same wall response with clearance disabled.
The oblique impact still ran long.

These results support a **targeted lunar improvement**. Neither
Saturn case meets the [10% speed target](../../../design/validation.md#when-to-adopt-a-faster-path).
The mixed tank near miss exceeded the 5% p99 regression threshold.
The final isolated check puts the sustained p99 difference below 1%
on both comparisons, with residual uncertainty at tick 1 and a launch
order effect on the first repeat. No timing series was discarded.
The retry, terrain normal and thermal trials remain offline.

### Method

On Dec 29, 2026, a 14-core Apple M3 Max (Mac15,11, arm64, macOS 27.2.1
26B131) ran frozen headless release builds with Rust 1.101.0. The
[six executables and exported sources](combined/identity.csv) had
separate clean targets and matching preflight and postflight hashes.
We deferred the start until the last diagnostic stopped. Live samples
showed 85.99% and 93.93% idle at load 2.25 / 3.20 / 3.30. Exclusive
measurement ran from 07:02:45 to 07:06:54 UTC with no other observed
project job, no core pinning and ordinary host activity. Postflight was
86.98% and 92.30% idle. Both subsequent tank windows also passed live
preflight. These are process measurements from one host.

Four physics workers served every timed process. After 12 unscored
processes we ran 60 matched blocks of 12 fresh processes. Each
workload had ten of each of the six release orders, randomly arranged.
The smaller scenes ran together in a fixed sequence in each process.
At 1, 2, 4 and 5 workers, all 1,562 Saturn and fly calls and 71 smaller
calls per release matched their own state and work references. The
clocked runs matched all nonclock controls. Wall and final agreed on
every recorded field. Base differed in state and work only on normal
lunar calls 1–3. That strike kept the published times, hit counts,
debris and status but reached edit 5 instead of 4 on call 2. We compare
costs on those distinct histories separately from the unchanged-history
wall comparison.

The [recorded clocks and controls](combined/raw.zip) reproduce the
[whole-run results](combined/summary.csv), [blocks](combined/blocks.csv),
[pooled calls](combined/pooled.csv), [fixed ticks](combined/fixed.csv)
and [paired effects](combined/effects.csv) for all 19 scenes.
Times below are medians across processes in ms, except for the single
largest observation and its zero-based tick. Stalls count calls strictly
above 16.67 / 33.33 ms over all 60 scored processes. Each arm contributed
10,860 calls per parked workload and 72,000 for fly. Short cases have
only 180–300 calls, so their per-process p95 and p99 both equal the
burst peak. These are repeated fixed scenes, with no claim of tail
coverage over arbitrary velocities or terrain.

| Case | Release | Total | p95 | p99 | Peak | Maximum @ tick | Stalls |
|---|---|---:|---:|---:|---:|---:|---:|
| 500 | base | 445.950 | 6.781 | 15.277 | 22.861 | 23.974 @ 32 | 60 / 0 |
| 500 | wall | 443.886 | 6.749 | 15.231 | 22.833 | 24.433 @ 32 | 60 / 0 |
| 500 | final | 443.596 | 6.738 | 15.160 | 22.777 | 23.459 @ 32 | 60 / 0 |
| 250 | base | 239.013 | 3.408 | 6.855 | 7.638 | 8.706 @ 0 | 0 / 0 |
| 250 | wall | 237.849 | 3.401 | 6.889 | 7.642 | 7.970 @ 0 | 0 / 0 |
| 250 | final | 238.305 | 3.408 | 6.863 | 7.627 | 8.009 @ 0 | 0 / 0 |
| Fly | base | 429.848 | 1.281 | 2.125 | 9.691 | 10.343 @ 760 | 0 / 0 |
| Fly | wall | 427.783 | 1.274 | 2.114 | 9.697 | 11.001 @ 633 | 0 / 0 |
| Fly | final | 428.320 | 1.276 | 2.128 | 9.680 | 10.065 @ 760 | 0 / 0 |
| Normal | base | 12.689 | 4.961 | 4.961 | 4.961 | 5.158 @ 1 | 0 / 0 |
| Normal | wall | 12.090 | 4.944 | 4.944 | 4.944 | 5.145 @ 1 | 0 / 0 |
| Normal | final | 12.310 | 5.025 | 5.025 | 5.025 | 5.279 @ 1 | 0 / 0 |
| Oblique | base | 150.425 | 58.470 | 58.470 | 58.470 | 60.689 @ 3 | 180 / 180 |
| Oblique | wall | 149.990 | 58.178 | 58.178 | 58.178 | 60.219 @ 3 | 180 / 180 |
| Oblique | final | 99.151 | 41.286 | 41.286 | 41.286 | 42.564 @ 1 | 180 / 60 |
| Ridge | base | 44.881 | 19.400 | 19.400 | 19.400 | 20.117 @ 3 | 120 / 0 |
| Ridge | wall | 44.724 | 19.376 | 19.376 | 19.376 | 20.056 @ 3 | 120 / 0 |
| Ridge | final | 35.711 | 15.866 | 15.866 | 15.866 | 16.497 @ 2 | 0 / 0 |

### Paired effects

Positive means faster. Each cell gives median percent saved within
blocks and its 95% interval from 10,000 bootstrap draws of whole
blocks. Order splits show p95 savings with reference first / final
first, 30 each. The same final process serves both comparisons.

| Case | Reference | Total saved | p95 saved | p99 saved | p95 by order |
|---|---|---:|---:|---:|---:|
| 500 | base | 0.55 [0.41, 0.80] | 0.48 [0.21, 0.92] | 0.64 [0.21, 0.99] | 0.35 / 0.53 |
| 500 | wall | 0.07 [-0.16, 0.24] | -0.21 [-0.64, 0.39] | 0.29 [0.01, 0.80] | -0.48 / 0.22 |
| 250 | base | 0.49 [0.18, 0.64] | -0.29 [-0.93, 0.58] | -0.01 [-0.46, 0.43] | 0.17 / -0.45 |
| 250 | wall | -0.12 [-0.31, 0.17] | -0.49 [-1.26, 0.16] | 0.29 [-0.50, 0.80] | -0.63 / -0.33 |
| Fly | base | 0.48 [0.21, 0.74] | 0.22 [-0.13, 0.77] | 0.02 [-0.98, 0.95] | 0.10 / 0.29 |
| Fly | wall | -0.08 [-0.35, 0.16] | -0.07 [-0.58, 0.12] | -0.35 [-1.04, 0.49] | 0.06 / -0.61 |
| Oblique | base | 34.08 [33.92, 34.25] | 29.42 [29.18, 29.65] | 29.42 [29.18, 29.65] | 29.15 / 29.63 |
| Oblique | wall | 33.99 [33.86, 34.15] | 29.02 [28.87, 29.12] | 29.02 [28.87, 29.12] | 29.02 / 29.02 |
| Ridge | base | 20.37 [20.20, 20.70] | 18.27 [18.12, 18.39] | 18.27 [18.12, 18.39] | 18.19 / 18.55 |
| Ridge | wall | 20.21 [19.96, 20.31] | 18.19 [18.05, 18.37] | 18.19 [18.05, 18.37] | 18.16 / 18.23 |
| Normal | base | 3.10 [2.69, 3.49] | -1.10 [-1.87, -0.69] | -1.10 [-1.87, -0.69] | -1.46 / -1.00 |
| Normal | wall | -1.83 [-2.41, -1.34] | -1.54 [-2.32, -0.97] | -1.54 [-2.32, -0.97] | -1.40 / -2.35 |

At 500 m/s the two median ticks 32 / 33 were 22.861 / 15.277 ms for
base, 22.833 / 15.231 for wall and 22.777 / 15.160 for final. Tick 33
never exceeded 16.67 ms. At 250 the actual worst was always tick 0.
Ticks 45 / 101 / 102 took 6.855 / 3.868 / 3.579 ms for base,
6.889 / 3.832 / 3.544 for wall and 6.863 / 3.825 / 3.552 for final.
Fly tick 760 took 9.691 / 9.686 / 9.676 ms for base / wall / final.
It peaked there 58 / 51 / 54 times. The other peaks were tick 633.

For the lunar bursts the shift in the worst tick matters. The final
ridge peak moved from 3 to 2, and the oblique peak from 3 to 1.
All three late oblique calls remained above 16.67 ms per run. Only one
still exceeded 33.33 ms. On normal terrain total cost fell against
base with a changed response, but rose 1.83% against wall with
unchanged physics. The [earlier isolated study](spin/#guarded-confirmation)
measured `da99c757` on 451/452 without the wall response or distant
guard. Its oblique and ridge peak gains of 29.28% and 17.79% are
separate estimates.

### Where the large-stack stalls remain

A separate [phase capture](combined/profile.zip) on `25136534` matched
all nine same-source traces against unmodified references. The
[summary](combined/phases.csv) uses medians of three instrumented
opt-level 1 observations per tick, four workers, outside the release
window. These observations include tracing overhead and ordinary host
activity. See [counter definitions](loads/#reading-the-counters).

* At 500, rows 32 / 33 took 177 / 147 attempts with 97 / 78 floor
  rejections and 203 / 153 parallel scopes. Summed phase time on the
  last-finishing workers was 12.977 / 8.738 ms, including 6.938 / 4.994
  ms on floor rejections. Motion accounted for 6.893 / 5.019 ms with
  3.670 / 3.205 ms of nested terrain work. Motion, rejected work and
  terrain overlap. Another scheduler cannot eliminate these repeated
  advances by removing join overhead alone.
* At 250, row 45 took 57 attempts and zero floor rejections. Rows
  101 / 102 took 44 / 40 attempts, with 22 / 21 floor rejections.
  Fly 760 had 108 attempts, zero floor rejections and zero parallel
  scopes. The [retry experiments](retry/) and
  [fragment temperature trial](loads/) remain outside production.

### Tank near miss

The five-call `tank-clear` burst was the only mixed case with a paired
p99 regression above 5% against either reference. Two [empty tanks](../../../src/intercraft/fast_pair.rs)
pass 5 mm clear at 8 km/s, starting from the [Earth-orbit test](../../../src/rendezvous.rs).
All five requests advanced normally with zero hits through 83.333 ms.
This encounter cannot enter the lunar clearance branch. These timings
show a cost difference between releases without isolating its cause.

In the mixed run it followed seven other small-craft scenes. All
180 process peaks occurred at tick 1. The median p95 and p99 were
6.625, 6.750 and 8.125 µs for base, wall and final. The pooled p99s
were 6.792, 8.250 and 9.250 µs. Paired peak savings were **−21.92%**
[−24.84, −6.07] against base and **−7.08%** [−20.86, −2.81] against
wall. The two order splits were −23.54 / −17.85 and −19.15 / −3.34%.
There were no stalls.

We ran two independent follow-ups in fresh processes using the same
four-worker releases. Each discarded the first five scene repeats from
the warm estimates. The [first run](combined/tank-clear/summary.csv)
on Dec 29 at 07:14:00–01 UTC had preflight samples at 87.5% and
92.73% idle. In 30 triples the initial five-call peak medians were
19.563 / 21.146 / 21.584 µs. In the next four repeats they were
6.938 / 8.042 / 7.188 µs. Warm estimates used 70 repeats per process,
10,500 calls per arm. Its process p99 is only the fourth highest call.
The [order split](combined/tank-clear/effects.csv) was pronounced
against base. Warm all-call peaks rose by 7.44% [1.28, 14.16] against
base and 0.32% [−4.60, 8.03] against wall. The median warm tick 1
peaks were 6.605 / 6.500 / 6.750 µs.

The [final confirmation](combined/tank-long/summary.csv) used a new
seed and 60 triples on Dec 29 at 07:17:00–05 UTC. Preflight was
82.47% and 89.67% idle. We fixed 400 warm repeats per process before
collection, 120,000 warm calls per arm. Initial peak medians were
21.542 / 22.229 / 21.917 µs. Repeats 1–4 gave 8.458 / 9.750 / 8.625 µs.
No releases were rebuilt. The first study, short follow-up and long
confirmation remain independent.

| Retained repeats × blocks | Warm metric | Base / wall / final (µs) | Saved vs base (%) | Saved vs wall (%) |
|---|---|---:|---:|---:|
| 70 × 30 | p95 | 4.458 / 4.459 / 4.480 | −0.95 [−2.39, 0.00] | −0.01 [−1.89, 0.47] |
| 70 × 30 | p99 | 5.604 / 5.729 / 5.750 | −1.62 [−11.83, 0.36] | 0.02 [−2.77, 4.41] |
| 400 × 60 | p95 | 5.438 / 5.458 / 5.458 | −0.76 [−0.77, 0.00] | 0.00 [−0.76, 0.00] |
| 400 × 60 | p99 | 5.542 / 5.583 / 5.584 | −0.75 [−0.76, −0.37] | 0.00 [−0.75, 0.68] |

For 70 repeats, warm p99 savings by order were −16.07 / −0.70% against
base and 1.49 / −2.17% against wall. For 400 repeats, [those
splits](combined/tank-long/effects.csv) narrowed to −0.77 / −0.74%
and −0.38 / 0.00%. A small sustained difference of 0.042 µs remains
between the base and final process medians. The longer run's pooled
p99 was 5.875 µs in all three arms. Its median process peaks at tick 1
were 9.084 / 8.729 / 8.938 µs. The actual warm maxima were 33.334 /
25.166 / 29.500 **µs**, all at tick 1. Neither follow-up stalled even
during startup. The wide intervals on individual peaks and the original
mixed regression still matter. Sustained p99 shows little dependence
on order in this final run. It cannot explain the mixed-case cost.

Process startup remains order-sensitive. Initial p99 savings with
reference first / final first were −22.27 / +2.48% against base and
−10.67 / +7.13% against wall in the short follow-up. In the longer one
they were −12.24 / +5.38% and −6.19 / +8.11%. Restricting that longer
warm sample to **tick 1 alone**, median process p99 was 6.313 / 6.708 /
6.480 µs. Savings against base were −3.17% [−7.55, 2.62] with order
split −4.77 / +1.42%, and against wall +1.75% [−3.80, 7.54] with split
+1.68 / +1.75%. This per-tick comparison cannot exclude a regression
above 5% against base.

## Contact with edited lunar terrain

The wall response acts on torn shells crossing an existing crater wall.
The full solve checks the actual prior pose on the same terrain, keeps
the lateral and separating vetoes and uses the previous shape. The spin
shortcut cannot bypass that test on edited terrain. The crater profile,
90 ms display policy and orbital propagation remain unchanged. A delayed
rendered terrain update does not bound contact against the actual surface.

At 8 km/s vertically, the first free-contact upper endpoint was
0.992842133 ms and response began at 0.992842117 ms. The first publication
stopped at 4.531606142 ms. The [independent 1,077-site grid](audit/trials.md)
put the deepest nominal radial witness at **210.996 → 20.450 mm**. The
measurements below are local rim checks on the new path. Positive gaps
mean separation. Multiple solver attempts produce just one recorded edit
per accepted response.

| Shell | Internal arrival → response | Epoch (ms) | Prior gap (mm) | Arrival gap (mm) | Patch gap (mm) | Edit |
|---|---:|---:|---:|---:|---:|---:|
| Aft | 911 → 912 | 5.804240 | 9.710 | −0.977 | 7.246 | 916 |
| Fore | 996 → 997 | 6.260320 | 7.202 | −20.453 | 188.699 | 1002 |
| Returning aft | 3312 → 3313 | 35.831459 | 6.216 | −2.117 | 5.018 | 3317 |

The fore shell moved 20.453 mm and both radii shrank 34.141 mm. At 997
the outgoing grid minimum was +78.759 mm before the new cut. The
[solver budget](bed/budget.csv) assigns 664.929 MJ of compression to
the damage rule and 698.691 MJ of contact work. The [rigid kinetic
loss](bed/response.csv) was 695.767 MJ. The aft shells kept their
dimensions. The return after 35 ms is a new strike, later than the
34.326175 ms deadline of the first contact.

Only the normal case and five additional starts changed motion in the
18-case set. The shifted normal peaks for gaps 7.8, 8.2 and 8.9 m
fell to 24.959, 10.882 and 10.724 mm. The pre-cut trough and steep
strike fell to 20.405 and 7.895 mm. In the separate [mirror checks](bed/mirror.csv),
the two reflected oblique paths were unchanged. At ±20 m/s lateral speed,
the new radial samples were 15.816 and 16.088 mm. The clearance and
low-speed cases retained their previous results.

The nominal **oblique** entry still reaches **130.473 mm** against
the solver patch and **129.408 mm** on the independent radial grid.
At 2.244383267 ms the second crater raised a site by 270.150 mm under
an intact capsule without moving it. The patch peak followed 3.213 µs
later. The 5.7 m shifted oblique radial peak is 160.478 mm. The new
wall rule leaves all of these cases unchanged. See the [same-epoch edit
and motion breakdown](bed/).

### Spin clearance controls

A separate diagnostic recomputed skipped motion against the full
solver. At each of 1, 2, 4 and 5 workers, all 49,449 guarded sweeps and
49,453 empty responses passed the shadow checks. The two modes matched
all 71,806 lunar pose rows and five wall rows, in order on one worker
and as sorted multisets on multiple workers. This includes speculative
attempts. At all four worker counts the wall-only and final libraries
also produced identical bytes for 147 full Run checkpoints, including
the 120-call landing. Reload before each advance matched uninterrupted
execution. These checks test the [clearance assumptions](spin/proof.md)
and fallback on these inputs. A finite rim grid alone cannot establish
clearance for every orientation.

### Which limits are established

* The [ground comparison](audit/prior.csv) matched all 408 input hashes
  across eight nominal and ten shifted or additional starts. The 186
  ordinary publications preserved the time reached, interruptions, work
  limit flags, total mass and debris count against stock. The combined
  observer reproduced the [16 incoming wall witnesses](bed/proofs.csv)
  and four mirrored controls. Disabling the wall responses in the
  diagnostic restored the nominal normal and oblique stock checkpoints.
* Across the twelve lunar impact inputs the smallest sampled radial
  gaps around one and two 1/60 s deadlines were 1.022 and 0.290 m.
  The [interval analysis](audit/trials.md#how-much-is-covered) depends
  on motion-rate and slope assumptions between measurements. The 8.2 m
  aft check needs the separate two-endpoint construction for its
  conditional 5 mm bound. The general check leaves 25,367 nominal
  intervals inconclusive and 333 landing advances without motion data.
  Slow contact limits stay in force. The samples do not establish
  continuous clearance at every slow deadline or a universal 300 mm peak.
* The independent [pair control](audit/controls.py) matched all 56
  ordered body, event, path and step files across 14 small-craft
  encounters. All 32 geometric witnesses passed. The [earlier
  conditional bounds](../high-speed/checks/deadline/) apply only to
  the twelve matching positive paths at the specified free-touch
  endpoint plus two ticks. The playable encounter still reaches
  159.901 mm. Opposed craft closing at 16 km/s reach 171.854 mm,
  above the 100 mm preference, including the second release between
  publications. The two misses remain clear. No external-pair result
  certifies continuous terrain recovery.

## Practice, replay and time warp

**Scenarios → Saturn V impact** starts both vehicles paused with a one
metre nose gap. The parked vehicle has already settled for 1/60 s.
Use **7** or **Step 1 Tick** to request one writer step, **8** to
toggle flashes while paused and **P** to resume. A contact stop can
shorten the actual interval. Scenario Restart returns to the paused
origin. After loading a manual save it returns to the loaded instant.
See the [controls and reference setup](scene/).

The [scene comparison](scene/verify.py) used the benchmark's parked
setup, time step and full-state digest. The initial frame plus all
181 requests at each speed gave the same 364 rows for 1, 2, 4 and 5
physics workers. Neutral flight, save recovery and replay matched the
reference. Benchmark row *i* is player step or capture `--tick` *i + 1*.
[Hit counts and other recorded fields](combined/scenes.csv) use the published epoch. Hits are cumulative.

| Speed (m/s) | Player step | Actual epoch (s) | Hits | Debris | Pilot parts lost | Edit revision |
|---:|---:|---:|---:|---:|---:|---:|
| 500 | 1 | 0.03333333333333333 | 196 | 10 | 17 | 3 |
| 500 | 21 | 0.35034975371799548 | 1022 | 16 | 17 | 7 |
| 500 | 22 | 0.36701642038466215 | 1057 | 17 | 20 | 7 |
| 500 | 33 | 0.55034975371799566 | 1471 | 27 | 20 | 30 |
| 500 | 34 | 0.56701642038466238 | 1520 | 27 | 20 | 42 |
| 500 | 181 | 3.017016420385 | 1594 | 29 | 20 | 454 |
| 250 | 1 | 0.03333333333333333 | 154 | 10 | 18 | 1 |
| 250 | 40 | 0.67652014103076130 | 271 | 10 | 18 | 4 |
| 250 | 41 | 0.69318680769742802 | 279 | 11 | 19 | 5 |
| 250 | 46 | 0.77652014103076161 | 334 | 18 | 19 | 15 |
| 250 | 102 | 1.70985347436409318 | 435 | 25 | 19 | 191 |
| 250 | 103 | 1.72652014103075979 | 435 | 25 | 19 | 202 |
| 250 | 181 | 3.026520141031 | 466 | 25 | 19 | 875 |

The [desktop regression](../../../tracker/32.md#two-parked-saturn-v-scenarios-on-the-paused-writer)
uses a live physics worker and simulated mouse and key inputs. At
both speeds pause holds
through idle frames and camera changes. Crash, single step again, save,
reload, resume at the worker's actual count and the separate practice
slots passed. Matching suspend controls produced identical checkpoint
bytes after every request. A separate diagnostic isolates negative zero
yaw when the uninterrupted reference had never suspended before losing
control. It preserves the original comparison at the first crash.

The [recording checks](../../../tracker/33.md#strike-practice-models)
use origin 12 for Rendezvous at 8 km/s and 13/14 for the two parked
speeds. The ninth rate is index 8. Warp to Node can now ask for 1M×.
This changes replay semantics. Both the stock and imported model IDs
advanced sequentially. KMR v18, KSS v51 and the LAN protocol retain
the same layouts. Checksummed 451/452 recordings and older snapshots
are rejected. All six tapes have unchanged command bodies and
valid new checksums. Eighty replay schedules and 128 pre-event restores
matched, including the complete contact log and lunar touchdown at
tick 123469 with 0.349581 m/s vertical speed.

### Regression results

* The optimized headless suite passed 1,279 library tests and three
  integration tests with 112 library tests ignored by default. The
  desktop test profile at opt-level 1 passed 1,279 library and 839
  desktop tests, with 112 and 56 ignored. Both ran serially. No failures.
  These counts overlap. They exclude the optional commands below.
* All 11 optimized `million_` checks passed with ignored tests enabled.
  Fractional node stops survived restore. Remote pair contact preempted
  the node at 31.999913863 and 34.429666310 s, matching the respective
  references. Vesta proximity reduced warp to 1× by 173.333759701 s.
  Two synthetic imported-catalogue tests, four loopback server tests and
  the clock-brake test also passed. Separate desktop loopback checks
  rejected solo steps on LAN and verified park, leave and rejoin.
  Loopback does not test remote networks. Seven existing scenario
  choices still launched and restarted at both UI scales. The guided
  Moon launch kept its autopilot and recording under single-step.
* Six separate offscreen MoltenVK tests checked the 1M× clock in
  pilot, map and station views at scales 70 and 120. The native Metal
  checks covered the picker and 30 scenario frames, including the
  [short 500 m/s step](combined/frames/500-21.png) and the
  [250 m/s inspection at row 45](combined/frames/250-46-hidden.png).
  A request to hide flashes without pausing was rejected. At the first
  impact step of each Saturn scene and Rendezvous step 480 the same
  paused writer produced a different image with flashes hidden. Turning
  them back on restored byte-identical recorded frames and Metal PNGs.
  See the [capture hashes](combined/frames/hashes.txt), [live replays](combined/frames/live.txt) and
  [commands](combined/#practice-and-recording-regression-commands).
  These tests exercise offscreen rendering and live writer input.
  Packaging and interactive presentation remain separate checks.

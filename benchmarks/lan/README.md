# Multiplayer latency tests

Run from the project root with local TCP and UDP sockets available.

```sh
RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib lan::guest::latency -- --ignored --nocapture --test-threads=1
```

The test relay forwards both TCP streams and optional guest datagrams over
loopback. It moves bytes from the preceding poll at the first 60 Hz boundary
on or after their due time. A 20, 80, 180 or 500 ms one-way delay therefore
takes 2, 5, 11 or 30 polls. In the jitter workload a deterministic sequence
adds −12 to +12 ms and an extra 100 ms once every 101 polls per TCP direction.
TCP keeps its byte order. UDP drops every fifth datagram, duplicates every
third surviving candidate by packet number and holds packets numbered 2 mod 7
for nine extra polls. TCP connection setup and connection loss are local.
The relay models transit delays and blocked delivery. Only the capacity
workload limits bandwidth. TCP congestion control on a long path, path MTU
and real Internet routing remain untested.

The join sample sends SAS at the first verified view. Each `JOIN` row gives
the one-way delay, last rejected sequence and authoritative sequence.

The matrix uses a player host and one or three guests flying three-part
craft in orbit. The four-player jitter case also enables direct hints.
After 240 warmup polls including an SAS toggle, every guest changes the stick
at 15 Hz and alternates throttle at 1 Hz for 360 polls. Set
`ASTRAL_LAN_TICKS` to lengthen the measured interval. Choose
`ASTRAL_LAN_CRAFT=small` (the default), `trainer` (21-part docking trainer)
or `lunar` (19-part lunar stack). `ASTRAL_LAN_PERIOD` sets the interval
between stick samples in polls, from 1 for 60 Hz to 4 for the default
15 Hz or higher values for slower updates. After 120 quiet polls
the host stops and each guest must drain to exactly the host's event cursor
and serialized checkpoint. Each `LAN` row contains these fields in order.

```text
LAN,players,ms,jitter,join_polls,end_crc,up,down,udp,backwards,behind,lag95,max_m,comparisons,repairs,host_n,host_steps,host_cpu,host_p50,host_p95,host_p99,guest_n,guest_steps,guest_cpu,guest_p50,guest_p95,guest_p99
```

- Byte counts cover the measured interval on the first guest's two TCP
  streams and incoming UDP before impairment, excluding network headers.
- Backwards counts guest polls where the visible prediction tick decreased.
  A drop of five ticks counts once. Changes at the same tick do not count.
  Behind sums tick deficits against each guest's estimated present. Lag is
  the 95th percentile poll count until a guest sees its own sequence or a
  later one. A later sample may supersede an earlier input. This measure
  includes inputs that first appear during the quiet tail. The test fails
  if any sequences remain outstanding.
- Position error is the largest distance in metres between a forecast
  and a committed ship position. Each guest samples the first view at a
  new high tick ahead of the host. A comparison counts one guest view
  across all ships when a host poll reaches that exact tick and simulation
  times agree within 1 ns. It omits lagging views, revisions at the same
  tick and ticks skipped between host polls. The 120 quiet polls after
  input stops also resolve forecasts from the measured interval. Earlier
  runs through 7899c551 omitted those outstanding forecasts.
  Repairs count all guest checkpoint requests from connection through
  the final drain, including retries. Earlier archived runs counted
  transitions into recovery during the sample.
- Host and pooled guest columns report poll count, total Session advances
  including discarded work, mean thread CPU ns per poll and the nearest-rank
  p50/p95/p99 elapsed ns. Timers include the game network poll, verification,
  correction and prediction. They exclude the relay, test observations,
  input generation, rendering and sleeping. The game still enforces replay
  budgets with the real clock, so host load affects results.

Each matrix flight also prints a matching row for checking the decisions
and the accuracy of the guest's estimate during a stall.

```text
HEALTH,players,ms,jitter,sent,accepted,rejected,max_view_age,max_verified_age
```

Sent counts the sampled stick and throttle orders. Each must either
commit on the host or receive an explicit rejection before the flight
ends. Both ages are maximum deficits in control ticks against the actual
committed host tick during the sample. The view can predict ahead, in
which case its age is zero. A partial replay or download keeps aging
the last displayed and verified ticks until replacements are ready.

## Asymmetric routes

`cargo test --frozen --no-default-features --lib t10_asymmetric_links -- --ignored --nocapture --test-threads=1`
starts two guest ships at half throttle. The first guest has 500 ms
upstream and 20 ms downstream. The second has the opposite delays. Both
use the TCP relay. After a second of continuous steering, the routes
reverse and both pilots cut thrust. The relay preserves the delivery
times and order of bytes already in flight.

The `ASYMMETRIC` row gives the jitter flag, polls from sending cutoff
to zero throttle on the host for each guest in the order above, then
the worst displayed and verified ages in ticks. The test checks that
thrust stays off, all 724 measured commands commit, neither guest asks
for repair and both finish with the host's event cursor and bytes.

### When the slowest route improves

`cargo test --frozen --no-default-features --lib t10_shared_delay_recovers -- --ignored --nocapture --test-threads=1`
starts two guests at 20 and 500 ms each way. The faster guest starts a
burn before the other path recovers to 20 ms. The TCP relay preserves
bytes already in flight. One guest toggles SAS while the other steers.
After a quiet second both pilots release their controls. Neither pilot's
input clock may go backward. The host must regain at least 20 ticks over
540 polls and commit both final orders within 12 polls. The test checks
the final throttle, sticks, journal cursor, serialized state, repairs
and explicit refusals, including any SAS edge that missed its deadline.

## Discrete control deadlines

```sh
RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib lan_discrete_deadlines -- --ignored --nocapture --test-threads=1
python3 benchmarks/lan/compare.py deadlines.csv --deadlines --before /path/to/old-test-binary --after /path/to/new-test-binary
```

One guest on a player host sends an SAS toggle at every phase of eight
101-poll cycles after 240 warmup polls. This probes whether an edge would
arrive on time at any instant. Sticks and throttle would hide misses
because the server can retime them. Each `DEADLINES` row gives one-way
delay in ms, jitter on/off, toggles sent, missed deadlines, and median
and p95 host delay in ticks. The host's input clock advances one tick
per poll. Subtract the committed tick from that clock to obtain its delay.

The real sockets can stall even with constant simulated latency. An early
trial missed a toggle at 180 ms on a steady path. The benchmark counts
all misses, checks that the guest sees a rejection when any occur, and
requires byte-identical final checkpoints and no repairs. The deterministic
clock tests require zero misses at constant delay and on repeats of a
burst that fits the reserve. The host cannot anticipate the first burst.

The [30 paired release runs](deadlines.csv) use the 9e6b9f40 simulation,
the same AEL v8 adapter and probe, and either the 7f1635de timing rule
or the two-second input reserve. Summarize them with
`python3 benchmarks/lan/compare.py benchmarks/lan/deadlines.csv`.

| One-way delay with jitter | Median missed toggles per 808, before → after | Median paired decrease (95% interval) | Median host delay in ticks, before → after |
| --- | ---: | ---: | ---: |
| 20 ms | 8 → 1 | 87.5% (87.5–87.5%) | 5 → 6 |
| 80 ms | 16 → 2 | 87.5% (87.1–87.5%) | 9 → 10 |
| 180 ms | 18 → 5 | 73.0% (63.3–78.3%) | 15 → 16 |
| 500 ms | 24 → 3 | 87.5% (87.5–87.5%) | 33 → 36 |

Across the jitter trials 1,973 of 96,960 toggles missed before and 379
after. The steady routes missed 12 and 9 of 96,960 respectively. Their
median host delays stayed at 5, 8, 14 and 33 ticks. A slower peer can
increase commitment delay for the whole flight. The extra reserve is
limited to three ticks and the previous 36-tick ceiling still applies.

### Overlapping delay peaks

An isolated maximum can hide a second, smaller burst until the first
one expires. The host now keeps the largest input age over the entire
two-second window. The deterministic `t10_a_smaller_later_burst` checks
the transition from eight to seven to six ticks, then back to five.

The [two sets of 30 release pairs](windows.csv) compare f9a39e89 with
this window change. Both use the same order seed. Run
`python3 benchmarks/lan/compare.py benchmarks/lan/windows.csv` to
summarize all 60 pairs. Each row below represents 48,480 toggles
per build with jitter. The host delay column gives the median of
per-run median delays, unchanged on these paths.

| One-way delay | Missed before | Missed after | Median misses per 808, before → after | Host delay in ticks |
| --- | ---: | ---: | ---: | ---: |
| 20 ms | 89 | 86 | 1 → 1 | 6 |
| 80 ms | 146 | 143 | 2 → 2 | 10 |
| 180 ms | 368 | 226 | 5 → 4 | 17 |
| 500 ms | 199 | 239 | 3 → 3 | 36 |

At 180 ms the median paired reduction was 33.3% (95% interval 20.0–44.4%).
The other jitter routes had no median improvement. The additional misses
at 500 ms occurred in both sets of runs. Total misses on the steady
routes fell from 40 to 23 in 193,920 toggles per build. All failures
produced explicit refusals and all guests converged without repairs.

### Gaps between clock echoes

The guest echoes just the newest clock each poll. A burst can delay
several clocks together and still give the last one its usual round
trip. On a warmed connection the host now uses the time between
fresh echoes to reserve space for another short stall. This works
even before the pilot presses a key. The same two-second window,
three-tick margin and 36-tick ceiling apply.

[Two batches of 60 pairs](gaps.csv) compare 7ff2e98b with only the
timing change. Each batch used `--deadlines --pairs 60` with the
same order seed. Recompute the medians with
`python3 benchmarks/lan/compare.py benchmarks/lan/gaps.csv`. Each
row represents 96,960 toggles per build with jitter. Delay columns
give medians across runs in control ticks.

| One-way delay | Misses before → after | Median misses per 808 | Median host delay | p95 host delay |
| --- | ---: | ---: | ---: | ---: |
| 20 ms | 211 → 100 | 1.5 → 1 | 6 → 6 | 6 → 6 |
| 80 ms | 310 → 28 | 2 → 0 | 10 → 10 | 10 → 10 |
| 180 ms | 460 → 24 | 3.5 → 0 | 17 → 17 | 17 → 18 |
| 500 ms | 544 → 47 | 3 → 0 | 36 → 36 | 36 → 36 |

Across jitter routes the first batch went from 771 to 92 misses
and the second from 754 to 107. Combined, 1,525 fell to 199 of
387,840 toggles per build. Steady routes went from 44 to 56 in
the first batch and from 99 to 31 in the second. Their median
miss count was zero throughout. Socket scheduling on this machine
varied enough that the steady results give no clear direction. All
misses were explicitly refused and all guests converged without
repairs. The reserve cannot guarantee the first control after a
new stall, and the host can delay commitment for every pilot.

## Control channel capacity

```sh
RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib lan_control_capacity -- --ignored --nocapture --test-threads=1
python3 benchmarks/lan/compare.py capacity.csv --capacity --before /path/to/old-test-binary --after /path/to/new-test-binary
```

All four pilots send different stick positions at 60 Hz for six seconds
after a 240-poll warmup. Each direction takes 80 ms, rounded up to five
polls, with direct datagrams disabled. Only the first guest's incoming
TCP control stream is limited. The runs use unlimited bandwidth and
limits of 136, 160, 204 and 256 bytes per poll (8,160, 9,600, 12,240 and
15,360 B/s). Frames may span polls. Older runs used fewer limits, adding
progressively lower caps to the original 256-byte case. Both executables
in a comparison must cover the same limits.

Each `CAPACITY` row reports the limit (zero for unlimited), upstream and
downstream TCP payload bytes arriving at this guest's relay during input,
p95 age of the newest host clock in ticks at that guest and a second
guest, then extra polls to get within eight verified ticks of the running
host after input stops. The limit stays in effect during recovery.
The remaining fields are committed events, repairs, then the usual host
and guest work counters and timings. The comparison requires all 1,440
orders and zero repairs. Every guest must match its host's final journal
cursor and serialized checkpoint. The byte counts exclude transport headers.

### Compact control messages

The [raw results](capacity.csv) compare AEL v7 with AEL v8 using the
9e6b9f40 simulation and a05be4fa workload in separate release builds.
Run `python3 benchmarks/lan/compare.py benchmarks/lan/capacity.csv` to
reproduce the summary. The 30 balanced process pairs cover 10,800 warm
polls per build and condition. Values below are medians of run statistics.
Intervals use the [paired bootstrap](#matched-replay-comparison).

| Measure at 15 KiB/s | v7 | v8 | Median paired decrease (95% interval) |
| --- | ---: | ---: | ---: |
| TCP bytes offered downstream | 191,520 | 78,745 | 58.9% (58.9–58.9%) |
| Slow guest p95 clock age in ticks | 174 | 5.5 | 96.8% (96.6–97.1%) |
| Second guest p95 clock age in ticks | 5 | 5 | 0% (0–0%) |
| Extra recovery polls | 517 | 0 | 100% (100–100%) |
| Guest poll p95 across all three guests | 896 µs | 162 µs | 81.9% (81.5–82.2%) |
| Guest poll p99 across all three guests | 1,051 µs | 194 µs | 81.4% (81.0–81.6%) |

With v8 the slow guest recovered immediately in 28 runs, in one poll
once and in three polls once. All 120 flights accepted every input and
matched the host without repairs. Without the cap, median downstream
traffic fell from 197,028 to 78,745 bytes. There was no clear change
in guest CPU or elapsed tails on that path. The improvement under load
comes from avoiding the backlog and the extra prediction work it causes.

### Avoiding redundant preview echoes

The [echo comparison](echo.csv) uses 30 balanced process pairs on
3caa8e16 and the change that skips a sender's unchanged preview.
Both release builds include the same 204-byte route and test-only
counter for previews returned to the sender. Both use AEL v9. Run
`python3 benchmarks/lan/compare.py benchmarks/lan/echo.csv` to reproduce
the summary. Each condition covers 10,800 measured polls per build.

| Measure at 12,240 B/s | Before | After | Median paired decrease (95% interval) |
| --- | ---: | ---: | ---: |
| TCP bytes offered downstream | 77,920 | 69,973 | 10.2% (10.1–10.2%) |
| Slow guest p95 clock age in ticks | 27 | 6 | 77.8% (77.8–77.8%) |
| Second guest p95 clock age in ticks | 5 | 5 | 0% (0–0%) |
| Extra recovery polls | 46 | 0 | 100% (98.9–100%) |
| Simulation advances across three guests | 14,118 | 10,197.5 | 27.7% (27.2–28.4%) |
| Guest elapsed p95 | 662 µs | 456 µs | 30.5% (22.7–37.1%) |

This cap delivers 73,440 control bytes in six seconds. Previously all
30 trials needed 46 or 47 extra polls. Now 20 recovered immediately
and ten needed one to eight polls. Upstream payload increased from
12,790 to 13,089 bytes under the cap. Without a limit, median downstream
payload decreased from 78,796 to 70,060 bytes (11.1%), while median p95
clock age stayed at five ticks. All 180 flights committed 1,440 inputs
each, with matching final checkpoints and no repairs. Scheduling noise
leaves the change in elapsed p99 uncertain across all three routes.

### Packing keyboard and analog axes

The [capacity runs](packed-sticks.csv) and [matched
replays](packed-replay.csv) compare AEL v9 and v10 on d1004645 with
the same 160-byte route added to both release builds. Run
`python3 benchmarks/lan/compare.py benchmarks/lan/packed-sticks.csv`
and substitute `packed-replay.csv` for the other summary. Each uses
30 balanced process pairs and 10,800 measured ticks per build and route.
The new action occupies three to five bytes depending on the analog axes.
Every order still includes all seven keys and both axes, so losing a
direct packet cannot affect the next sample.

| Measure at 9,600 B/s | v9 | v10 | Median paired decrease (95% interval) |
| --- | ---: | ---: | ---: |
| TCP bytes offered downstream | 69,878.5 | 55,153 | 21.0% (20.8–21.5%) |
| Slow guest p95 clock age in ticks | 57 | 6 | 89.5% (89.5–89.5%) |
| Second guest p95 clock age in ticks | 5 | 6 | −20.0% (−20.0–0%) |
| Extra recovery polls | 125.5 | 0 | 100% (100–100%) |
| Simulation advances across three guests | 24,968 | 10,647 | 57.6% (56.9–57.8%) |
| Guest mean CPU per poll | 435 µs | 186 µs | 56.9% (54.0–59.1%) |
| Guest elapsed p95 | 1,390 µs | 416 µs | 70.2% (67.0–72.7%) |
| Guest elapsed p99 | 5,364 µs | 1,705 µs | 65.2% (47.8–69.0%) |

All 240 flights committed every order and reached identical checkpoints
without repair. With the 160-byte cap, all 30 v10 runs were within eight
verified ticks when input stopped, compared with none on v9. On the
second guest, p95 age reached six ticks in 17 of 30 v10 runs. Age is
measured in committed ticks. When the host shortens its delay it can
advance six ticks in five polls. To distinguish that from a late clock,
compare each guest's newest tick with the host tick five polls earlier.
In 40 separate v10 diagnostic runs, 506 of the 518 second-guest samples
older than five ticks matched that tick exactly, excluding the first
five polls of each run.

Uncapped downstream bytes fell from 70,060 to 55,179 and upstream from
13,193 to 11,029. Median p95 ages stayed at five. Timing on faster
routes was noisy. For example, at 256 bytes per poll the guest p99
gain ranged from −36.8% to +5.6% in the paired interval. All 720
matched replays agreed on forecast checksums. With two pilots and
500 ms delay, mean replay CPU rose from 14.18 to 14.65 µs per tick
(paired increase 3.3%, interval 1.3–7.1%). With four pilots and 20 ms
delay over TCP, p99 CPU rose 4.4% (1.0–9.3%). The clearest benefit is
avoiding a queue on a constrained connection.

### Short lengths for frequent TCP messages

[Capacity](framed-controls.csv) and [matched replays](framed-replay.csv)
use 30 balanced pairs of release builds with d1004645, the stick format
from 3e7a1a8d and the 136-byte route. Run
`python3 benchmarks/lan/compare.py benchmarks/lan/framed-controls.csv`
or substitute `framed-replay.csv` to reproduce the summaries. AEL v11
saves three bytes on every message below 256 bytes, including the
committed orders, immediate previews and clock. Larger messages retain
four bytes of framing. Each route has 10,800 measured ticks per build.

| Measure at 8,160 B/s | v10 | v11 | Median paired decrease (95% interval) |
| --- | ---: | ---: | ---: |
| TCP bytes offered downstream | 54,218 | 46,627 | 14.0% (14.0–14.1%) |
| Slow guest p95 clock age in ticks | 38 | 6 | 84.2% (84.2–84.2%) |
| Second guest p95 clock age in ticks | 5 | 5 | 0% (0–0%) |
| Extra recovery polls | 74.5 | 0 | 100% (100–100%) |
| Simulation advances across three guests | 19,488 | 10,747 | 45.0% (44.4–45.3%) |
| Guest mean CPU per poll | 264 µs | 157 µs | 40.6% (39.6–42.8%) |
| Guest elapsed p95 | 482 µs | 202 µs | 58.1% (56.2–59.5%) |
| Guest elapsed p99 | 638 µs | 260 µs | 56.1% (51.8–60.8%) |

All 300 flights committed 1,440 orders each and all guests matched their
host without repair. At 136 bytes per poll, v11 finished within eight
verified ticks in all 30 runs and v10 in none. Without a cap the median
downstream traffic fell from 55,152 to 46,627 bytes and upstream from
11,029 to 8,869. On faster routes the intervals for guest CPU and elapsed
tails include zero. All 720 replays produced identical forecast checksums.
With two pilots, mean replay CPU rose by 3.6% at 80 ms (1.5–5.6%)
and 2.8% at 180 ms (0.4–7.1%), under 0.5 µs per tick in the run
medians. With four pilots on the direct 20 ms route, p99 replay CPU
fell by 6.9% (0.4–11.7%). These mixed results do not establish a
general CPU improvement.

### Sending simultaneous controls

The [TCP relay test](../../src/lan/relay_bench.rs) connects two, three
or four remote pilots to a headless authority on loopback. Each sends
one stick sample aimed at the current open tick. A fourth case sends
three samples per pilot in sequence for that tick. UDP is disabled.
The timer starts when the first client flushes its prepared orders and
ends after the last client receives and checks its last preview.
It includes socket I/O and server scheduling, including retries on
partial reads. Each recipient checks the contents and per-pilot order
of every other pilot's previews. The host's tick and journal must stay
fixed throughout. The host then executes the orders outside the timer.

```sh
RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib lan_relay_batch -- --ignored --nocapture --test-threads=1
python3 benchmarks/lan/compare.py /tmp/relay.csv --relay --before /path/to/baseline --after /path/to/candidate --pairs 30 --ticks 1800
```

The test warms up for 40 ticks. `RELAY` reports player count, parts
per craft, samples per pilot, committed orders, previews received,
host write attempts, final fleet checksum, measurement count, timed
physics steps (zero), mean thread CPU, elapsed p50/p95/p99 and CPU
p95/p99 in ns. The thread runs both sides of the experiment. A write
attempt can contain multiple frames and can cover part of a frame.
Packet counts and physical link latency are outside this test.

[The first comparison](relay-all.csv) grouped messages for any
number of peers. With two guests, each got just one message. Grouping
saved no writes and the paired p99 gain was −7.1% (−13.1 to +3.2%).
We left the immediate write in place for one or two guests and for a
single input. With three or more guests and several inputs, the host
flushes at the end of the receive batch, before handling new arrivals
or running physics. Full chunks can flush earlier.

The [30-pair run](relay.csv) covers 1,800 polls per case and process.
The [60-pair repeat](relay-long.csv) covers 3,600 and is summarized
below. Run `python3 benchmarks/lan/compare.py benchmarks/lan/relay-long.csv`
to regenerate it. The release binaries shared the same game and
benchmark on 35d86846. Only the relay differed. Figures show medians
of runs and median within-pair reductions with 95% bootstrap intervals.

| Guests × samples | Host writes saved | Delivery p95 before → after | p95 reduction | p99 reduction |
| --- | ---: | ---: | ---: | ---: |
| 2 × 1 | 0% | 43.3 → 43.1 µs | −0.6% (−4.4 to 3.0%) | −0.8% (−9.3 to 6.1%) |
| 3 × 1 | 49.4% | 76.7 → 61.7 µs | 22.1% (20.7–23.4%) | 14.1% (9.8–19.4%) |
| 4 × 1 | 66.1% | 115.5 → 79.8 µs | 32.0% (30.4–33.2%) | 31.4% (24.8–36.8%) |
| 4 × 3 | 88.7% | 212.5 → 86.5 µs | 58.8% (58.0–61.7%) | 55.7% (53.5–58.9%) |

Each build in the repeat committed 4,536,000 measured orders and
delivered 12,096,000 previews. Every matched case finished with the
same fleet checksum. Scheduling on one shared Mac leaves timing
changes for two guests unresolved. These measurements cover delivery
within a poll. They exclude travel over a physical network and the
server's deliberate wait to commit.

### Combined control changes under live input

The [immediate relay](compact-relay.csv) and [live cockpit](compact-live.csv)
runs compare AEL v9 on d1004645 with the v10 stick packing and v11
frame header on the same revision. Use the above relay procedure and
the [stress procedure](#continuous-control-stress) with `--ticks 360`,
then `python3 benchmarks/lan/compare.py benchmarks/lan/compact-live.csv`
or substitute `compact-relay.csv`. Both use 30 balanced pairs.

The relay runs accepted 453,600 orders between the two builds, delivered
all 1,209,600 expected previews before commitment and agreed on the
final checksum for each case. Write counts changed by less than one
percent. The three-player case had 3.9% lower mean CPU (paired 95%
interval 1.3–13.5%) and 7.0% lower elapsed p95 (0.8–18.8%). The other
CPU and p95 intervals, and all p99 intervals, include zero.

In the trainer flights each build committed all 307,440 inputs without
a repair, refusal or backward display tick. Every guest matched its
host's final checkpoint and cursor. The worst p95 local control lag was
four polls on each build. The table shows medians of first-guest payload
bytes over six seconds, excluding headers below the application layer.

| Pilots and route | TCP up, v9 → v11 | TCP down, v9 → v11 | UDP in, v9 → v11 |
| --- | ---: | ---: | ---: |
| Two, 80 ms relay | 13,308 → 8,976 | 17,738 → 13,484 | 0 → 0 |
| Four, 80 ms relay | 13,308 → 8,983.5 | 53,037 → 36,028 | 0 → 0 |
| Four, 80 ms with jitter and direct hints | 12,058 → 8,011 | 52,885 → 35,914 | 16,570 → 12,244 |
| Four, 500 ms with jitter and direct hints | 12,110 → 8,051 | 49,609 → 33,808 | 16,570 → 12,244 |

Across all 12 live routes mean guest CPU and elapsed p95 intervals
include zero. The 500 ms relay with four pilots used 4.0% more guest
advances (1.3–8.7%). The worst measured position difference on the
500 ms jittery path rose from 0.441 to 0.482 m, while on the relay
it fell from 0.481 to 0.462 m. The time budgets expose different
forecasts. See the two separate matched replay checks above.

## Checkpoint stream capacity

```sh
RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib lan_checkpoint_capacity -- --ignored --nocapture --test-threads=1
python3 benchmarks/lan/compare.py /tmp/bulk.csv --bulk --before /path/to/baseline --after /path/to/candidate
```

The last pilot joins a formation in orbit, requests a repair using a
block manifest after a simulated throttle mismatch, then requests an
independent image. The link takes 80 ms each way (five polls) with
direct datagrams disabled. Only that guest's downstream checkpoint
socket is limited to 2,048 bytes per poll (120 KiB/s). Every operation
runs for 260 polls. The host changes its stick at 60 Hz for the first
second each time and keeps advancing the simulation throughout.

Each `BULK` row lists pilot count, parts per craft, limit, accepted
controls, repair requests and three pairs of byte and poll counts in
the order above. Bytes count downstream checkpoint traffic seen at the
relay. Polls run from the connection or repair request until the pilot
first has a verified view within eight ticks of the moving host.
The manifest can lead to a full image if the delta would cost more.
The comparison requires 180 committed controls and only the two explicit
repairs. The Rust test also checks the marker count, the final event
cursor and the serialized session of every guest.

### Compressing the checkpoint stream

The [transfer comparison](pack-bandwidth.csv) keeps the ea791f13
simulation (stock model 389) and the c4de14c5 capacity test on both
sides. It compares AEL v11 with v12 using the same checkpoint writer.
Each guest processes the same 180 host inputs per flight. All 180
flights reached the host's bytes and cursor after exactly two requested
repairs each. The v12 guest later gained stricter tail bounds and a
retry for a damaged compressed patch.

Each cell shows medians from 30 process pairs. Only the last pilot's
checkpoint socket has the bandwidth cap. Polls run at a simulated 60 Hz.

| Fleet | Operation | Bytes before → after | Polls before → after | Paired decrease in polls (95% interval) |
| --- | --- | ---: | ---: | ---: |
| 2 small ships | Join | 14,512 → 3,197 | 18 → 12 | 33.3% (33.3–33.3) |
| | Manifest repair | 10,631 → 3,016 | 16 → 12 | 25.0% (25.0–26.7) |
| | Full repair | 14,726 → 3,247 | 17.5 → 11 | 35.3% (33.3–35.3) |
| 4 docking trainers | Join | 192,104 → 29,107 | 107 → 24 | 77.6% (77.4–77.6) |
| | Manifest repair | 38,390 → 10,786 | 28 → 15 | 46.4% (46.4–46.4) |
| | Full repair | 194,032 → 21,908 | 107 → 20 | 81.3% (81.3–81.3) |
| 4 lunar ships | Join | 369,580 → 63,917 | 204 → 43 | 78.8% (78.8–78.9) |
| | Manifest repair | 47,438 → 10,180 | 34 → 14 | 58.8% (58.8–58.8) |
| | Full repair | 371,010 → 67,477.5 | 204 → 44 | 78.4% (78.4–78.4) |

In a separate [host timing comparison](pack-cost.csv), compression by
itself raised the median of each run's mean host CPU for one transfer from 122 to
147 µs. Three simultaneous transfers share the compressed data and
cost 158 and 156 µs respectively. Clock-only ticks bypass compression.
The timer excludes further socket drains and guest work.
Run `python3 benchmarks/lan/compare.py` with
either CSV to recalculate the corresponding summary.

## Simultaneous checkpoint transfers

```sh
RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib lan_checkpoint_batch -- --ignored --nocapture --test-threads=1
python3 benchmarks/lan/compare.py /tmp/transfers.csv --checkpoint --before /path/to/baseline --after /path/to/candidate
```

In the [checkpoint workload](../../src/lan/checkpoint_bench.rs) a
player host and three guests each fly a 21-part docking trainer in
orbit. At each new tick, zero, one or three guests need a full image.
Forcing that request on every publication measures the cost of a
burst of transfers. Normal flights usually send only the clock and
new journal entries. After 40 warmup ticks the test measures 360
publications per case, adjustable with `ASTRAL_LAN_TICKS` or `--ticks`.

The host timer covers its checksum, transfer setup, clock publication
and first nonblocking writes. The physics step, further socket drains
and guest verification are outside it. Every guest must verify the tick
and match the host checkpoint byte for byte before the next step.
`CHECKPOINT` rows report players, parts per ship, recipient count, a
running CRC over the individual checkpoint checksums, total image bytes
counted once per tick, sample count, simulation steps inside the timer
(zero), mean thread CPU, elapsed p50/p95/p99 and CPU p95/p99 in ns.
The paired comparison requires matching fleet checksums and byte counts
across all three cases and both builds.

The [30 paired release runs](checkpoints.csv) compare 563eadfb with
the shared image implementation on the same simulation. Run
`python3 benchmarks/lan/compare.py benchmarks/lan/checkpoints.csv` to
reproduce the summary. All cases matched on checksum and image bytes
over 10,800 measured publications per case per build.

| Recipients | Host measurement | Before | After | Median paired decrease (95% interval) |
| ---: | --- | ---: | ---: | ---: |
| 0 | Mean CPU | 79 µs | 80 µs | −1.6% (−3.1–0.7%) |
| 0 | Elapsed p95 | 91 µs | 92 µs | −0.8% (−5.2–1.2%) |
| 0 | Elapsed p99 | 118 µs | 120 µs | −0.2% (−3.0–5.3%) |
| 1 | Mean CPU | 202 µs | 135 µs | 33.0% (31.8–33.9%) |
| 1 | Elapsed p95 | 241 µs | 168 µs | 29.1% (27.4–31.3%) |
| 1 | Elapsed p99 | 286 µs | 204 µs | 25.1% (22.8–29.8%) |
| 3 | Mean CPU | 450 µs | 183 µs | 59.0% (58.5–60.0%) |
| 3 | Elapsed p95 | 538 µs | 252 µs | 53.1% (51.2–54.8%) |
| 3 | Elapsed p99 | 592 µs | 304 µs | 49.7% (46.5–52.3%) |

A single transfer can supply the host checksum, avoiding a second
pass through the fleet for the clock. Three full transfers can also
share the same serialized allocation. Each still writes a complete
payload to its own socket. These numbers cover host startup work
only. No clear change was measured on the clock-only path.

### Encoding in one pass

Two candidate encoders skipped bincode's size pass on transfers. Both
checked the 256 MiB limit on each write, counting the header and
reserving space for the checksum. One buffered writes into the clock
checksum sink and optionally recorded the bytes. The other wrote
straight to a bounded byte vector and checksummed it afterward. The
first comparison used 7899c551 as its baseline and the other two used
1d355f26. Each paired run changed only the encoder on the same physics
build. The table gives median paired decreases in elapsed time with
95% intervals. Each row has 30 process pairs for each recipient count.

| Writer | Ticks per run | One recipient p95 | Three recipients p95 | Three recipients p99 |
| --- | ---: | ---: | ---: | ---: |
| [Buffered](buffered.csv) | 360 | 17.6% (8.9 to 23.1) | 11.0% (2.5 to 18.5) | 9.9% (−5.9 to 23.3) |
| [Bounded vector](bounded.csv) | 360 | 20.9% (13.5 to 24.9) | 15.1% (9.7 to 20.0) | 4.3% (−30.5 to 36.6) |
| [Bounded vector, longer run](bounded-long.csv) | 1,200 | 19.0% (6.2 to 34.0) | 14.8% (5.1 to 26.8) | −4.7% (−33.0 to 26.1) |

All checkpoints matched. Each 360-tick case covered 69,052,620 bytes
with running CRC 3333572718. At 1,200 ticks the totals were 230,176,380
bytes and CRC 1420121904. The short runs shared the machine with other
tests. The longer run had no concurrent netcode jobs. Even after
36,000 measured publications per case and build, the three-recipient
intervals still allow a p99 regression greater than 5%. The
[performance criteria](../../design/validation.md) favored keeping the
original encoder in that comparison. To recalculate any row, run
`python3 benchmarks/lan/compare.py benchmarks/lan/bounded-long.csv`
with the corresponding file.

### Writing compressed checkpoints in one pass

The [bounded writer](../../src/lan/checkpoint.rs) reserves room for the
checksum and refuses a write that would cross the 256 MiB limit.
It removes bincode's size pass on transfer. Clock-only ticks still
use the streaming digest.

Two new `--checkpoint` comparisons use stock model 389, the same
21-part trainers, 360 measured ticks and 30 process pairs each.
[Writer alone](pack-once.csv) compares the two encoders with AEL v12
compression enabled. [Both changes](pack-total.csv) compares AEL v11
and the original writer with AEL v12 and the bounded writer. All 360
rows matched on 69,287,340 bytes and running CRC 3906308785 per case.
Use `python3 benchmarks/lan/compare.py` with either CSV to recalculate
the median paired decreases and 95% intervals.

| Comparison | Recipients | Host mean CPU | Elapsed p95 | Elapsed p99 |
| --- | ---: | ---: | ---: | ---: |
| Writer alone | 1 | 19.8% (19.3–20.5) | 18.9% (16.7–19.8) | 16.4% (13.7–19.3) |
| Writer alone | 3 | 18.8% (18.4–19.2) | 17.0% (15.9–18.4) | 15.9% (13.8–19.0) |
| Both changes | 0 | 1.1% (0.2–2.2) | 2.0% (−0.1–3.2) | 0.8% (−3.7–5.8) |
| Both changes | 1 | 3.1% (2.3–3.6) | 0.2% (−1.5–2.9) | −4.7% (−7.9–0.6) |
| Both changes | 3 | 19.6% (19.0–19.9) | 17.5% (15.9–20.6) | 16.9% (15.1–18.3) |

The one-pass writer recovers the mean host cost of compression.
With both changes, host p99 for one recipient went from 166 to
173 µs. That interval still allows a regression larger than 5%.
The [constrained link](#compressing-the-checkpoint-stream) measures
time to a verified view. These host timings cover the publication
and first writes only.

## Matched replay comparison

Build both revisions with the same toolchain and test harness. Use
separate working directories and Cargo target directories to avoid
reusing a cached binary from the other checkout. Cargo prints the
lib-test executable on its last line. The comparison script warns
when the two files are identical.

```sh
RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib --no-run
python3 benchmarks/lan/compare.py /tmp/paired.csv --before /path/to/baseline --after /path/to/candidate
python3 benchmarks/lan/compare.py /tmp/paired.csv
```

The [replay workload](../../src/lan/replay_bench.rs) gives one guest the
same controls and ordered journal at fixed tick offsets. All guests fly
with sticks and throttle. The measured guest sees its own input immediately
and other inputs after a round trip, with an optional extra copy after one
leg. Each sample must handle all hints, process and verify the committed
journal and reach the same visible forecast tick. A sample that needs
multiple polls includes their combined work. This isolates the flight and
replay cost from OS socket scheduling. Every committed checkpoint must
match the writer byte for byte at the same cursor. Outside the timer, the
test accumulates a CRC over each successive forecast checksum. The comparison
rejects unmatched predictions, incomplete workloads or a failed test.

The script randomizes which executable starts each pair with a fixed seed
and balanced order. Defaults are 30 independent process pairs, 120 warmup
ticks and 360 measured ticks per case per process. The CSV stores per-block
step counts, mean thread CPU, elapsed p50/p95/p99 and CPU p95/p99 in ns.
The summary reports the two column medians, median paired percentage gain
and a percentile 95% interval from 10,000 resamples of whole pairs.
Positive gain means less time or fewer solver steps. CPU tails help identify scheduling noise.
The socket matrix separately tests live poll budgets and lost packets.

### Skipping unnecessary display steps

Advancing the held picture is useful when a rewind needs another poll.
When the correction finishes in the current poll, that extra step is
discarded before the next frame. Wait until the average cost so far puts
the next two steps at the budget limit. If only two steps remain, finish
the correction first.

The [90 pairs](display-budget.csv) compare advancing the picture after
two steps with this estimate. The [60 control pairs](display-overhead.csv)
compare no extra picture step with the estimate. All three builds use
the same 75a04966 solver and catalogue. The middle build adds the display
change from cb764335 and the candidate adds the budget check. Both sets
use the release profile on an M3 Max, 720 measured ticks per route,
with the same 12 forecast checksums. Run the commands above with
`--pairs 90 --ticks 720` or `--pairs 60 --ticks 720` to collect fresh
data. Omit the executable arguments to summarize the saved CSVs.

| Four pilots, one-way delay | Median steps per block | Mean CPU gain | Elapsed p95 gain | Elapsed p99 gain |
| --- | ---: | ---: | ---: | ---: |
| 20 ms relay | 2,578 → 2,208 | 11.9% [11.0, 13.2] | 13.1% [9.4, 14.6] | 16.1% [13.7, 19.5] |
| 80 ms direct with relay | 2,947 → 2,584 | 7.7% [6.1, 8.2] | 7.5% [5.9, 9.6] | 15.6% [11.5, 17.4] |
| 500 ms relay | 23,378 → 23,064 | 0.9% [0.4, 2.0] | −0.1% [−1.0, 1.6] | −1.1% [−2.3, 0.4] |

These are paired gains against the middle build. With two pilots the
step counts stayed equal and p95 at 80 ms rose 3.2% [0.2, 5.7].
Against the control with no extra motion the 20 ms four-pilot relay
used the same 2,208 steps. At 500 ms it used 23,063 in place of 23,040
and p99 rose 3.5% [1.4, 4.9]. The intervals do not establish the
project's general 10% p95 improvement target.

The [stress](display-budget-stress.csv) and [gradual turn](display-budget-turns.csv)
traces use the [fixed step procedure](#comparing-lag-and-position-at-the-same-tick).
36 of 40 cases were unchanged. Of 72,000 polls, 71,801 showed the same
tick in both builds and neither went backwards. At five steps with
direct hints in stress, mean lag grew from 0.55 to 0.61 tick and the
longest repeat grew from seven to eight polls. At 12 steps on the relay
it fell from seven to five. Both cases had one extra stale throttle
sample. The largest common-tick p95 error increase was under 0.3 mm.
All traces converged.

### Fewer copies during repeated corrections

The [30 paired blocks](corrections.csv) compare 0fd3adba with that
revision plus the `src/lan/prediction.rs` change in this commit.
Both used the release profile without default features on an Apple
M3 Max with rustc 1.95.0. Run
`python3 benchmarks/lan/compare.py benchmarks/lan/corrections.csv`
to reproduce the intervals. The builds matched on all 12 forecast
checksums, 129,600 measured ticks and 933,120 simulation advances per
build. Verification also compared each committed session byte for byte
with its writer at the same event cursor.

After repeated late samples, the client keeps the next eight ticks of
history and then saves every fourth image until it reaches the old tip.
It still runs the intervening physics in place. A late action inside a
gap can cost up to three extra steps from the preceding image. When
input stops, the first host clock that lands in a gap needs ordinary
replay and a full rebuild of the rest of the forecast. A single isolated
correction keeps every image.

The following four-pilot cases simulate 500 ms each way. Times are
medians across blocks. The paired gain is the median of the per-pair
changes in mean guest thread CPU per measured tick.

| Route | Before | After | Paired CPU gain and 95% interval |
|---|---:|---:|---:|
| Server relay | 756 µs | 617 µs | 21.0% [17.7, 22.3] |
| Direct hints and relay | 408 µs | 349 µs | 14.2% [12.2, 18.2] |

The relay's paired elapsed p95 gain was 13.6% [9.5, 23.9]. Shared
machine load made the elapsed p99 intervals wide. With direct hints
the median p99 rose from 6.97 to 11.24 ms and the paired change
interval spanned −52.1% to +19.9%. These runs support a CPU saving on
long corrections. They do not establish a general tail latency or
short-link improvement.

### Replay queue storage

`cargo test --frozen --no-default-features --lib t10_replay_storage`
fills the guest queue with 729,444 small clocks. Each payload is 19 bytes.
The byte ring reserves 16,777,216 bytes including the four-byte frame
lengths. Abandoning the suffix releases that allocation. At the same
count the old queue on this 64-bit build reserved 1,048,576 vector slots
of 24 bytes each, plus a separate allocation for each payload. Together
those capacities were 39,025,260 bytes, excluding allocator overhead.
This stress case measures only the queue.

The [matched replay runs](queue.csv) compare the 261820ac adapter with
the ring on the 9e6b9f40 simulation. All 30 pairs agreed on every case's
forecast checksum and each host's checkpoint bytes. Median paired p95
elapsed changes ranged from 1.8% slower to 4.6% faster. The two-player
p99 intervals were wide. The benefit here is bounded storage. Run
`python3 benchmarks/lan/compare.py benchmarks/lan/queue.csv` for the
individual intervals.

## Forecasts at a fixed replay budget

```sh
ASTRAL_LAN_TICKS=1800 RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib lan_prediction_quality -- --ignored --nocapture --test-threads=1
```

The [four-pilot trainer trace](../../src/lan/accuracy.rs) runs without
sockets. P1 coasts, P2 has SAS enabled and P2–P4 steer every poll,
alternating between quarter throttle and cutoff each second. The default
stick trace matches the continuous stress test. Set
`ASTRAL_LAN_STEERING=turns` for staggered turns with a ramp, hold,
return to centre and release. The default duration is 600 polls.

P2 has a 62-tick lead on the verified world. P2's own inputs arrive
immediately. Other inputs arrive after 60 ticks by relay, with an
optional direct copy after 30. Each poll allows 2, 3, 4, 5, 6, 8, 12,
24, 36 or 64 prediction steps. These counts replace the time budget to
make interruptions reproducible. The trace measures accuracy under limited
replay work. It excludes transport timing, jitter and host deadlines.

At every measured poll, even if the picture is held, compare three
views at the displayed tick.

- **Shown** is the cockpit picture, including any interrupted correction.
- **Fresh** starts at the verified world and runs the full solver with
  exactly the inputs that have arrived. It has no prediction step limit.
- **Committed** includes every accepted input, even ones still in transit
  at the time of display.

```text
QUALITY,direct,steps,polls,held,max_lag,backwards,local_max,stale_throttle,contact,clear_max,shown95,shown_max,fresh95,fresh_max,stale95,stale_max
```

Held and backwards count polls with equal and decreasing display ticks.
Lag is the largest tick deficit against the target. Local maximum is
P2's position error. Stale throttle counts polls where any remote
throttle differs from fresh replay. Contact counts polls where the
collision counter in at least one view differs from the verified
base. Clear maximum excludes those polls.

The final three pairs give p95 and maximum distances in metres, using
the largest remote ship difference at each poll. Shown and fresh compare
each estimate to the committed positions. Stale compares shown directly
to fresh. These distances are not additive. A fresh forecast can also
miss a contact because a remote control has yet to arrive. The 64-step
case must reach the target and match fresh positions exactly. Each
promoted image and the final drained world must match the host bytes.

### Updating steering during a correction

The [paired measurements](steering.csv) compare d1c3f4d1 with a
temporary forecast that uses newly arrived stick positions on resuming
an interrupted correction. Both builds use the ordinary Cargo test
profile, 1,800 polls of stress input and 600 polls of turns. These
are deterministic traces. The table gives remote errors in metres
over the relay on the stress trace.

| Steps per poll | p95 before | p95 after | Peak before | Peak after |
| ---: | ---: | ---: | ---: | ---: |
| 8 | 0.363 | 0.339 | 1.654 | 0.413 |
| 12 | 0.429 | 0.417 | 0.907 | 0.427 |
| 24 | 0.413 | 0.414 | 1.285 | 0.718 |
| 36 | 0.400 | 0.398 | 1.159 | 1.159 |
| 64 | 0.390 | 0.390 | 1.159 | 1.159 |

The largest differences occur around predicted contacts. At eight
steps the maximum outside those contacts was 0.413 m on both builds.
With direct hints the peak fell from 0.1105 to 0.1080 m. On the turns
trace the peak changed by less than 3 mm in every case. All 20 cases
per build matched on holds, maximum tick deficit and stale throttle
counts. No displayed tick moved backward. A better estimate in a single
encounter does not guarantee a smaller error on a different approach.

### Comparing lag and position at the same tick

Set `ASTRAL_LAN_TRACE=1` for per-poll records. Run the same steering
profile on each build with the same catalogue and solver. The
[comparison](pair-quality.py) checks coverage, verifies the host
checksum and requested tick at each poll, and checks that the summary
agrees with the trace. Its position columns compare only polls on which
both builds showed the same tick. Empty cells mean no common tick.
A lower-lag picture often predicts farther into an unknown future, so
the two builds can face different errors on the other polls.

```sh
for build in before after; do
    ASTRAL_LAN_TRACE=1 ASTRAL_LAN_TICKS=1800 ASTRAL_LAN_STEERING=stress \
        "/path/to/$build" lan_prediction_quality --ignored --nocapture --test-threads=1 > "/tmp/$build.log" 2>&1
done
python3 benchmarks/lan/pair-quality.py /tmp/before.log /tmp/after.log
```

Each `VIEW` row records direct delivery, step budget, poll number,
target tick, displayed tick, host checksum and largest remote error
in metres. The script reports mean and p95 lag in ticks, longest run
of repeated polls, exact-target count and common-tick coverage.
Repeat with `ASTRAL_LAN_STEERING=turns` for the smooth turns.

The [stress comparison](display-stress.csv) and [gradual turns](display-turns.csv)
pair 1,800 polls per case. Both use the ordinary Cargo test profile
with the same 09745a74 forecast, solver and per-poll measurements.
The second build adds progress on a detached pass and a bounded
one-step update of the held picture. The [complete summaries](display.csv)
include all polls, even when the builds showed different ticks.

| Stress case | Mean lag in ticks | p95 lag | Longest repeat in polls | Polls at target | Same tick in both |
| --- | ---: | ---: | ---: | ---: | ---: |
| Relay, 3 steps | 52.6 → 35.0 | 56 → 44 | 60 → 30 | 60 → 61 | 60 |
| Relay, 5 steps | 47.3 → 6.8 | 51 → 13 | 60 → 12 | 61 → 61 | 60 |
| Relay, 8 steps | 4.6 → 1.4 | 11 → 5 | 14 → 11 | 234 → 877 | 140 |
| Relay, 12 steps | 2.4 → 0.2 | 5 → 2 | 5 → 7 | 350 → 1,637 | 364 |
| Relay, 24 steps | 1.0 → 0.05 | 2 → 0 | 2 → 2 | 640 → 1,736 | 676 |
| Direct, 4 steps | 5.0 → 1.1 | 10 → 6 | 13 → 12 | 158 → 1,255 | 130 |
| Direct, 8 steps | 2.0 → 0.2 | 4 → 2 | 4 → 4 | 384 → 1,664 | 427 |

Mean lag fell in 30 of the 40 cases and was unchanged in ten. No
displayed tick moved backward. With only two steps, both builds could
fall 59 ticks behind on the relay. At three to five steps the relay
traces shared only the first 60 ticks, before remote input arrived.
The later pictures have little comparable coverage. At five steps the
new build repeated its picture on 1,391 polls instead of 1,182, though
the longest freeze was shorter. Its throttle differed from fresh replay on
336 polls, up from 83. It also predicted farther beyond known inputs.

At four steps with direct hints, p95 error on matching ticks rose
from 0.073 to 0.111 m in stress and from 0.074 to 0.114 m in turns.
The corresponding peaks rose by about 9 mm. Around contacts at 36
relay steps the peak across all polls rose from 1.159 to 1.222 m.
Both peaks on the 956 common ticks were 1.159 m. Every promoted
checkpoint matched the host bytes and every trace converged.

### Variable delivery and replay

```sh
ASTRAL_LAN_TRIALS=1248 RUSTC_WRAPPER= cargo test --frozen --no-default-features --lib t10_interrupted_prediction_handles_reordering -- --test-threads=1
```

This deterministic two-pilot check varies the lead from 6 to 78 ticks
and the history capacity from two to 80 images. Each trial schedules
360 polls of steering with occasional throttle changes. The guest sees
local previews, lost and reordered peer hints, duplicates, retimed
samples and refusals. It sometimes receives several clocks together.
The server executes the accepted trace in tick, pilot and sequence
order while prediction gets between zero and 80 steps per poll.

Every promoted image must match the host byte for byte. The cockpit
must stay between the verified clock and the target, never move backward
and drain to the exact host checkpoint. Failures identify the trial seed.
The normal suite runs the first five seeds. This checks rollback and
control ordering without sockets or changes of pilot authority.

## Continuous control stress

Run this separately from the matched replay. Both builds need the
same socket workload and the same physics code.

```sh
ASTRAL_LAN_CRAFT=trainer ASTRAL_LAN_PERIOD=1 RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib lan_latency_matrix -- --ignored --nocapture --test-threads=1
python3 benchmarks/lan/compare.py /tmp/stress.csv --stress --before /path/to/baseline --after /path/to/candidate
python3 benchmarks/lan/compare.py /tmp/stress.csv
```

Each guest changes the stick every poll. The stress CSV prefixes each
socket row with the pair number, first build and measured build. Both
executables must emit exactly one `HEALTH` row per route. The collector
checks that each guest sent one stick per poll and one throttle sample
per started second, with a decision for every order. It appends the
five counts and ages to the matching socket row. The summary reports
backward steps, rejections and repairs on standard error, including
rare events that disappear from the medians. It also accepts the archived files
without the extra columns.

The summary includes the maximum position error per flight, the count
of forecasts compared, backward steps and accumulated tick deficits.
If a run has no matching forecasts, the script warns and omits that
route's position result. The comparison count is descriptive and has no gain
percentage. The summary also compares local input lag in polls, guest
simulation advances, mean guest thread CPU time and guest elapsed p95
and p99 in ns. It uses the same pairing and bootstrap procedure as the
replay benchmark.
The real sockets and time budgets can change which tick receives an
input. Each run must match its own host's checkpoint bytes and cursor.
End checksums can differ between runs. Use the matched replay for
comparisons that require identical forecasts.

### Finishing a correction under sustained input

The [stress blocks](stress.csv) compare two release builds on an Apple
M3 Max, arm64 macOS 27.2.1 with rustc 1.95.0. Both use the simulation
from 0b4d6094, the LAN and multiplayer files from 18b3f703 and the
trainer workload in f88c218f. The candidate changes the prediction
scheduler to finish an interrupted pass when late samples keep arriving.
The host still relays immediately. Run `python3 benchmarks/lan/compare.py benchmarks/lan/stress.csv`
to summarize all 30 pairs.

With four pilots at 500 ms each way the following values are the
medians of the per-run measurements. The last column reports the
median paired improvement and its 95% bootstrap interval.

| Connection | Guest measurement | Before | After | Gain |
|---|---|---:|---:|---:|
| TCP | p95 local input lag in polls | 12 | 2 | 83.3% [81.8, 84.0] |
| TCP | Simulation advances | 43,127 | 28,597.5 | 33.8% [32.6, 34.7] |
| TCP | Mean CPU per poll | 1.639 ms | 1.141 ms | 30.0% [28.3, 30.8] |
| TCP | Elapsed p99 per poll | 2.108 ms | 2.109 ms | −0.1% [−0.3, 0.3] |
| Jitter and direct hints | p95 local input lag in polls | 3 | 2 | 33.3% [33.3, 33.3] |
| Jitter and direct hints | Mean CPU per poll | 1.464 ms | 1.310 ms | 10.9% [9.7, 11.7] |
| Jitter and direct hints | Elapsed p99 per poll | 2.121 ms | 2.122 ms | 0.2% [−0.4, 1.3] |

At 60 Hz, 12 polls represent 200 ms of virtual time and two polls
represent 33 ms. The 2 ms soft budget still determines the slower
polls. The TCP display deficit fell from a median 5,421 ticks to 454
over 1,080 guest polls. Finishing an older pass can briefly display
an older remote demand. The largest equal-epoch position error in the
trainer runs rose from 0.455 m to 0.466 m. Both builds saw zero
backward ticks and zero checkpoint repairs during the 302,400 measured
guest polls per build. OS scheduling still causes individual outliers.

The [matched replay follow-up](forecast.csv) uses the same candidate
against df630a51 with the same underlying simulation as the
[reuse benchmark](#reusing-predictions). All 30 pairs matched on
every forecast sequence across all 12 cases. Median paired elapsed
p95 improvements were 25.9–69.2% and p99 improvements were 8.9–46.3%.
Four-pilot p95 at 500 ms went from 3.682 to 2.728 ms over TCP and
from 3.759 to 1.155 ms with direct hints. These timings include the
full work to reach every forecast tick even across multiple poll budgets.

### Trainer flights over 30 seconds

The [sustained control runs](sustained.csv) compare 0ec7ad97 with
e8810fc0 using `--stress --ticks 1800 --pairs 30`. This isolates the
period when interrupted corrections gained a display-only finishing
pass and fleet edits began discarding obsolete views. It predates
the later throttle, sparse history and preview relay changes. Use
`python3 benchmarks/lan/compare.py benchmarks/lan/sustained.csv` for
the paired summary.

Across 360 flights per build all 1,537,200 sampled orders committed.
Every guest finished at its host's event cursor with identical checkpoint
bytes and no repairs. Of 1,512,000 measured guest polls per build,
15 moved backward across three baseline flights, all on the four-pilot
500 ms relay path. None moved backward on the candidate. The largest
display deficit against the committed host fell from 28 ticks to zero.
The verified client could still trail by 37 ticks on either build.

| Four pilots, 500 ms each way | Before | After | Median paired decrease (95% interval) |
| --- | ---: | ---: | ---: |
| Relay p95 local input lag in polls | 4.5 | 4 | 26.8% (0–62.5%) |
| Relay mean guest CPU | 1.531 ms | 1.523 ms | −0.1% (−3.3–5.2%) |
| Relay guest elapsed p99 | 3.42 ms | 2.35 ms | 3.2% (−4.6–41.5%) |
| Jitter and direct hints p95 local input lag in polls | 5 | 5 | 0% (0–0%) |
| Jitter and direct hints mean guest CPU | 1.590 ms | 1.600 ms | 1.8% (0.6–3.4%) |
| Jitter and direct hints guest elapsed p99 | 6.33 ms | 10.29 ms | −12.0% (−112.9–2.1%) |

The worst individual run's p95 local lag fell from 34 polls to 13.
The largest position difference at a matching tick and simulation time
rose from 2.424 m to 3.051 m on the relay. It fell from 0.567 m to
0.543 m on the four-pilot 500 ms jitter path. Holding a complete
forecast can leave remote controls out of date. The runs used real
poll budgets under variable CPU contention, so neither elapsed tail
establishes a speedup. The intervals resample whole pairs and can
differ from the change between the two column medians.

### Sustained input after the relay and delay changes

The [next 30 pairs](trainer.csv) compare 0ec7ad97 with 6bd6e7a9
on the same simulation. The baseline includes the `HEALTH` measurements
from 5436fecf. Use `--stress --ticks 1800 --pairs 30` to collect the
traces and `python3 benchmarks/lan/compare.py benchmarks/lan/trainer.csv`
to summarize them. Both executables predate the quiet-tail correction
in e9517e82 and the steering change in f874d17e.

Each build accepted all 1,537,200 orders in 360 flights without a
repair. Every guest matched the host's final checkpoint and cursor.
The baseline had 12 backward steps across three four-pilot 500 ms
relay flights. The candidate had none. The largest p95 local lag
fell from 30 polls to 12. Only one candidate flight showed a picture
behind the committed host. It trailed by up to 21 ticks with p99
guest polls of 29.08 ms. The baseline maximum deficit was 26 ticks.

| Four pilots, 500 ms each way | Before | After | Median paired decrease (95% interval) |
| --- | ---: | ---: | ---: |
| Relay p95 local input lag in polls | 4 | 3 | 25% (0–61.8%) |
| Relay mean guest CPU | 1.611 ms | 1.552 ms | 5.1% (3–7.5%) |
| Relay guest elapsed p99 | 2.31 ms | 2.41 ms | 0.1% (−13.3–11.1%) |
| Jitter and direct hints p95 local input lag in polls | 6 | 5 | 5.6% (0–33.3%) |
| Jitter and direct hints mean guest CPU | 1.711 ms | 1.603 ms | 4.6% (3.3–6.7%) |
| Jitter and direct hints guest elapsed p99 | 2.30 ms | 2.38 ms | −1.9% (−170.8–3%) |

The median per-flight peak position error fell from 0.672 to 0.548 m
on the relay and from 0.485 to 0.430 m with jitter and direct hints.
The largest individual error rose from 2.192 to 2.734 m on the relay
and fell from 0.514 to 0.444 m with jitter and direct hints. The two
builds compared 1,219,636 and 1,231,142 forecasts respectively. Real
time budgets can expose different ticks on each flight. Concurrent
work varied during these runs and the elapsed tails remain uncertain.

### Steering in interrupted forecasts over sockets

The [30 live pairs](steering-live.csv) compare the d1c3f4d1 and f874d17e
steering rules on the same solver and catalogue. The live stress cases
use 1,800 polls. Reproduce the summary with
`python3 benchmarks/lan/compare.py benchmarks/lan/steering-live.csv`.
For the corresponding fixed-budget tests see
[Updating steering during a correction](#updating-steering-during-a-correction).

Each build accepted all 1,537,200 inputs across 360 flights. Every guest
finished at the host's cursor with matching checkpoint bytes. Neither build
needed a repair or displayed a backward tick. The worst p95 local lag
changed from 25 to 26 polls. The largest deficit behind the host's
committed tick changed from 21 to 24 ticks.

| Four pilots, 500 ms each way | Before | After | Median paired decrease (95% interval) |
| --- | ---: | ---: | ---: |
| Relay p95 input lag in polls | 4 | 4 | 0% (0–22.5%) |
| Relay mean guest CPU | 1.550 ms | 1.510 ms | 3.5% (0.6–7.0%) |
| Relay guest elapsed p99 | 2.44 ms | 2.76 ms | −5.0% (−26.0 to 0.8%) |
| Jitter and direct hints p95 input lag in polls | 6 | 6 | 0% (−22.5 to 16.2%) |
| Jitter and direct hints mean guest CPU | 1.677 ms | 1.663 ms | 1.1% (−1.6 to 4.3%) |
| Jitter and direct hints guest elapsed p99 | 2.59 ms | 3.91 ms | −4.0% (−62.1 to 3.3%) |

The largest measured position error in those relay flights fell from
2.687 to 2.379 m. On the direct routes it rose from 0.445 to 0.457 m.
Across all routes the builds compared 1,208,689 and 1,191,416 forecasts.
Their time budgets exposed different ticks. Concurrent work on this Mac
varied, and the p99 intervals admit substantial regressions. These
results verify convergence under load. They establish no timing gain.

### Live trainer flights during longer corrections

The [first display change](display-live.csv) and the
[version with the budget estimate](display-budget-live.csv) each use
75a04966 as the control. The first applies cb764335. The second also
applies the display budget check from 44bb4c99. Both isolate prediction
on the original solver and predate the fixes for retiring controls and
confirmed impacts. Use the stress comparison with `--ticks 1800` and
30 balanced pairs. To reproduce each summary, run
`python3 benchmarks/lan/compare.py benchmarks/lan/display-live.csv`
and substitute `display-budget-live.csv` for the other series.

Each side of each comparison accepted 1,537,200 commands and measured
1,512,000 guest polls. All guests converged without repairs. In the
first comparison, the changed version had one backward display tick
transition in the four-player steady 500 ms case. Its largest view
deficit was 30 ticks. The counters alone cannot associate those events.
The [impact check](../../tracker/50.md#trace-backward-cockpit-transitions-during-slow-live-corrections)
reproduces one cause. The second comparison recorded no backward
transitions on either side.

| Four pilots, 500 ms each way | First change vs control | With estimate vs control |
| --- | ---: | ---: |
| Relay p95 local lag in polls, medians | 3 → 2 | 3 → 3 |
| Relay total tick deficit, medians | 3,286.5 → 552 | 4,240 → 1,494 |
| Relay matched views per flight, medians | 2,740.5 → 4,970 | 2,517.5 → 4,335 |
| Relay worst error in metres | 2.652 → 3.469 | 2.806 → 2.409 |
| Jitter and direct hints p95 local lag, medians | 4.5 → 4 | 5 → 6 |
| Jitter and direct hints total tick deficit, medians | 5,361.5 → 3,668.5 | 7,044 → 6,442 |

The estimate reduced the steady route's paired tick deficit by 62.3%
(95% interval 40.3–77.7%). It also exposed many more forecasts for
position comparison. On the jittery route, elapsed p95 increased 4.1%
(0.2–29.8%). Both 500 ms p99 intervals include zero and large slowdowns.
On the 20 ms relay p99 increased 27.7% (3.9–79.5%) and on the 80 ms
relay mean CPU rose 11.8% (2.3–23.5%). The machine was busy and wall
time limits changed which forecasts finished. These live timings warrant
a [matched replay comparison](#matched-replay-comparison).

## Four remote pilots

```sh
RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib t10_headless_authority -- --ignored --nocapture --test-threads=1
```

The authority starts with the first station reserved and nobody connected.
Four guests join at 500, 20, 80 and 180 ms with the same jitter and
datagram impairments as the matrix. Halfway through six seconds of
continuous stick inputs the first two paths swap delays. All pilots
release their sticks and select different throttle values. Every guest
must reach the host's exact bytes and cursor without a second checkpoint.
The server must execute exactly one fleet advance per committed tick.
`DEDICATED` reports the same six host and six guest work columns as
`LAN`, including startup and drain. This test runs the dedicated host
inside the relay harness. The [process tests](../../tests/headless_server.rs)
cover startup and connection to the actual executable.

## Four processes from two builds

The [example](../../examples/lan_loopback.rs) normally starts three
copies of itself. To check two builds on one computer, pass a local
path to the second example executable. Use the same physics revision,
catalogue and source on both sides. For example, with both Rust targets
installed on an Apple silicon Mac that can run Intel applications, use

```sh
cargo build --frozen --no-default-features --example lan_loopback
cargo build --frozen --no-default-features --example lan_loopback --target x86_64-apple-darwin
arm=target/debug/examples/lan_loopback
intel=target/x86_64-apple-darwin/debug/examples/lan_loopback
"$arm" --guest-bin "$intel"
"$intel" --guest-bin "$arm"
```

A second checkpoint marker after joining fails the test. Otherwise a
repair could mask a disagreement. Each run requires four unique pilots
on one verified tick at 10× after a unanimous increase and a unilateral
brake. This is a short loopback flight. Also compare the checksum column
in the [matched replay](#matched-replay-comparison) for longer flights
with contacts and engine restarts.

### Sustained manual flight

Set `ASTRAL_LAN_STEER_TICKS` to a count of at least 120 to exercise a full
burn and coast. This mode uses the same small orbital craft at all four
stations. It counts ticks after all pilots join and stays at 1×.

```sh
ASTRAL_LAN_STEER_TICKS=3100 "$arm" --guest-bin "$intel"
ASTRAL_LAN_STEER_TICKS=3100 "$intel" --guest-bin "$arm"
```

Each process sends at most one control per new verified tick. The pilots
alternate thrust and cutoff every 60 ticks. Between those commands they
vary roll and both analog axes. Polling can skip ticks, so command counts
can differ. Every pilot must see all four distinct throttle settings on
the verified fleet. After cutoff each pilot holds a distinctive roll and
analog combination until the exact input appears in its verified seat,
then releases it and waits for neutral before disabling SAS.

The host stops at the first boundary with all four SAS changes, zero
throttle and neutral axes. Each guest must verify that same tick. A
refusal, extra checkpoint, departure, missing engine command or timeout
fails the example. This test uses real scheduling on loopback. Use the
[checkpoint trace](#comparing-committed-states-between-builds) to compare
identical control streams without scheduling differences.

### Comparing committed states between builds

A combined forecast checksum can tell you that a flight differed. To
locate the first divergent tick, run identical controls on independent
copies of the writer without prediction or network repair. Use the same
source, stock catalogue and compiler settings. The three craft and
two through four pilots give nine rows per tick, including tick zero.
Each row contains the design, pilot count, tick, host checkpoint digest
and length in bytes.

On a Mac with both Rust targets installed, run the following from the
checkout. For separate machines, run the corresponding test on each,
then compare the two CSVs together.

```sh
export ASTRAL_LAN_TICKS=3000
cargo test --frozen --no-default-features --features server --lib lan_checkpoint_trace -- --ignored --nocapture --test-threads=1 > /tmp/arm.log 2>&1
cargo test --frozen --no-default-features --features server --target x86_64-apple-darwin --lib lan_checkpoint_trace -- --ignored --nocapture --test-threads=1 > /tmp/intel.log 2>&1
for build in arm intel; do
    sed -n 's/^.*COMMIT,//p' /tmp/$build.log > /tmp/$build.csv
    test "$(wc -l < /tmp/$build.csv)" -eq 27009 || exit 1
done
diff -u /tmp/arm.csv /tmp/intel.csv
```

The trace uses the throttle changes and stick samples from the
[matched replay](#matched-replay-comparison). It stamps each order
from the current authoritative state so a stale view cannot change the
workload. Matching digests cover these flights only. The live comparison
above also exercises the network, predicted controls and warp decisions.

### Shared solver cost in solo flight

The [model 387 fixes](../../tracker/50.md#trace-the-first-differing-checkpoint-across-cpu-architectures)
affect the shared flight equations. [Thirty paired runs](solo-replay.csv)
on the M3 Max with macOS 27.2.1 and rustc 1.95.0 compare b90f4309
(with just the recording model number updated to 385) to the same source with
the three solver changes. This predates the independent drag change in
cc4cec27. Use separate release builds and the same stock
catalogue. Each process records its own flights.

```sh
cargo build --frozen --release --no-default-features --example mission_replay
out=$(mktemp -d)
ASTRAL_STOCK_PARTS="$PWD/content/parts.toml" target/release/examples/mission_replay "$out" --cpu --record-only
```

Discard one warmup per build. Shuffle 15 pairs in each order with
Python `random.Random(5870)`. Sum the thread CPU nanoseconds in each
flight CSV, also retaining nearest-rank percentiles. Check that every
recording and physical event log repeats within a build. Compare each
candidate to its paired base, then take the median percentage change.
Resample whole pairs 10,000 times with replacement using
`random.Random(5073).choices`. Use ranks 250 and 9,750 for the interval.

For the lunar flight, thread CPU per tick changed by −6.0% (95% interval
−18.5% to +0.3%). The first 12,000 equal-length ticks changed by −1.3%
(−11.9% to +3.7%). The shorter encounter runs have wide intervals, with
the largest upper bound for total CPU in avoidance (+22.7%). The machine
was busy. These results leave small changes in solo cost unresolved.

## Reusing predictions

[Raw blocks](reuse.csv) from an Apple M3 Max, macOS 27.2.1, arm64,
rustc 1.95.0, Cargo release profile without default features. Both isolated
trees started from 0b4d6094 with the multiplayer and benchmark files from
df630a51. The candidate adds deferred hashing, recycling and a longer
history for small fleets. Run `python3 benchmarks/lan/compare.py benchmarks/lan/reuse.csv`
for all workloads and intervals. Each workload covers 10,800 measured
ticks per build. All confirmed images matched the writer and all 30 pairs
agreed on the forecast checksum sequences. The table reports elapsed p95
in ms and the median paired gain with its 95% bootstrap interval.

| Pilots | One way | Direct hints | Before | After | Gain |
|---:|---:|:---:|---:|---:|---:|
| 2 | 20 ms | off | 0.022 | 0.013 | 37.4% [34.7, 38.3] |
| 4 | 80 ms | off | 0.341 | 0.154 | 54.3% [53.6, 56.4] |
| 4 | 180 ms | off | 0.724 | 0.328 | 55.1% [53.1, 56.3] |
| 4 | 500 ms | off | 3.692 | 2.708 | 26.3% [25.4, 27.0] |
| 4 | 500 ms | on | 3.732 | 1.158 | 68.8% [68.3, 69.7] |

Across all 12 cases, paired p99 gains ranged from 9.8% to 46.6%. At
500 ms with four pilots and direct hints, the guest used 5,940 advances
per 360 forecasts, down from 11,880. With relay alone it still used 11,520.
The benchmark completes every forecast even if it takes several poll
budgets. It does not measure presentation smoothness or Internet play.

## Impaired rendezvous

```sh
RUSTC_WRAPPER= cargo test --frozen --release --no-default-features --lib t10_impaired_rendezvous -- --ignored --nocapture --test-threads=1
```

The [flight](../../src/lan/rendezvous.rs) starts with two, three or four
reserved stations at epoch 996 s, docking trainers on orbit, and the two
participating ports closing at 0.3 m/s. The same jitter and packet
impairments run at all four one-way delays. At 1,000 s P2 advances a private
copy to 1,060 s while P1 stays live. P1 gives a one-tick 20% throttle pulse
at 1,010 s and proposes a maneuver deadline at 1,060 s. Every guest votes
over TCP. The fleet stops at that epoch. P2 verifies the host's position,
which now differs from the private forecast. After resume both pilots arm
their ports and capture within 0.1 s of 1,080 s.

The run checks rejection of a pre-dock control, closes the visitor's sockets,
rejoins the same hull by ticket, rejects a neutral release from the previous
lease, undocks once and compares all final checkpoint bytes and cursors.
Topology advances exactly twice. The initial orbit and join tickets are a
test fixture. No flight state is reset or teleported after the first poll.

```text
T10,players,ms,capture_s,preview_m,vote_polls,max_m,error_s,lead_s,forward_s,backward_s,comparisons,repairs,tick,cursor,host_n,host_steps,host_cpu,host_p50,host_p95,host_p99,guest_n,guest_steps,guest_cpu,guest_p50,guest_p95,guest_p99,bytes_by_guest
```

Vote wait runs from the host's proposal through the final committed vote.
The maximum error in seconds compares the first prediction for each
control tick with the eventual authoritative epoch. Position comparisons
require equal epochs. Lead measures the largest simulated interval between
the displayed and verified states. Forward and backward measure the largest
simulation-time changes between guest views. Work columns use the same
units as the socket matrix and cover the full flight and drain. Each final
space-separated triple is TCP up / TCP down / incoming UDP bytes for a guest
in station order, including both connections for the returning visitor.

### Clock limits during warp

The following release runs use simulation revision 2b38121b with the
multiplayer adapter and tests from 04000d0d on the same M3 Max.
In the [rendezvous run](rendezvous.csv), all 12 flights
captured within one control tick of 1,080 s and stopped at 1,060 s before
the approach. The private coast missed the burn by 0.549 m. At four pilots
and 500 ms the vote took 100 polls (1.67 s). The visitor used 26,213 bytes
up and 483,740 down including rejoin. The other guests each received
302,253 TCP bytes and 177 UDP bytes. Guest polls took 169 µs at p95 and
510 µs at p99. The guest group ran 9,687 simulation advances in 8,330 polls.
At equal epochs the largest positional error was 0.094 m.

At that load, the first prediction's epoch error fell from 45.42 s to
0.50 s when predictions stopped at clock commands. With the physical
horizon limit the largest displayed lead fell from 43.85 s to 1.20 s.
The largest forward step was 5.83 simulated seconds when several 50×
ticks arrived together. An earlier run at e8bea4f7 moved back 0.05 s
on a peer transition. After the display hold fix, no displayed epoch
moved backward in 60,812 guest polls. These observations come from
individual loopback runs.

The [three-part craft](socket.csv) and [lunar stacks](lunar.csv)
each ran another 10,080 guest polls without a backward control tick or
checkpoint repair. Peak equal-epoch position errors were 2.19 m and
1.86 m respectively. With four pilots at 500 ms each way, p95 local input
lag was one poll for small craft and two for lunar stacks on both paths.
To reproduce the lunar workload, use the continuous control command
above with `ASTRAL_LAN_CRAFT=lunar` and `ASTRAL_LAN_PERIOD=1`.

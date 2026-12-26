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
The relay models transit delays and blocked delivery. It does not emulate
congestion control, path MTU, a bandwidth cap or a real Internet route.

The join sample sends SAS at the first verified view. Each `JOIN` row gives
the one-way delay, last rejected sequence and authoritative sequence.

The matrix uses a player host and one or three guests flying three-part
craft in orbit. The four-player jitter case also enables direct hints.
After 240 warmup polls including an SAS toggle, every guest changes the stick
at 15 Hz and alternates throttle at 1 Hz for 360 polls. Set
`ASTRAL_LAN_TICKS` to lengthen the measured interval. After 120 quiet polls
the host stops and each guest must drain to exactly the host's event cursor
and serialized checkpoint. Each `LAN` row contains these fields in order.

```text
LAN,players,ms,jitter,join_polls,end_crc,up,down,udp,backwards,behind,lag95,max_m,comparisons,repairs,host_n,host_steps,host_cpu,host_p50,host_p95,host_p99,guest_n,guest_steps,guest_cpu,guest_p50,guest_p95,guest_p99
```

- Byte counts cover the measured interval on the first guest's two TCP
  streams and incoming UDP before impairment, excluding network headers.
- Backwards counts guest polls where the visible prediction tick decreased.
  Behind sums tick deficits against each guest's estimated present. Lag is
  the 95th percentile poll count until a guest sees its own sequence or a
  later one, for inputs observed within the sample.
- Position error compares the first displayed forecast with the eventual
  committed ship positions at the same control tick and simulation time.
  The comparison count reports how often such a forecast was available.
  Repairs count transitions into checkpoint recovery.
- Host and pooled guest columns report poll count, total Session advances
  including discarded work, mean thread CPU ns per poll and the nearest-rank
  p50/p95/p99 elapsed ns. Timers include the game network poll, verification,
  correction and prediction. They exclude the relay, test observations,
  input generation, rendering and sleeping. The game still enforces replay
  budgets with the real clock, so host load affects results.

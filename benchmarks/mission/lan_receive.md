# Cooperative receive scratch (performance pass 9)

Baseline `7df9707ff307c88e64b5fa919520998fdd39ca2c` includes the already-delivered CRC improvements. This is an independent LAN transport change, not a new physics or frame-rate claim.

`Link::receive` had an unconditional 64 KiB stack initialization on each nonblocking poll. Release x86-64 disassembly shows the corresponding `memset` before the read, even for empty sockets. The candidate initializes one 64 KiB boxed scratch per host (shared sequentially across peers) or per guest. It still performs one read of the same maximum size with the same existing incoming limit, frame decoder, timeout and errors. Only the accepted prefix enters the owned incoming frame buffer, and the transferred scratch prefix is cleared immediately (no extra lasting copy of private hello/ticket data). This trades 64 KiB of resident storage per host/guest for eliminating repeated full clears; it is not a per-peer allocation at the host. There is no change to wire bytes, authentication or how a clock is validated.

## Actual entry path

On Linux x86-64, Rust 1.95, ordinary stock desktop release library with thin LTO, debug=1, match each baseline and candidate using the **same** `examples/lan_receive_perf.rs`. It binds real localhost TCP sockets through `Host::bind`, joins via `Guest::connect`, and measures the actual `Host::poll` / `Guest::poll` calls using the thread CPU clock. One and three guest configurations run 1,200 polls on ordinary parked stock designs; discard 200 warmups and verify every guest agrees with the host's tick at every poll. Guest CPU is the aggregate of all guests. No timing of setup, no deliberate sleep, no physical network. A fixed timestamp excludes keepalive/timeout variation. The session still executes ordinary game bookkeeping. This is a transport CPU microbenchmark using the real public entry points, not total game frame time.

### Running on asynchronous loopback sockets

The original Linux series below used the single-poll example at `519fe5a`. For an exact reproduction use that revision of the example in both builds. The current `cargo run --release --frozen --example lan_receive_perf` allows connection setup during the 200 warmup rounds. For each of the 1,000 measured ticks it holds the host fixed and polls only lagging guests until all have verified that tick. A guest that falls five seconds behind in wall time fails the run. Guest CPU includes all retry polls and excludes the yields between calls. Extra polls are reported on stderr. Keep those counts with the CSV and compare runs using the same polling method.

### Original Linux series

To reproduce, copy the example to the exact baseline worktree, compile the example with the same release settings in both worktrees, preserve both executables, then run interleaved under fixed CPU affinity. For this measurement the shared release library was built with `cargo build --frozen --release --lib -j1` and `CARGO_PROFILE_RELEASE_DEBUG=1` and each exact library was linked via `rustc --edition 2024 -O examples/lan_receive_perf.rs` and the matching dependency/native library paths. Run each under `taskset -c 5`. Keep each printed CSV line and alternate baseline-first/candidate-first for 12 independent paired blocks. Raw data includes an initial 5-pair series with visibly unstable absolute CPU timings (mixed regressions), 8 consecutive baseline-only controls, and the final 12-pair series, in chronological order. Do not hide those initial results.

Final 12-pair medians of per-process median/p95 (µs), and signs of per-block improvement:

| guests | measure | baseline | candidate | change | improved blocks |
|---|---|---:|---:|---:|---:|
| 1 | host median | 4.602 | 3.941 | −14.4% | 11/12 |
| 1 | host p95 | 5.308 | 4.607 | −13.2% | 11/12 |
| 1 | guest median | 3.540 | 2.844 | −19.7% | 12/12 |
| 1 | guest p95 | 3.646 | 2.935 | −19.5% | 11/12 |
| 3 | host median | 10.160 | 8.057 | −20.7% | 11/12 |
| 3 | host p95 | 13.054 | 8.913 | −31.7% | 10/12 |
| 3 | aggregate guest median | 14.462 | 12.674 | −12.4% | 11/12 |
| 3 | aggregate guest p95 | 16.660 | 13.245 | −20.5% | 10/12 |

The one-guest baseline-only median controls cover host 4.547–4.707 µs and guest 3.505–3.535 µs; one three-guest control visibly drifts. The final paired signs are substantially more consistent than the first series, but these tiny latencies remain frequency/scheduling-sensitive. This is a modest absolute saving (~0.7–2.1 µs per median polling round). See [`lan_receive_pairs.csv`](lan_receive_pairs.csv). Real LAN throughput, physical impaired links, macOS and Windows native timing remain unmeasured.

## Socket-only explanation

`ASTRAL_CPU=5 python3 benchmarks/mission/lan_receive_raw.py` extracts the exact prior implementation's Link methods and compares the scratch-only prototype in one release executable. The baseline's frame capacity is unchanged (512 KiB + 64). Every sample writes a patterned frame via an actual TCP socket (except empty polls), verifies all received bytes, and reports median and largest of seven block-average thread CPU costs after discarding the first block. `lan_receive_raw.txt` columns: pair, payload bytes, before median ns, before max block ns, after median ns, after max block ns. Median across five paired block medians: idle 938→262 ns (−72%, all five), 22 B 2,400→1,549 ns (−35%, four of five), 256 B 2,336→1,647 ns (−29%, all five), 16 KiB 3,039→2,449 ns (−19%, all five); 65,500 B 5,460→5,298 ns (−3%, mixed). Large full-buffer reads still clear their accepted bytes, so no strong large-transfer claim.

## Correctness verification

`cargo test --frozen --no-default-features --lib t10_ -- --include-ignored --skip installed_lan_join_checks_the_imported_joint_model --test-threads=1`: 26 passed (zero failures), including the new fragment/scratch oracle, existing loopback four-pilot reconnect and brake, stalled journal, malformed frames and exact verified-clock tests. The imported-catalogue fixture was not installed.

# Restarting a rigid scene

For a development comparison of a checkpoint restart and a live physics edit,
see the [thermal batch experiment](thermal/README.md).

Run `make headless` and read `target/headless/restart.txt`. To repeat just this
check with the locked dependencies already cached, use Rust and Cargo 1.95.0.

```sh
set -e
export RUSTC_WRAPPER=
export CARGO_TARGET_DIR="$(mktemp -d "${TMPDIR:-/tmp}/astral-explorers-restart.XXXXXXXX")"
/usr/bin/time -p cargo build --frozen --release --no-default-features --example checkpoint_restart
/usr/bin/time -p cargo build --frozen --release --no-default-features --example checkpoint_restart
probe="$CARGO_TARGET_DIR/release/examples/checkpoint_restart"
for i in 1 2 3 4 5 6 7 8 9 10; do "$probe"; done
/usr/bin/time -l "$probe"
```

The [first supervisor](../../examples/checkpoint_restart.rs) publishes the
initial state and a second checkpoint after the first of two strikes. It
exits with code 76 while holding the writer lock, one unpublished step later.
The successor opens the [store](../../src/checkpoint.rs) in the temporary
directory. It checks generation 2 against an independent uninterrupted run.
The 681-byte KMF v5 payload has a moving origin at 7.5 km/s near 150 Gm,
epoch 1000000000000.975000000 s and impact cursor 1. Three workers then run
sequentially using the recovered record.

1. A worker rejects a record with centimetres in the metres field, exits
   with code 65 and emits no state.
2. A worker advances privately, requests an impossible buffer capacity
   and exits with code 75 before publishing. This exercises recovery from
   a failed reservation without exhausting system memory.
3. A new worker returns the exact checkpoint and 20 further 10 ms records.
   The supervisor compares every byte against uninterrupted integration.
   The cursor advances to 2 on step 6 and stays there.

## Local baseline at `15c2e4e` (KMF v3)

Apple M3 Max, 14 logical CPUs, 36 GiB memory, arm64 macOS 27.2.1 (26B131).
The release build took 11.38 s with an empty target and 0.10 s on a repeat
with no edits. One separate macOS `time -l` run reported 2,244,608 bytes
maximum resident set size and 1,327,488 bytes peak memory footprint. These
observations do not measure combined parent and child memory.

`first_correct_us` starts just before launching the replacement and stops
when the supervisor has read and checked the first full record. Ten runs
took 2048, 1813, 1668, 1990, 1785, 1822, 1787, 1779, 1729 and 1899 µs
(median 1800 µs). Build time, disk operations, the two failed workers,
later steps and rendering are excluded. The timing is informational. The
check requires exact records and exit statuses on every run.

`cargo test --locked --lib checkpoint::tests` exercises competing writers,
rewinds, wrong revisions, interrupted writes and damaged slots. Each worker
constructs the same rigid scene. Editor state, full flight saves, first
rendered frame and long-run memory across edits remain separate checks.

## Checksum cost

Compare hardware and portable KMS checksum paths on the M3 Max. Use the
default macOS arm64 target and a second build without its CRC feature.

```sh
RUSTC_WRAPPER= cargo test --frozen --release --lib checkpoint::tests -- --include-ignored --nocapture
RUSTC_WRAPPER= RUSTFLAGS=-Ctarget-feature=-crc cargo test --frozen --release --lib checkpoint::tests -- --include-ignored --nocapture
```

Both builds passed the eight selected tests, including CRC-32 reference
values from zlib for all possible tail lengths. Over 10,000 checks of one
15,226-byte paired track record, the portable path took 104.71 µs median
and 122.83 µs p95. The hardware path took 1.58 µs median and 1.63 µs p95.
These times exclude serialization, slot I/O and synchronization.

## Track rendering

Build the desktop game and compare one neutral frame on the two sides
of a process exit. Use the same physical content and graphics settings.
Neither command needs an interactive window or an existing save.

```sh
set -e
RUSTC_WRAPPER= cargo build --frozen --release --bin astral-explorers
dir="$(mktemp -d "${TMPDIR:-/tmp}/astral-explorers-test-track.XXXXXXXX")"
target/release/astral-explorers --capture "$dir/first.png" track 8.6 pair --save "$dir/run"
target/release/astral-explorers --capture "$dir/resumed.png" track resume "$dir/run"
cmp "$dir/first.png" "$dir/resumed.png"
```

On the M3 Max both commands reported generation 1, tick 516, time 8.6 s,
impact cursor 527, topology revisions [1, 1] and both links disconnected.
The 15,910-byte KMS slot includes the view and driver state. Both 1440 × 900
Metal PNGs matched byte for byte. `cargo test --frozen --bin astral-explorers drive::`
also checks different camera angles and zoom, four lanes, stale authority,
a same-size unit change and 13 more control samples.

## Live track reloads

Run the menu's [worker handoff test](../../src/track_files.rs) by itself to
keep the other tests out of the resident memory readings.

```sh
RUSTC_WRAPPER= cargo test --frozen --release --bin astral-explorers t09_live_track_reloads -- --ignored --nocapture --test-threads=1
```

The test alternates the paired course at 2.78 and 8.60 s for 100 loads.
It writes the next local slot before starting the timer. On each exchange it
checks both poses, driver links and session, then asks the new worker for a
fresh checkpoint and compares every byte with the input. This last check
also covers contact history, detached wheels, impact cursor and camera.

On the M3 Max, one release run gave the following durations in microseconds
using the nearest rank for each percentile.

| Work | Median | p95 | p99 | Maximum |
|---|---:|---:|---:|---:|
| Request on the editor thread | 18.21 | 35.38 | 57.17 | 58.71 |
| Accept and retire on the editor thread | 2.92 | 6.63 | 12.83 | 29.83 |
| Whole load including both, file read, validation and worker startup | 184.63 | 275.46 | 302.13 | 319.96 |

The test polls with a yield between attempts. It excludes wait for the
next draw, Metal, disk writes and the extra verification request. The OS
could cache these reads. Mach resident size was 8,585,216 bytes before the
loop, 9,519,104 after 20, 9,551,872 after 100 and at most 9,584,640 in
post-load samples. These are process samples at the end of each iteration.
Transient allocations between samples can be higher. A repeat observed a
whole-load p99 of 936.38 µs with a maximum of 965.04 µs and 9,601,024 bytes
resident at the end. To extend the loop, set `ASTRAL_EXPLORERS_RELOADS=1000`.

In a 1,000-load run, all 1,000 checkpoints matched. Whole load p95, p99
and maximum rose to 1.815, 7.274 and 15.821 ms. Acceptance took 0.013,
0.024 and 2.248 ms respectively. The request maximum was 0.721 ms.
Resident size after 100, 500 and 1,000 loads was 9,486,336, 9,732,096
and 9,715,712 bytes. The largest sample was 9,797,632 bytes.

## First correct Metal frame

The [track supervisor](../../examples/track_restart.rs) starts a fresh
desktop process per frame. The checker itself can build without desktop
features. Run on macOS with a Metal device.

```sh
set -e
export RUSTC_WRAPPER=
/usr/bin/time -p cargo build --frozen --release --bin astral-explorers
/usr/bin/time -p cargo build --frozen --release --bin astral-explorers
codesign --verify --verbose target/release/astral-explorers
cargo build --frozen --release --no-default-features --example track_restart
target/release/examples/track_restart target/release/astral-explorers 100 >target/track-restarts.csv
```

Summarize the resulting CSV offline, including a one-restart run:

```sh
python3 benchmarks/restart/summary.py target/track-restarts.csv
```

The parser requires contiguous restart IDs beginning at 1, nonnegative
readiness no later than process exit, positive sampled resident bytes and
literal boolean exact flags. Its peak is the largest reported completion
sample, not process-lifetime peak RSS.

The first process saves and renders the paired course at 8.6 s. The
supervisor drives a second course directly, releasing each pilot on wheel
loss. It requires the entire KTR record to match. It publishes a same-width
centimetre substitution with a fresh outer checksum in a separate directory.
The game must exit with status 1 before any frame or PNG. A truncated next
slot stays in the real store throughout the timed restarts. Every restart
must report generation 1, tick 516, 8.600000000 s, impact cursor 527,
two changed topologies and both links down.

The timer starts immediately before process launch. The game reports
completion after the GPU wait, before readback. Only qualifying images
count. Times include startup, checkpoint recovery, pipeline setup, rendering
and the report reaching the supervisor. Exit times also include BGRA
transfer and PNG encoding. Neither includes building or presentation.

On the same M3 Max, 100/100 fresh processes matched all 5,184,000 BGRA
bytes and every PNG byte at 1440 × 900 with 4× MSAA. Nearest ranks follow.

| Metric | Median | p95 | p99 | Maximum |
|---|---:|---:|---:|---:|
| First correct frame (ms) | 117.077 | 124.227 | 127.705 | 129.599 |
| Exit (ms) | 157.073 | 164.725 | 169.322 | 170.063 |
| Resident bytes at completion | 45,957,120 | 46,186,496 | 47,022,080 | 47,120,384 |

A separate `/usr/bin/time -l` run of the normal resume capture above
reported 63,979,520 bytes maximum RSS and 497,009,408 bytes peak memory
footprint. The OS metrics overlap. Do not sum them.

Builds used Rust 1.95.0, the release profile and a fresh source tree at
`e431a76` with the offscreen completion marker. An empty target took 21.40 s,
an unchanged build 0.13 s, and adding raw readback to the native host and
relinking took 19.32 s. The linker supplied the executable signature.
`codesign --verify --verbose` took 0.01 s. This measures local executable
builds. Distribution signing and optional code swaps are outside this test.

**Image repeatability.** An earlier exact comparison stopped on restart
53. Two of 200 identical captures of the same saved state reproduced the
same blue-channel difference, 61 versus 60 at (870, 628). The checker
reports exact pixel and file equality separately. It accepts at most one
level of error in a single RGB byte over the entire frame and prints the
location and values. It requires exact alpha and simulation state.
`cargo test --frozen --no-default-features --example track_restart`
exercises the bounds, including a second changed channel.

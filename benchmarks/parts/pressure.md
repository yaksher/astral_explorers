# Fuel scheduling under changing pressure

The [catalogue](../../src/craft/catalog/isp.rs) computes the cubic Hermite
coefficients once when loading each pressure curve. The per-key storage
on this machine stays at 40 bytes. Sampling still returns the exact values
at the keys and holds the last value beyond the last pressure.

[Routing](../../src/craft/routing.rs) evaluates specific impulse at a
single ambient pressure for each burn schedule. Repeated stock motors
can reuse the last result. Designed nozzles keep their own curves and
mixtures. Each valve still applies its own setting, damage and feed limits.

The scheduler checks the catalogue’s airbreathing flag before asking for
a turbine or propeller calculation. Ion motors still shut down in air.
At zero throttle, an intact bank without solid motors or reaction
commands can emit an empty schedule directly. Separated hardware and
gaps in the inventory use the ordinary slot mapping.

## Results

The first column of times shows the median per-process p95 in nanoseconds
before and after the change. The next two columns give median paired
changes with 95% bootstrap intervals.

| Design and operation | p95 CPU (ns) | Change in p95 | Change in p99 |
|---|---:|---:|---:|
| lander, pressure sweep | 96 → 94 | −3.08% [−3.23, −2.08] | −2.09% [−3.12, −1.06] |
| kestrel, pressure sweep | 355 → 330 | −6.69% [−7.20, −6.40] | −6.92% [−7.96, −6.36] |
| saturn, pressure sweep | 330 → 323 | −2.13% [−2.48, −1.78] | −2.48% [−3.11, −1.71] |
| jet, pressure sweep | 120 → 106 | −10.04% [−11.57, −8.19] | −9.92% [−11.44, −7.60] |
| shared, pressure sweep | 7724 → 5626 | −27.14% [−27.71, −26.36] | −26.94% [−27.89, −25.40] |
| private, pressure sweep | 7709 → 6601 | −15.04% [−15.61, −14.59] | −14.80% [−15.61, −14.17] |
| linked, pressure sweep | 7356 → 6750 | −9.40% [−10.21, −8.64] | −8.68% [−9.43, −7.46] |
| restored, pressure sweep | 7710.5 → 7126 | −7.57% [−8.37, −6.92] | −7.95% [−8.75, −7.10] |
| lander, fixed pressure | 87 → 91 | +2.29% [+1.16, +3.49] | +2.15% [+0.77, +3.39] |
| shared, fixed pressure | 7883 → 5648 | −27.96% [−28.61, −27.28] | −26.17% [−27.05, −25.13] |
| private, fixed pressure | 7864.5 → 6603 | −16.61% [−17.28, −15.88] | −16.38% [−17.53, −15.43] |
| lander, forecast | 201 → 204.5 | +1.75% [+1.00, +2.94] | +2.05% [+0.94, +3.42] |
| shared, idle | 746 → 604 | −18.94% [−20.24, −17.71] | −19.80% [−22.06, −17.97] |
| private, idle | 736 → 612 | −17.40% [−18.80, −16.05] | −16.89% [−18.67, −15.03] |
| isolated, released after cut | 5541 → 5458 | −1.97% [−2.81, −0.78] | −0.79% [−3.02, +1.12] |

Across the 36 workloads all 12,960 comparisons matched for output and
work. The two large stock banks cleared the [10% p95 target](../../design/validation.md#when-to-adopt-a-faster-path)
during the pressure sweep, at fixed pressure and at idle. The smaller
banks and the custom designs saw more modest gains in the sweep. The
three-part lander lost a few nanoseconds at fixed pressure. Its forecast
had the highest p99 upper bound at +3.42%, below the 5% limit.

Keep the loaded curves and the scheduler changes together. With just
the scheduler changes, the [300-pair trial](#earlier-trials) missed the
p99 limit on the three-part lander.

## Workloads

The [diagnostic](../../src/craft/routing/performance.rs) runs three tests in
each release process. All measurements use the same M3 Max, macOS 27.2.1
and Rust 1.95.0 for arm64. The [collector](paired.py) shuffles 360 process pairs
with each build going first 180 times. The [analysis](assembly.md#method)
uses nearest-rank percentiles over 101 thread CPU batch averages in each
process. The interval is for the median of paired changes, resampled
10,000 times by process pair. Positive changes mean more CPU time.
The host was under concurrent load. Each build ran at least 181,800
timed calls per workload. The paired median can differ
substantially from the ratio of the two separate medians.

The pressure test requests 80% main throttle. The pressure sequence
goes from 1 atm to vacuum, back to 1 atm, then to 5 atm. Each batch
contains a whole number of 16-call sweeps on one fixed inventory.
It sets the inlet to still air before each call. The fingerprint covers
thrust, mass flow, axis, usable mass, first cutoff, every output and every
draw rate at all 16 points. The warm-up and fingerprint are outside the
timed loop.

The shared bank has 512 parts, with 30 rings of eight Pico engines. The
502-part bank has 20 rings of eight engines on private feeds. The linked
case assigns each ring of the shared bank a different custom design,
varying chamber pressure from 60 through 89 bar. The restored case
round-trips the loaded inventory through the same binary serializer used
for checkpoints. Restored nozzle curves hold equal data in separate
allocations. The two cases must produce identical fingerprints.

The other tests cover [fixed-pressure burns, idle feeds and forecasts](assembly.md#method)
and [the first burn after a connection breaks](cuts.md#workloads).
The collector compares work counts and fingerprints before reporting
performance. These are scheduling measurements. They exclude catalogue loading, assembly,
checkpoint decoding, vehicle dynamics, rendering and presentation.

## Earlier trials

- [Sampling both types of nozzle](pressure/shared.patch.gz) by pointer
  identity helped the linked bank by 6.23% at p95. The restored bank took
  5.71% more at p95 and 5.82% more at p99 [4.06, 8.95]. Every restored
  custom engine had to miss the lookup. See the
  [first 90 pairs](pressure/shared.csv.gz).
- [Sampling catalogue entries only](pressure/stock.patch.gz) and skipping
  empty inlet contributions brought the restored change to −2.88% at p95.
  Fixed-pressure p95 fell 24.29% for shared and 13.38% for private feeds,
  but rose from 86 to 92 ns for the lander. Its p99 increased by 6.17%
  [4.65, 7.65]. See the [second 90 pairs](pressure/stock.csv.gz).
- [Separating the inlet calculation](pressure/inlet.patch.gz) also let
  the scheduler take the last connected slot as the inventory extent.
  The shared and private pressure sweeps took 27.57% and 14.78% less
  time at p95. Several controls had wide intervals under concurrent
  system load. The idle private bank's p99 changed by +4.84%
  [−1.60, +11.08]. See the [third 90 pairs](pressure/inlet.csv.gz).
- [Walking the sites and tanks in lockstep](pressure/lines.patch.gz)
  and separating idle construction reduced the pressure sweep on shared
  feeds, but lander p99 rose by 23.47% [21.81, 25.34] at fixed pressure.
  See [180 pairs](pressure/lines.csv.gz).
- [Bypassing the network on intact coasts](pressure/coast.patch.gz) cut
  idle p95 by 19.07% on the shared bank. The lander under power still
  took 4.44% longer at p99 [2.62, 7.23], while the isolated fragment’s
  upper bound reached +6.01%. See [180 pairs](pressure/coast.csv.gz).
- [Leaving airbreather performance intact](pressure/bypass.patch.gz) and
  skipping full inlet calculations for rockets cut shared and private
  pressure-sweep p95 by 27.34% and 15.69%. Fixed-pressure lander p99
  increased from 100 to 106 ns, +5.64% [+3.59, +7.74]. See
  [300 pairs](pressure/bypass.csv.gz).
- [Assigning the full rate to a sole source](pressure/source.patch.gz)
  and comparing tank priorities once saved 27.84% on shared feeds and
  16.35% on private feeds across pressures. Fixed-pressure lander p99
  rose by 10.06% [+8.89, +10.99]. Isolated fragment p99 rose by 5.71%
  [+3.45, +8.23]. See [240 pairs](pressure/source.csv.gz).

Two other nine-pair pilots changed the calling convention for direct
throttle or grouped all draw assignments at one return. Both still
showed slower lander burns, so neither advanced to a full comparison.

The controls used the same executable. The trials ran in separate sessions,
so compare paired changes within a session.

## Reproduce

Summarize the [raw samples](pressure.csv.gz) or run the diagnostic alone.

```sh
python3 -B benchmarks/parts/test_paired.py
python3 -B benchmarks/parts/paired.py benchmarks/parts/pressure.csv.gz --suite pressure --pairs 360
cargo test --frozen --release --no-default-features --lib routing_pressure_timing \
    -- --ignored --nocapture --test-threads=1
```

For a controlled comparison, build both executables with the same tests
and the same dependencies. The control takes its production routing and curve code
from `93c735ed`. The two builds share all code from the first test helper
to the end of the routing file. Exclude the independent spline test
added after timing, so the two builds contain the same tests.

```sh
set -eu
export RUSTC_WRAPPER=
work="$(mktemp -d)"
revision="$(git log -1 --diff-filter=A --format=%H -- benchmarks/parts/pressure.csv.gz)"
for build in before after; do
    tree="$work/$build"
    mkdir "$tree"
    git archive 93c735ed | tar -x -C "$tree"
    git archive "$revision" src/craft/routing.rs src/craft/routing/performance.rs | tar -x -C "$tree"
    if [ "$build" = before ]; then
        git show 93c735ed:src/craft/routing.rs > "$work/original.rs"
        python3 - "$work/original.rs" "$tree/src/craft/routing.rs" <<'PY'
from pathlib import Path
import sys
original, source = map(Path, sys.argv[1:])
marker = "/// Independent mass-flow reference"
a, b = original.read_text(), source.read_text()
source.write_text(a[:a.index(marker)] + b[b.index(marker):])
PY
    else
        git show "$revision":src/craft/catalog/isp.rs | sed '/^#\[cfg(test)\]/,$d' | sed '$d' > "$tree/src/craft/catalog/isp.rs"
    fi
    CARGO_TARGET_DIR="$tree/target" cargo test --release --frozen --no-default-features \
        --manifest-path "$tree/Cargo.toml" --lib --no-run --message-format=json > "$tree/build.json"
    python3 -c 'import json, shutil, sys
for line in sys.stdin:
    item = json.loads(line)
    if item.get("executable") and item["target"]["name"] == "astral_explorers":
        shutil.copy(item["executable"], sys.argv[1])
        break
else:
    raise SystemExit("missing library test binary")' "$work/$build-feed" < "$tree/build.json"
done
python3 -B benchmarks/parts/paired.py "$work/pressure.csv.gz" --pairs 360 \
    --collect-pressure "$work/before-feed" "$work/after-feed"
```

To rebuild an earlier candidate, copy the prepared `before` sources to a
fresh directory and apply the corresponding patch there before compiling.
For example, run `gzip -dc benchmarks/parts/pressure/stock.patch.gz | git -C "$tree" apply -`
from the repository with `tree` pointing to that fresh copy.
Each trial archive uses the same report command with its own pair count.
Specifying both the suite and pair count also detects an archive reduced
to its cut rows or missing one or more complete pairs at the end.

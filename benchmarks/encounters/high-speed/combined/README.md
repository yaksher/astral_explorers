# Reproduce the combined run

Use Python 3.10+ and a fresh output directory on the same host for each
series. Here Python was `/opt/homebrew/bin/python3` (3.15.2). Xcode's
Python 3.9 fails on the audit type annotations. From the repository root
on the integrated branch, with no catalogue overrides, use

```sh
d="$PWD/benchmarks/encounters/high-speed"
o="$PWD/target/fast-integration"
g="$o/geometry"
py=/opt/homebrew/bin/python3
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true
unset CARGO_TARGET_DIR
PYTHON="$py" bash "$d/combined/build.sh" "$o"
```

This exports separate stock and combined source and Cargo targets for
each executable. Check the four Cargo JSON logs. Their example artifacts
must have `fresh: false`, optimization 3 and no enabled features.
The [fixture extractor](../work/fixture.py) adds only the two setup
functions, their extent helper and an example to the supplemental
exports. The Saturn builds have no instrumentation. The script verifies
Mach-O `respond_row` code ranges with [identity.py](../split/identity.py).
Check both combined dependency files and binaries for
`src/terrain/edits/neighborhood.rs` and its absence in stock.
The [recorded identities](identity.csv) include executable and two code
hashes. Relinking can change hashes. Within a series, keep all four
binaries unchanged between cold traces and timing.

## Correctness

```sh
"$py" -B "$d/combined/capture.py" collect "$g"
"$py" -B "$d/ground/summarize.py" "$g/ground"
diff -ru "$d/ground/reports" "$g/ground/reports"
"$py" -B "$d/checks/audit.py" --out "$g/audit" \
    "$g"/pair/pair-* "$g"/pair/tank-* "$g"/ground/observed/ground-*
"$py" -B "$d/checks/witnesses.py" "$g/audit" \
    "$g"/pair/pair-* "$g"/pair/tank-* "$g"/ground/observed/ground-*
"$py" -B "$d/combined/capture.py" deadlines "$g"
"$py" -B "$d/checks/deadline/check.py" --report "$g/audit" \
    --pack "$g/pair" "$g/interval" --evidence "$g/bounds"
cmp "$d/checks/deadline/bounds.csv" "$g/bounds/bounds.csv"
for x in motion poses; do
    gzip -dc "$g/bounds/$x.csv.gz" > "$g/$x.csv"
    gzip -dc "$d/checks/deadline/$x.csv.gz" | cmp "$g/$x.csv" -
done
(
    cd "$d/checks" && "$py" -B -m unittest -v &&
    "$py" -B deadline/check.py &&
    "$py" -B deadline/check.py --report baseline --evidence deadline/stock
    for target in baseline split-v1 split-v2; do
        "$py" -B witnesses.py "$target"
    done
)
```

`collect` runs the unchanged natural-step fixtures on one, two, four
and five physics workers, then the separate observer copies with one
worker. These test binaries use optimization level zero and contain no
timing data. `deadlines` builds a fourth private copy at d42d1452 to
observe the accepted motion interval independently. It rejects a change
in any of the 96 [ground](../checks/baseline/inputs.csv) and
[pair](../checks/split-v2/inputs.csv) input hashes or the
[coefficient hashes](../checks/deadline/links.csv). Two clear controls
have no deadline and the dry grazing pair uses its analytic coast.
`verify` repeats those comparisons without a build. The first 1,422 lines
of `src/transient.rs` match the audited guard SHA-256
`072bad18b91447d236dac093d6be746944c899893e03fcd137c67652c953c285`.
Two appended tests explain the different whole-file hash. The motion
comparison and recomputed bounds above are the basis for transferring
the deadline result.

### Release cross-check

Use a separate Cargo target. With the same variables as above,
run from the integrated checkout containing the regenerated fixtures.

```sh
export CARGO_TARGET_DIR="$o/release-validation"
cargo test --release --frozen --no-default-features --lib --tests -- --test-threads=1
cargo test --release --frozen --no-default-features --lib --no-run \
    --message-format=json-render-diagnostics > "$o/headless-artifacts.jsonl"
"$py" -B "$d/combined/capture.py" release "$g"
unset CARGO_TARGET_DIR
```

The release control prints the selected test executable and its
SHA-256. Here it was
`873a0bd3e8e300e7e3b7f864e2bb230c5fc4c8d4d6812741945197b9b6d9db81`.
At each of the four worker counts, all 620 pair steps, eight ground
tick tables and 147 serialized ground checkpoints matched the plain
unoptimized run. Those same plain records match the instrumented
ones. This tests publication equivalence. Internal poses and interval
coefficients were captured only in the untimed observer builds.
The observer report also reproduces all 22 summary rows, 190 requested
epochs and 89 witness rows after dropping unused columns from the
mixed table.

## Timing

Use an exclusive window. Check for competing compilers or simulations
and sustained CPU pressure before starting. Never time the test or
observer binaries. After `build.sh` has checked trace equality, run

```sh
top -l 4 -n 21 -o cpu -stats pid,command,cpu,time
"$py" -B "$d/combined/measure.py" time "$o/report" "$o/bin"
"$py" -B "$d/combined/measure.py" identity "$o/bin" | cmp "$o/report/identity.csv" -
"$py" -B "$d/combined/measure.py" report "$o/report" "$o/reduced"
```

To reproduce the tables without compiling or timing, replace
`"$o/report"` in the last command with [raw.zip](raw.zip). Compare
`blocks.csv`, `effects.csv` and `summary.csv`. The archive includes
the cold traces, process order, raw clocks, work fields and stderr.
All 1,013 entries were checked against the run directory. The archive
SHA-256 is `d64360cc84aa7fa1aa13e10e2ed96f9f7879595f173efda32819dda101f57626`.
On separate copies the checks rejected a changed digest in
`combined-2-500.csv`, a removed final tick and a mismatched first
trial count in both `01-250-stock.csv` and `01-small-combined.csv`.
The full private output tree also retains Cargo logs, host preflight
samples, separate test exports, geometry and replay logs.

The [schedule](../stencil/run.py) uses seed 0x23FA57. It shuffles
workload order per block and independently balances arm order for
each workload. Block zero is an excluded warm-up. Each of the 60
measured blocks contains both arms for both parked speeds, flight
and a supplemental process with two repetitions per small case.
Saturn uses four physics workers and supplemental uses one. Within
each process take nearest-rank p95 and p99 over complete trajectories.
Small cases use the median over two repeats for each metric and sum
misses over both. Their three to five ticks make both percentiles
equal to the peak. The summary keeps the absolute worst observed step
and its zero-based index separately. Each interval is the marginal
2.5–97.5 percentile range over 10,000 paired block bootstrap medians
using the [existing rank sampler](../stencil/analyze.py). Savings are
the median of 100 × (1 − combined / stock) per block. Miss counts
use paired differences. No pooled workload scores or tick resampling.

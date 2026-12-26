# Fuel delivery after a structural break

A second seam may hold the craft together after a fitting breaks. Only
surviving original fittings within the same open fuel network can carry
propellant. The [feed solver](../../src/craft/routing.rs) used to relabel
every site on each merge. The new implementation joins the two roots,
keeping the parent's label, and writes each final label once.

## Results

On an M3 Max with Rust 1.95.0 in release mode, 90 randomized process
pairs produced identical fingerprints on all five designs. Median
per-process p95 CPU time in microseconds for the rebuild and next burn
fell by 76–81% on the large banks with surviving fittings.

| Design | Craft before → after (µs) | Paired change [95% interval] | Fragment before → after (µs) | Paired change [95% interval] |
|---|---:|---:|---:|---:|
| Kestrel | 0.463 → 0.426 | −8.17% [−9.39, −6.74] | 0.433 → 0.405 | −7.24% [−7.91, −6.25] |
| Saturn | 0.406 → 0.353 | −12.99% [−13.99, −12.37] | 0.376 → 0.335 | −10.74% [−11.13, −9.72] |
| 512 parts, shared | 53.417 → 10.508 | −80.36% [−80.74, −80.00] | 55.046 → 10.354 | −80.89% [−81.25, −80.78] |
| 502 parts, private | 36.521 → 8.796 | −76.11% [−76.31, −75.69] | 37.954 → 8.941 | −76.16% [−76.55, −75.86] |
| 512 parts, isolated | 5.116 → 4.866 | −4.93% [−5.99, −4.09] | 5.625 → 5.416 | −3.43% [−5.08, −1.90] |

Kestrel and the fully isolated craft gained less than 10%. In an earlier
30-pair trial, always building and flattening the tree increased p99 for
the isolated fragment by 12.38%. Skipping allocation when no paths survive
and writing roots directly brought that change to −3.61% [−8.43, +0.07].
All p99 upper bounds were below the 5% regression limit on this machine.
The timing covers feed reconstruction on a structural break. Ordinary
flight steps and whole frames have different costs.

## Workloads

The [release diagnostic](../../src/craft/routing/performance.rs) takes the
pad attachments of Kestrel, Saturn and two banks of radial engines. It
removes fittings whose child slot is 1 modulo 13. A fifth case severs all
attachments on the shared 512-part design. Each measurement includes
rebuilding circuits and scheduling a burn at 80% throttle and 0.5 atm.
The retained craft computes a pulse. The detached body also applies its
damage array and stores the outputs and rates. Repeated calls use the
same surviving edges. Once a connection has been severed it stays closed.

The fingerprint covers the serialized inventories and networks, the
fragment's per-motor state, and the craft's flow, thrust, axis, cutoff,
usable fuel, outputs and draw rates. The timed calls exclude structural
failure detection, construction of the edge list, cloning and hashing.
Each process records 101 batch averages per case, with at least 5 calls
per batch. See the [paired analysis](assembly.md#method) for intervals.

## Reproduce

Read the [recorded CPU times](cuts.csv.gz) with
`python3 -B benchmarks/parts/paired.py benchmarks/parts/cuts.csv.gz`.
To repeat the comparison, run from a checkout containing this report.

```sh
set -eu
export RUSTC_WRAPPER=
work="$(mktemp -d)"
candidate="$(git log -1 --diff-filter=A --format=%H -- benchmarks/parts/cuts.csv.gz)"
for build in before after; do
    mkdir "$work/$build"
    git archive 5c9ed024 | tar -x -C "$work/$build"
    git archive "$candidate" src/craft/routing/performance.rs | tar -x -C "$work/$build"
    if [ "$build" = after ]; then
        git archive "$candidate" src/craft/routing.rs | tar -x -C "$work/$build"
    fi
    (
        cd "$work/$build"
        export CARGO_TARGET_DIR="$PWD/target"
        cargo test --release --frozen --no-default-features --lib --no-run --message-format=json >build.json
        python3 -c 'import json, shutil, sys
for line in sys.stdin:
    item = json.loads(line)
    if item.get("executable") and item["target"]["name"] == "astral_explorers":
        shutil.copy(item["executable"], sys.argv[1])
        break
else:
    raise SystemExit("missing library test binary")' "$work/$build-feed" <build.json
    )
done
python3 -B benchmarks/parts/test_paired.py
python3 -B benchmarks/parts/paired.py "$work/cuts.csv.gz" --pairs 90 --collect-cuts \
    "$work/before-feed" "$work/after-feed"
```

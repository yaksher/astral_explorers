# Terrain snapshot pilot on hold

**23-skid-pilot · 31 December 2026 · Zero timed launches.** All three
reservations ended before launch 0. The four scored CPU idle samples
must each reach 85%. The first reading from the host tool is excluded.
The [three preflight hashes](attempts.sha256) identify the original logs.

| Attempt | UTC | Scored idle (%) | Result |
|---|---|---|---|
| 1 | 19:44:06–11 | 68.46, 66.40, 69.17, 72.45 | Four misses |
| 2 | 19:51:17–22 | 63.30, 69.30, 65.30, 67.96 | Four misses |
| 3 | 20:02:09–14 | 80.60, 84.22, 86.91, 80.54 | Three misses |

For attempt 3 the shared lock was acquired at 20:01:33 UTC.
After explicit clearance, the [reservation guard](../skid-copy/reserve.py)
verified the release pins, signatures, harness, patch, order, free space,
AC power and thermal status. The indexer `mds_stores` reported 94.4%
CPU at the end of the sample. The lock was released at 20:02:14 UTC.
Only the preflight log was created. There was no postflight or rerun.

## Resume from launch 0

Keep the original [plan](../skid-copy/PLAN.md) at `5f1f2d3a`, its
[order](../skid-copy/order.csv) `378108b7`, stock and paged
[release pins](../skid-copy/pins.sha256) `060dfbf6` and `140c69c1`,
driver `b0704d7a` and [storage delta](../skid-copy/pages.patch)
`67967b81`. These use the dry crater change `525f8ccf` on model 457.
Use the guard from `9e99325a`. Do not rebuild or change the idle test.

The 28 [unclocked release controls](../skid-copy/release.csv) matched
11,284 calls per arm and worker setting across one and four workers,
including the 480 slow requests. The offline join from `c2741b2c`
matched 10,804 calls per arm at four workers across both schedules for
500, 250 and fly. Its `release-check.csv` and `storage.csv` reproduced
byte for byte. The slow control has no query trace. Common fly remains
a correctness check only.

From the checkout holding the original pins, set `q` to the reviewed
`benchmarks/encounters/skid-cost` directory at `c2741b2c`. Choose a
fresh output directory. These checks use recorded inputs only.

```sh
set -eu
d=benchmarks/encounters/skid-copy
p=benchmarks/encounters/skid-pilot
x=dist/23-skid-copy
out=$(mktemp -d dist/23-skid-pilot/recheck.XXXXXXXX)
(cd "$x" && shasum -a 256 -c "../../$p/attempts.sha256" "../../$d/pins.sha256")
python3.14 -B "$d/series.py" order | cmp - "$d/order.csv"
python3.14 -B "$d/verify.py" "$out/release.csv"
cmp "$out/release.csv" "$d/release.csv"
python3.14 -B "$d/test_reduce.py"
python3.14 -B "$q/test_exposure.py"
python3.14 -B "$q/exposure.py" . "$out/checked"
cmp "$out/checked/release-check.csv" "$q/release-check.csv"
cmp "$out/checked/storage.csv" "$q/storage.csv"
test ! -e "$x/series"
```

Preserve `preflight1`, `preflight2` and `preflight3`. Wait for a new
authorized reservation and a quiet host. Follow the [lock and explicit
clearance procedure](../skid-copy/#reuse-the-frozen-pins). The full
72-launch run still has a 180 s cap. Retain all launch IDs, stalls,
retries and both host checks. Only after a qualified run and release
of the lock, run the frozen reductions.

```sh
python3.14 -B "$d/reduce.py" "$out/results"
python3.14 -B "$q/exposure.py" . "$out/joined" --released "$x/series/runs"
```

Charge every retry to its original target. Keep physics, publication
and their combined time separate from retained survey, mesh, TER
encode and restore. The [allocation results](../skid-copy/#sharing-pages-and-buckets)
measure requested bytes. Elapsed costs, hot targets, stall tails,
resident memory and displayed frame performance remain unmeasured.
The storage patch stays offline.

# Third desktop writer availability check

On 2026-12-31 at 21:08:53 UTC the first sample flagged a process using
at least 85% of one logical CPU. The first five samples all flagged this
condition. We abandoned the single check on outside load, before the
90-second cap. **No lock was taken and zero of 34 writer launches ran.**
There was no whole-machine idle screen, execution preflight, postflight
or retry. Wall drift and delivery costs remain unmeasured.

The [complete queue log](queue.txt) contains eleven samples. The
supervisor requested termination on the first interruption. The
read-only logger continued sampling during shutdown. We released the
host hold and stopped that logger by matching its PID, parent, command
and worktree at 21:09:27 UTC. Later rows include the shutdown period and
cannot qualify a reservation. Seven samples in all flagged high process
load. The queue retains no process names. No sample flagged indexing,
a lock or a named compiler or benchmark.

The original `b2562063` inputs passed verification before the check,
including the strict signature on `0529ff72`, manifest `459430d9`, frozen
order `dc8ee894` and all 44 control CSVs. The original record `f380af7b`
and [previous check](../availability-204618/README.md) remained intact.

## Offline replay

Run from the root of `wt-5ebeb147-cb8` using the three [retained
logs](retained.sha256). These commands read saved data only.

```sh
r=benchmarks/encounters/writer-pilot
a="$r/availability-210853"
d=dist/23-writer-pilot
shasum -a 256 -c "$a/retained.sha256"
cmp "$a/queue.txt" "$d/availability-210853/queue.log"
PYTHONPATH="$r" python3 -B - "$a/queue.txt" <<'PY'
from pathlib import Path
import sys
from screening import quiet
from verify import require

rows = Path(sys.argv[1]).read_text().splitlines()
busy = [i for i, row in enumerate(rows) if "['heavy process']" in row]
require(len(rows) == 11 and busy == [0, 1, 2, 3, 4, 6, 7], busy)
require(quiet(rows) == 6.363, "different interval including shutdown")
print(len(rows), "samples,", len(busy), "high-load samples")
PY
```

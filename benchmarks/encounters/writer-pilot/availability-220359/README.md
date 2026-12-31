# Fourth desktop writer availability check

**Zero of 34 launches ran.** On 2026-12-31 the first seven [queue
samples](queue.txt) spanned 19.102 seconds of the required 30. At
22:04:21.869 UTC the eighth sample flagged a process using at least
85% of a logical CPU. The log does not identify that process. There
was no lock, compiler, benchmark or indexing flag. The check stopped
before the four whole-machine idle readings or a reservation. The hold
was released without requesting a clock grant. No retry followed.

The diagnostic at checkpoint `600d1c4c` uses the frozen `f84d44cf`
observer on `525f8ccf` model 457. The signed executable `0529ff72`,
manifest `459430d9`, order `dc8ee894`, 44 control CSVs and earlier
record `f380af7b` matched. The [original simulation shortfalls](../README.md#outcome-on-2026-12-31)
describe that revision only. Wall drift, delivery, event latency,
reset counts and observer overhead remain unknown for this pilot.
This check provides no performance measurement of current main.

## Bounded shutdown

The foreground helper used the unchanged `host.py` process and endpoint
checks. A local alarm at 88 seconds left margin under the 90-second
ceiling. The helper returned on the first competing sample. Its [start
and exit](lifecycle.txt) share one PID, and the exit and interruption
timestamps match to the millisecond. The helper logged a lifetime of
22.655 seconds. The supervising shell reaped it with status 1.
No manual termination was needed.

## Replay saved data

From the root of `wt-5ebeb147-cb8`, verify the [retained helper and
logs](retained.sha256). The following commands do not run a host check.

```sh
r=benchmarks/encounters/writer-pilot
a="$r/availability-220359"
d=dist/23-writer-pilot
shasum -a 256 -c "$a/retained.sha256"
cmp "$a/queue.txt" "$d/availability-four/queue.log"
cmp "$a/lifecycle.txt" "$d/readiness-4.log"
PYTHONPATH="$r" python3 -B - "$a" <<'PY'
from datetime import datetime
from pathlib import Path
import sys
from screening import quiet
from verify import require

folder = Path(sys.argv[1])
rows = (folder / "queue.txt").read_text().splitlines()
start, stop, end = (folder / "lifecycle.txt").read_text().splitlines()
require(len(rows) == 8 and all(" [] index_cpu " in row for row in rows[:-1]), rows)
require("['heavy process']" in rows[-1] and quiet(rows) == 19.102, rows[-1])
require(start.split()[-1] == end.split()[-1], "logger PID changed")
require(rows[-1].split()[0] == stop.split()[0] == end.split()[0], "late shutdown")
duration = datetime.fromisoformat(end.split()[0]) - datetime.fromisoformat(start.split()[0])
require(duration.total_seconds() == 22.655, duration)
print(len(rows), "samples,", quiet(rows), "clear seconds,", duration, "logger lifetime")
PY
```

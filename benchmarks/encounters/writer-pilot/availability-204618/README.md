# Second desktop writer availability check

On 2026-12-31 the single 150-second readiness check at `08491f6a`
expired before the required 30 seconds of sustained quiet. **Zero of
34 timed launches ran.** The host hold was released. There was no
reservation, clock grant, execution preflight, postflight or retry.

The [48 samples](queue.txt) span 20:46:18.960–20:48:48.498 UTC. The
longest uninterrupted sequence lasted 28.521 seconds, from 20:46:41.220
to 20:47:09.741. The next sample reported indexing at 15.4% of one
logical CPU. Eight other samples flagged a process using at least 85%
of one logical CPU. No sample flagged the lock, a compiler or a named
benchmark. The queue records do not identify the heavy processes.
This check ended before the four whole-machine idle readings. Keep the
[earlier idle screen](../README.md#outcome-on-2026-12-31) separate.

Before the check, strict signature verification passed on writer
`0529ff72`. Its manifest `459430d9`, the order `dc8ee894`, all 44
control CSVs and the previous record `f380af7b` matched. The earlier
untimed simulation shortfalls still apply. There are no new data about
wall drift, deadlines, handoff, event delivery or observer overhead.

## Offline reproduction

From the checkout root, use the unchanged `quiet` function and the
tracked copy of the queue. This reads saved samples only.

```sh
r=benchmarks/encounters/writer-pilot
a="$r/availability-204618"
PYTHONPATH="$r" python3 -B - "$a/queue.txt" <<'PY'
from collections import Counter
from pathlib import Path
import sys
from screening import quiet
from verify import require

rows = Path(sys.argv[1]).read_text().splitlines()
flags = Counter(row.split(" ", 1)[1].split(" index_cpu ")[0] for row in rows)
require(flags == {"[]": 39, "['heavy process']": 8, "['indexing']": 1}, flags)
require(quiet(rows) == 28.521, "different quiet interval")
print(len(rows), "samples,", quiet(rows), "seconds")
PY
```

The three [retained logs](retained.sha256) are under
`wt-5ebeb147-cb8/dist/23-writer-pilot`. In that checkout, compare the
exact originals and recheck the previous controls without launching
the writer.

```sh
d=dist/23-writer-pilot
shasum -a 256 -c "$a/retained.sha256"
cmp "$d/availability-204618/queue.log" "$a/queue.txt"
python3 -B "$r/screening.py" "$d" dist/23-writer-drift/final | cmp - "$r/result.txt"
```

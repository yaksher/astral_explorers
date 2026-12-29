"""Trace parity across arms and physics workers. Discard all diagnostic clocks."""
from pathlib import Path
from hashlib import sha256
import os, subprocess, sys, csv

CASES = {"500": ["parked", "500", "181"], "250": ["parked", "250", "181"],
         "fly": ["fly", "120", "1200"]}


def traces(dest, baseline, candidate):
    dest.mkdir(parents=True)
    with (dest / 'traces.csv').open('x') as report:
        writer = csv.writer(report, lineterminator='\n')
        writer.writerow("case arm threads ticks sha256 first_change".split())
        for case, args in CASES.items():
            for arm, binary in [('stock',baseline), ('candidate',candidate)]:
                for threads in [1,4]:
                    path = dest / f'{arm}-{case}-{threads}.csv'
                    with path.open('xb') as out:
                        subprocess.run([binary,'--trace',*args],timeout=15,check=True,
                                       env=dict(os.environ, ASTRAL_PHYSICS_THREADS=str(threads)),
                                       stdout=out, stderr=subprocess.DEVNULL)
                    rows = list(csv.DictReader(path.open()))
                    assert [int(r['tick']) for r in rows] == list(range(int(args[-1])))
                    if arm == 'stock' and threads == 1:
                        ref = rows
                    if threads == 1:
                        serial = rows
                    assert serial == rows
                    first = next((i for i,r in enumerate(rows) if r != ref[i]),'')
                    writer.writerow([case,arm,threads,len(rows),sha256(path.read_bytes()).hexdigest(),first])
                    print(case, arm, threads, len(rows), first, flush=True)


if __name__ == '__main__':
    traces(*map(Path, sys.argv[1:]))

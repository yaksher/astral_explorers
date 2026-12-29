"""Compare the two charged arms, and anchor both to the original stock trace."""
from collections import Counter, defaultdict
import csv
from io import BytesIO
from hashlib import sha256
from pathlib import Path
import sys
import tarfile

HERE = Path(__file__).resolve().parent
OLD = HERE.parent / 'shore-grid/streams.tar.xz'
with (HERE / 'storage.csv').open() as layout:
    GROWTH = {int(r['entries']): (int(r['capacity']), int(r['live']))
              for r in csv.DictReader(layout)}


def frames(data, old=False):
    # Synthetic controls have a separate preamble before the fixed timeline.
    active = old
    row = None
    for line in data:
        tag, _, value = line.rstrip(b'\n').partition(b' ')
        if not active:
            active = tag == b'timeline'
            continue
        if tag == b'frame':
            if row is not None:
                yield row
            row = defaultdict(list)
        row[tag.decode()].append(value)
        if tag in (b'gen', b'hit'):
            row['work'].append(value)
    if row is not None:
        yield row


def tally(arm):
    assert len(arm['gen']) == len(arm['samples'])
    counts = {}
    seen = set()
    for key, line in zip(arm['gen'], arm['samples']):
        values = list(map(int, line.split()))
        assert len(values) == 6 and sum(values[:5]) == 121
        # Regenerate the scratch lookup decisions independently. No callback
        # can reach the per-body 256-grid reset in these streamed traces.
        body, face, level, x, y = map(int, key.split(b':'))
        assert body == 0 and len(seen) < 256
        neighbor = lambda u, v: (face, level, u, v) in seen
        left, right = neighbor(x-1, y), neighbor(x+1, y)
        vertical = 3 * (11 - 3*left - 3*right)
        assert values[1:5] == [33*left, 33*right, vertical*neighbor(x, y-1),
                               vertical*neighbor(x, y+1)]
        seen.add((face, level, x, y))
        assert key not in counts
        counts[key] = values
    return counts


def check_order(a, b, tag, f):
    if a != b:
        n = next((i for i, (x,y) in enumerate(zip(a,b)) if x != y), min(len(a),len(b)))
        raise ValueError((f, tag, n, a[n:n+1], b[n:n+1]))


def compare(speed, f, old, a, b):
    loc = (speed, f)
    assert old['frame'] == [str(f).encode()]
    for tag in ('frame', 'sim', 'save', 'reused', 'cap', 'leaf', 'cache', 'packet'):
        for arm in a, b:
            check_order(old[tag], arm[tag], tag, loc)
    for tag in ('node', 'defer', 'charge', 'residency', 'grove', 'trim', 'drop'):
        check_order(a[tag], b[tag], tag, loc)
    assert len(a['residency']) == 1 and len(a['packet']) == 1
    assert not a['trim'] and not a['hit'] and not a['inspect'] and not a['lookup']
    assert not a['keep'] and not a['table'] and not (b['inspect'] and not a['charge'])
    assert sorted(a['drop']) == sorted(old['shore'] + old['edit'])
    assert sorted(b['keep']) == sorted(old['shore'])
    assert len(b['inspect']) == len(a['drop'])
    assert len(b['table']) == len(b['keep']) <= 96
    assert b['lookup'] == (a['charge'] if b['keep'] else [])
    capacity = requested = 0
    for n, line in enumerate(b['table'], 1):
        if n in GROWTH:
            capacity, size = GROWTH[n]
            requested += size
        assert list(map(int, line.split())) == [n, capacity]
    check_order(old['gen'], a['charge'], 'original misses', loc)
    for arm in a, b:
        check_order(arm['work'], a['charge'], 'charged work', loc)
    keys = set(a['charge'])
    keep = set(b['keep'])
    assert len(keys) == len(a['charge'])
    assert b['hit'] == [t for t in a['charge'] if t in keep]
    assert len(keep) == len(b['keep'])
    budget = 160
    visited = []
    for node in b['node']:
        t, mask, left = node.split()
        if t in keys:
            budget = max(0, budget - 1)
        assert int(left) == budget and (int(mask) == 0 or 16 <= int(mask) <= 31)
        visited.append(t)
    check_order(old['admit'], visited, 'breadth-first admission', loc)
    check_order([t for t in visited if t in keys], a['charge'], 'charge position', loc)
    cache, pending, remaining, display, _ = a['cache'][0].split()
    assert int(remaining) == budget and pending == b'0'
    if b['defer']:
        assert budget == 0 and len(b['defer']) == 1
        assert int(b['cap'][0].split()[1]) + 1 == int(b['defer'][0].split(b':')[2])
    stock, trial = tally(a), tally(b)
    assert set(trial) == set(stock) - keep
    assert all(trial[t][0] >= stock[t][0] and trial[t][5] == stock[t][5] for t in trial)
    gross = sum(stock[t][0] for t in b['hit'])
    spill = sum(v[0] - stock[t][0] for t, v in trial.items())
    summary = dict(drops=len(a['drop']), kept=len(keep), unused=len(keep-keys),
                   charges=len(keys), hits=len(b['hit']), generated=len(trial),
                   gross=gross, spill=spill, net=gross-spill,
                   lookups=len(b['lookup']), checks=len(b['inspect']),
                   cuts=sum(int(r.split()[0]) for r in b['inspect']),
                   distances=sum(int(r.split()[1]) for r in b['inspect']),
                   table_bytes=requested,
                   capacity_changes=sum(i == 0 or r.split()[1] != b['table'][i-1].split()[1]
                                        for i, r in enumerate(b['table'])))
    for name, counts in [('stock', stock), ('trial', trial)]:
        for i, field in enumerate(('samples','left','right','below','above','grove_calls')):
            summary[name+'_'+field] = sum(v[i] for v in counts.values())
    assert summary['net'] == summary['stock_samples'] - summary['trial_samples']
    assert 0 <= summary['distances'] <= summary['cuts']
    cap = int(b['cap'][0].split()[1]) if b['cap'] else 'reuse'
    return dict(speed=speed, frame=f, tick=max(0,f+1), physical=int(a['sim'][0].split()[1]),
                displayed=int(display), resident=int(cache), admitted=len(visited),
                remaining=budget, cap=cap, deferred=b['defer'][0].decode() if b['defer'] else '',
                patches=int(a['packet'][0].split()[2]), **summary)


def read(path):
    with tarfile.open(path) as tar:
        return {m.name: tar.extractfile(m).read() for m in tar}


def main(source, dest):
    assert sha256(OLD.read_bytes()).hexdigest() == '3d450a951e97e3c51f36af6c5205418bd6be948bddffb39f56b6ae225435d8f5'
    old, new = read(OLD), read(source)
    result = []
    for speed, expected in [(500, 2418), (250, 5434)]:
        s, t = f'{speed}-stock/', f'{speed}-trial/'
        assert old[s+'steps.csv'] == new[s+'steps.csv'] == new[t+'steps.csv']
        for arm in s, t:
            lines = new[arm+'checks.log'].decode().splitlines()
            assert len(lines) == 3 and '21 bidirectional' in lines[0] and 'changed view passed' in lines[1]
        totals = Counter()
        for f, ref, a, b in zip(range(-30,181), frames(BytesIO(old[s+'events']), True),
                                 frames(BytesIO(new[s+'events'])),
                                 frames(BytesIO(new[t+'events'])), strict=True):
            row = compare(speed, f, ref, a, b)
            result.append(row)
            if f >= 0:
                cols = list(row)
                totals.update({k: row[k] for k in cols[cols.index('drops'):]})
        assert totals['hits'] == expected
        print(speed, '211 exact frames, advancing work', dict(totals))
    with dest.open('w') as out:
        writer = csv.DictWriter(out, fieldnames=list(result[0]), lineterminator='\n')
        writer.writeheader()
        writer.writerows(result)


if __name__ == '__main__':
    if not __debug__:
        raise SystemExit('Assertions must be enabled')
    main(Path(sys.argv[1]), Path(sys.argv[2]))

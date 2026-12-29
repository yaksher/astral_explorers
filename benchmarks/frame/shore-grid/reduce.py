"""Replay recorded decisions only. Verify the *observed rejection*, never approve a change."""
from collections import Counter, defaultdict
import csv
from hashlib import sha256
from pathlib import Path
import sys
import tarfile
import zipfile

HERE = Path(__file__).resolve().parent
REFERENCE = HERE.parent.parent / 'encounters/profile-lunar/evidence.zip'
EXPECTED = {500: [37, 38, 39], 250: [98]}
FINAL = {500: '9bcf5a16ff63a724cbba57290de6c76c3fac5d6a9c33ab36dd38c3a2611efc6f',
         250: 'c33954f8c1ef38ae527415c8dcc2eabbf22222243e08edbc22640181156a697d'}
TAPES = {500: '9ade8733c2856fb20256e24e8d673aa9a7ad80748b08ec08927b4c524182b9bc',
         250: 'df64b746f9b2d7b42666b94056b20d98dc6604afb36b7ee13d915ae81df4b3e4'}


def parse(data):
    rows = {}
    for line in data.splitlines():
        tag, _, value = line.partition(' ')
        if tag == 'frame':
            frame = int(value)
            assert frame == len(rows) - 30
            rows[frame] = row = defaultdict(list)
        else:
            row[tag].append(value)
            if tag in ('gen', 'hit'):
                row['demand'].append(value)
    assert list(rows) == list(range(-30, 181))
    return rows


def levels(keys):
    return Counter(int(key.split(':')[2]) for key in keys)


def hist(keys):
    return ' '.join(f'{k}:{n}' for k, n in sorted(levels(keys).items()))


def first(a, b):
    i = next((j for j, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
    return [i, a[i] if i < len(a) else '-', b[i] if i < len(b) else '-']


def compare(speed, stock, trial, patches, save):
    # Stock eviction creates one token per resident tile. While stock lacks
    # the tile the trial still observes every relevant change to that copy.
    pending = {}
    resident = set()
    previous = [[], []]
    divergent = []
    totals = Counter()
    for f, a in stock.items():
        b = trial[f]
        assert a['sim'] == b['sim'] and a['save'] == b['save']
        assert a['reused'] == b['reused']
        assert len(a['save']) == int(f < 0 or f in (32, 47, 102, 180))
        assert a['cache'][0].split()[3:] == b['cache'][0].split()[3:]
        for i, arm in enumerate((a, b)):
            assert not arm['trim'] and not arm['expire']
            assert len(arm['packet']) == len(arm['sim']) == len(arm['cache']) == 1
            assert len(arm['gen']) + int(arm['cache'][0].split()[2]) == 160
            if not arm['reused']:
                previous[i] = arm['leaf']
            else:
                assert not arm['leaf'] and not arm['admit']
            assert len(previous[i]) == int(arm['packet'][0].split()[2])
            assert len(arm['admit']) == len(set(arm['admit']))
            demand = set(arm['demand'])
            assert [t for t in arm['admit'] if t in demand] == arm['demand']
        if f >= 0:
            assert len(previous[0]) == patches[f]
        # Verify that every outstanding stock exclusion has a live trial witness.
        assert pending.keys() <= resident
        assert set(a['shore']) <= set(b['shore'])
        assert not (pending.keys() & set(a['shore']))
        pending.update({t: [f, None] for t in a['shore']})
        relevant = set(b['edit'] + b['cancel'])
        canceled = sorted(relevant & pending.keys())
        for t in canceled:
            origin, _ = pending.pop(t)
            save['life'].append([speed, t, origin, f, 'superseded', '-'])
        resident.difference_update(relevant)
        assert not (resident & set(b['gen']))
        resident.update(b['gen'])
        assert len(resident) == int(b['cache'][0].split()[0])
        for t in b['hit']:
            if t in pending:
                pending[t][1] = f
        refill = []
        missed = []
        for ordinal, t in enumerate(a['gen'], 1):
            if t in pending:
                origin, checked = pending.pop(t)
                assert checked is not None and origin <= checked <= f
                refill.append(t)
                missed.append(ordinal)
                if origin != f:
                    save['life'].append([speed, t, origin, f, 'later', checked])
        packet = [arm['packet'][0].split() for arm in (a, b)]
        same = packet[0] == packet[1]
        assert b['admit'][:len(a['admit'])] == a['admit']
        assert same == (a['admit'] == b['admit']) == (previous[0] == previous[1])
        assert same == (a['cap'] == b['cap'])
        if not same:
            divergent.append(f)
            save['failure'].append([speed, f, *first(a['admit'], b['admit']),
                                    *first(*previous), packet[0][0], packet[1][0]])
        if speed == 500 and f in (32, 33):
            assert same and a['gen'] == b['demand'] and b['hit'] == refill
            assert set(a['shore']) == set(refill) and not pending
            for n, t in zip(missed, refill):
                save['charge'].append([speed, f, n, a['admit'].index(t) + 1, t])
        count = len(a['gen'])
        caches = [arm['cache'][0].split() for arm in (a, b)]
        caps = [arm['cap'][0].split()[1] if arm['cap'] else 'reuse' for arm in (a, b)]
        save['frames'].append([speed, f, max(f + 1, 0), a['sim'][0].split()[1], caches[0][3],
            len(a['edit']), len(a['shore']), len(canceled), len(pending), len(refill),
            f'{len(refill)/count:.6f}' if count else '', count, len(b['gen']), len(b['hit']),
            len(a['admit']), len(b['admit']), *caps, *map(len, previous),
            *[max(levels(v)) for v in previous], int(same), int(a['gen'] == b['demand']),
            hist(a['gen']), hist(refill), hist(b['gen']), caches[0][0], caches[1][0]])
        if f >= 0:
            totals.update(stock=count, trial=len(b['gen']), raw=len(a['shore']), hits=len(b['hit']),
                          refill=len(refill), superseded=len(canceled), repeats=len(b['again']))
    assert not pending and totals['raw'] == totals['refill'] + totals['superseded']
    assert divergent == EXPECTED[speed], divergent
    assert stock[180]['packet'][0].split()[0] == FINAL[speed]
    print(speed, dict(totals), 'REJECT frames', divergent)


def main(source, out):
    out.mkdir(parents=True, exist_ok=True)
    tables = {
        'frames': ['speed frame tick physical displayed edit shore superseded pending refill fraction '
                   'stock_gen trial_gen trial_hits stock_admit trial_admit stock_cap trial_cap '
                   'stock_patches trial_patches stock_max trial_max packet_equal demand_equal '
                   'stock_gen_levels refill_levels trial_gen_levels stock_resident trial_resident'.split()],
        'charge': ['speed frame stock_miss_rank stock_admit_rank tile'.split()],
        'life': ['speed tile excluded closed outcome cold_hit'.split()],
        'failure': ['speed frame admit_index stock_node trial_node leaf_index stock_leaf trial_leaf '
                    'stock_kfr_sha256 trial_kfr_sha256'.split()],
    }
    with tarfile.open(source) as tar:
        files = {m.name: tar.extractfile(m).read().decode() for m in tar}
    with zipfile.ZipFile(REFERENCE) as ref:
        for speed in (500, 250):
            assert sha256((HERE / f'strike-{speed}.kmr').read_bytes()).hexdigest() == TAPES[speed]
            prefix = f'checks/base/{speed}/timeline/'
            original = ref.read(prefix + 'steps.csv').decode().splitlines()
            counts = csv.DictReader(ref.read(prefix + 'frames.csv').decode().splitlines())
            patches = {int(r['frame']): int(r['patches']) for r in counts}
            arms = []
            for arm in ('stock', 'trial'):
                key = f'{speed}-{arm}/'
                assert files[key + 'checks.log'].splitlines() == [
                    'controls: 18 bidirectional cases + spacing zero + real manual material passed']
                steps = files[key + 'steps.csv'].splitlines()
                assert len(steps) == len(original) == 212
                for row, baseline in zip(steps[1:], original[1:]):
                    assert row == baseline.rsplit(',', 2)[0] + ',0,0'
                arms.append(parse(files[key + 'events']))
            compare(speed, *arms, patches, tables)
    for name, rows in tables.items():
        with (out / (name + '.csv')).open('w') as stream:
            csv.writer(stream, lineterminator='\n').writerows(rows)


if __name__ == '__main__':
    if not __debug__:
        raise SystemExit('Assertions must be enabled')
    main(Path(sys.argv[1]), Path(sys.argv[2]))

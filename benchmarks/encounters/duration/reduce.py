"""Check replay, work, topology, pulse accounting and controls on the same accepted clocks."""
import argparse
import csv
import hashlib
import math
import re
import sys
from pathlib import Path
from build import HERE, WORK
from capture import ARMS, CASES, PAIRS


def rows(path):
    with path.open(newline='') as f:
        data = list(csv.DictReader(f, strict=True))
    assert data and all(None not in x and None not in x.values() for x in data), path
    return data


def write(path, data):
    with path.open('x', newline='') as f:
        writer = csv.DictWriter(f, list(data[0]), lineterminator='\n')
        writer.writeheader()
        writer.writerows(data)


def change(a, b, fields):
    for i, (x, y) in enumerate(zip(a, b)):
        if any(x[k] != y[k] for k in fields):
            return i
    return '' if len(a) == len(b) else min(len(a), len(b))


def selected(series, hits, label):
    # Sample both sides of the first hit, damage, and the ordinary stall.
    at = float(hits[0]['time_s'])
    keys = ('tick end_s calls trials refinements casts solves width advances loaded debris hits '
            'damaged destroyed joints shape depth_m mass_kg px py pz lx ly lz kinetic_j elastic_j '
            'vibration_j pending_j release_j loss_j status largest_ns largest_nms sampled skipped '
            'worst_m worst_s').split()
    indices = {0, 32, 45, len(series)-1}
    if label == dict(case='500', arm='stock', clock='natural'):
        indices.update(range(30, 37))
    indices.add(max(int(hits[0]['tick'])-1, 0))
    indices.add(next((i for i, row in enumerate(series) if int(row['damaged'])), 0))
    for offset in [0., 1/60, 2/60]:
        indices.add(next(i for i, row in enumerate(series) if float(row['end_s']) >= at+offset))
    for key in ['trials','casts','solves','loaded','depth_m','worst_m','largest_ns']:
        indices.add(max(range(len(series)), key=lambda i: float(series[i][key])))
    for index in sorted(indices):
        yield dict(**label, **{k: series[index][k] for k in keys})


def table(data, stock, case, arm, clock):
    # Serial attempted work is repeatable. Workers can legitimately start
    # different numbers of jobs that turn out to be past the first stop.
    capture = 'serial' if clock == 'natural' else clock
    folder = data / arm / capture / case
    ref = data / 'stock' / capture / case
    series = rows(folder / 'series.csv')
    before = rows(ref / 'series.csv')
    hits = rows(folder / 'starts.csv')
    base_hits = rows(ref / 'starts.csv')
    born = rows(folder / 'births.csv')
    base_born = rows(ref / 'births.csv')
    first = hits[0]
    # In fly the vehicle hits the surface and sheds pieces before
    # its first inter-body start. Record the changed hit as a failure.
    assert first['time_s'] == base_hits[0]['time_s']
    first_matches = first == base_hits[0]
    assert first_matches or case == 'fly'
    assert len(series) == len(before) == len(stock)
    for i, r in enumerate(series):
        assert r['tick'] == str(i)
        assert all(math.isfinite(float(v)) for k, v in r.items() if k not in ('status', 'shape'))
        assert float(r['pending_j']) >= 0 and float(r['mass_kg']) > 0
        assert int(r['sampled']) >= int(r['calls']) and float(r['worst_m']) >= float(r['depth_m'])
        if clock == 'aligned':
            assert abs(float(r['end_s']) - (i+1+(case != 'fly'))/60) < 1e-12
            assert abs(float(r['end_s']) - float(before[i]['end_s'])) < 1e-12
        elif arm == 'stock':
            for k in 'end_s trials casts refinements batches coupled_steps debris hits edits parts_lost status'.split():
                assert stock[i][k] == r[k], (i, k, case)
    final = series[-1]
    assert len(hits) == int(final['hits'])
    deepest = max(series, key=lambda r: float(r['worst_m']))
    label = dict(case=case, clock=clock, arm=arm)
    summary = dict(**label, calls=sum(int(r['calls']) for r in series),
                   first_s=first['time_s'], first_equal=first_matches, first_a=first['a'], first_b=first['b'],
                   speed=first['closing_m_s'], first_loss_j=first['loss_j'],
                   first_damage_tick=next((r['tick'] for r in series if int(r['damaged'])), ''),
                   first_damage_s=next((r['end_s'] for r in series if int(r['damaged'])), ''),
                   first_release_s=born[0]['time_s'], changed_release=change(base_born, born, born[0]),
                   changed_start=change(base_hits, hits, first), changed_epoch=change(before, series, ['end_s']),
                   changed_shape=change(before, series, ['shape']),
                   crash_s=next((r['end_s'] for r in series if r['status'] == 'Crashed'), ''),
                   starts=len(hits), summed_start_j=sum(float(r['loss_j']) for r in series),
                   first_pending_j=series[0]['pending_j'], peak_pending_j=max(float(r['pending_j']) for r in series),
                   max_depth_m=max(float(r['depth_m']) for r in series),
                   sampled=sum(int(r['sampled']) for r in series), skipped=sum(int(r['skipped']) for r in series),
                   worst_m=deepest['worst_m'], worst_s=deepest['worst_s'],
                   last_loaded=next((r['tick'] for r in reversed(series) if int(r['loaded'])), ''),
                   **{k: final[k] for k in 'end_s status edits hits debris parts_lost damaged destroyed joints shape mass_kg kinetic_j elastic_j vibration_j pending_j'.split()})
    costs = []
    for k in 'trials refinements casts coupled_steps batches solves width advances loaded'.split():
        values = [int(row[k]) for row in series]
        ordered = sorted(values)
        peak = max(values)
        costs.append(dict(**label, metric=k, total=sum(values), p95=ordered[math.ceil(.95*len(values))-1],
                          p99=ordered[math.ceil(.99*len(values))-1], peak=peak, tick=values.index(peak),
                          tick32=values[32]))
    return summary, costs, selected(series, hits, label)


def impulse(log, arm):
    # Independent closed form for one manufactured 32 MN s drive.
    threshold = dict(stock=math.inf, mild=8e6, slow=1e6)[arm]
    j = 32e6 / threshold
    crossover = .05 * math.log((1+j)/2) if j > 1 else 0.
    trace = re.findall(r'RESIDUAL (\d+) (\S+) (\S+) (\S+) (\S+)', log)
    assert len(trace) == 12
    for tick, row in enumerate(trace, 1):
        assert int(row[0]) == tick
        sent, left, angular, held = map(float, row[1:])
        t = tick/60
        if j <= 1:
            expected = math.exp(-t/.025)
        elif t <= crossover:
            expected = ((j+1)*math.exp(-t/.05)-1)/j
        else:
            expected = math.exp(-(t-crossover)/.025)/j
        assert abs(sent+left-32e6) < 1e-6 and abs(angular+held-100e6) < 1e-6
        assert abs(left/32e6-expected) < 1e-14 and abs(held/100e6-expected) < 1e-14
        yield dict(arm=arm, elapsed_s=t, sent_ns=sent, remaining_ns=left,
                   sent_nms=angular, remaining_nms=held)


def check_transfer(row):
    assert all(math.isfinite(float(v)) for v in row.values())
    assert float(row['dm_kg']) == 0
    assert float(row['dp_ns']) < 1e-6 and float(row['dl_nms']) < 1e-4
    assert abs(float(row['de_j'])) < 1e-3


def replay_check(serial, parallel):
    for name in ['starts.csv', 'births.csv', 'topology.txt', 'transfer.csv']:
        assert (serial/name).read_bytes() == (parallel/name).read_bytes(), (parallel, name)
    left = rows(serial/'series.csv')
    right = rows(parallel/'series.csv')
    # The thread-local boundary hook sees the whole encounter loop only
    # on the serial path. After pool.install it still sees each publication.
    keys = set(left[0]) - {'solves', 'width', 'advances', 'loaded',
                           'sampled', 'skipped', 'worst_m', 'worst_s'}
    for x, y in zip(left, right, strict=True):
        assert all(x[k] == y[k] for k in keys), (parallel, x['tick'])
        assert int(x['sampled']) >= int(y['sampled']) >= int(y['calls'])
        assert float(x['worst_m']) >= float(y['worst_m']) >= float(y['depth_m'])


def outlier(data, out):
    # Preserve candidate identities, without attributing the support
    # maximum to an event that merely shares its timestamp.
    d = data / 'stock' / 'serial' / '500'
    peak = max(rows(d/'series.csv'), key=lambda r: float(r['worst_m']))
    assert peak['tick'] == '32'
    at = peak['worst_s']
    starts = rows(d/'starts.csv')
    assert any(r['time_s'] == at for r in starts)
    write(out/'outlier-starts.csv', [r for r in starts if 31 <= int(r['tick']) <= 34])
    write(out/'outlier-births.csv', rows(d/'births.csv'))
    history = (d/'topology.txt').read_text().splitlines(keepends=True)
    (out/'outlier-topology.txt').write_text(''.join(r for r in history if 31 <= int(r.split()[0]) <= 34))


def control(data, stock, arm, workers, case, records, ledger):
    folder = data / arm / workers
    actual = records.load(folder, case)
    diff = records.differences(stock[case], actual)
    assert not diff, (arm, case, workers, diff)
    ground = case in records.GROUND
    first = ''
    if not ground:
        path = folder / case / 'transfer.csv'
        hit = next((r for r in actual if int(r['starts'])), None)
        assert path.exists() == bool(hit) == (not case.endswith('-clear'))
        if hit:
            row, = rows(path)
            check_transfer(row)
            first = row['time_s']
            assert float(hit['start_s']) <= float(first) <= float(hit['end_s'])
            assert row == rows(data / 'stock' / 'four' / case / 'transfer.csv')[0]
            if arm == 'stock' and workers == 'four':
                ledger.append(dict(case=case, arm=arm, clock='control', transfer_equal=True, **row))

    def bodies(row):
        return int(row['debris']) + 1 if ground else int(row['bodies'])

    return dict(arm=arm, workers=workers, case=case, calls=len(actual), first_hit_s=first,
                first_crash_s=next((r['end_s'] for r in actual if r['status'] == 'Crashed'), ''),
                first_split_s=next((r['end_s'] for r in actual if bodies(r) > (1 if ground else 2)), ''),
                bodies=bodies(actual[-1]), status=actual[-1]['status'],
                mass_kg=actual[-1].get('mass_kg', ''),
                **{f'peak_{k}': max(int(r[k]) for r in actual) for k in ('trials', 'casts', 'refinements')},
                end_s=actual[-1]['end_s'], last=actual[-1]['state'])


def reduce(data, out, records):
    stock = records.stock()
    result, costs, replay, ledger, controls, pulses = [], [], [], [], [], []
    samples, pilot = [], []
    for arm in ARMS:
        root = data / arm
        rejected = (root / 'pilot/run.log').read_text()
        if arm == 'stock':
            assert 'test result: ok. 1 passed' in rejected
        else:
            assert 'failed: pair-head 126.57\n  left: 2\n right: 3' in rejected
        log = (root / 'tests/run.log').read_text()
        assert 'duration_residual_composes_through_transition_and_restart ... ok' in log
        pulses.extend(impulse(log, arm))
        passed = int(re.search(r'test result: ok. (\d+) passed', log)[1])
        for case in PAIRS:
            actual = records.load(root / 'pilot', case)
            diff = records.differences(stock[case], actual)
            assert not diff or (case.startswith('pair-') and arm != 'stock')
            tick, old, new, changed = diff.get('state', ['', '', '', 0])
            pilot.append(dict(arm=arm, case=case, changed=changed, first=tick,
                              reference=old, trial=new, fields=' '.join(sorted(diff))))
        for workers in ['one', 'four']:
            for case in sorted(set(stock) - set(CASES)):
                controls.append(control(data, stock, arm, workers, case, records, ledger))
        for case in CASES:
            folder = root / 'natural' / case
            markers = rows(folder / 'markers.csv')
            saved = rows(root / 'restore' / case / 'markers.csv')
            serial = rows(root / 'serial' / case / 'markers.csv')
            source = stock[case]
            assert len(markers) == len(serial) == len(saved) == len(source)
            assert all(r['reversals'] == '0' and r['limited'] == 'false' for r in markers)
            assert markers == serial == saved, (arm, case, change(markers, saved, markers[0]))
            for replica in ['natural', 'restore']:
                replay_check(root / 'serial' / case, root / replica / case)
            replay_check(root / 'aligned' / case, root / 'aligned-four' / case)
            if arm == 'stock':
                assert not records.differences(source, markers), (arm, case, records.differences(source, markers))
            resume = (root / 'restore' / case / 'run.log').read_text()
            restored = re.search(r'restored tick (\d+) time (\S+) pending (\S+)', resume)
            replay.append(dict(arm=arm, case=case, passed=passed, matches=len(markers),
                               restart_tick=restored[1], restart_s=restored[2], restart_j=restored[3],
                               **{k: change(source, markers, [k]) for k in
                                  ['state','without_counts','starts_hash','events_hash','end_s']},
                               sha256=hashlib.sha256((folder/'markers.csv').read_bytes()).hexdigest()))
            for clock in ['natural', 'aligned']:
                summary, work, sample = table(data, source, case, arm, clock)
                samples.extend(sample)
                result.append(summary)
                costs.extend(work)
                transfer, = rows(root / clock / case / 'transfer.csv')
                same = transfer == rows(data / 'stock' / clock / case / 'transfer.csv')[0]
                assert same or case == 'fly'
                assert transfer['time_s'] == summary['first_s']
                check_transfer(transfer)
                ledger.append(dict(case=case, arm=arm, clock=clock, transfer_equal=same, **transfer))
    out.mkdir()
    outlier(data, out)
    for file, table_rows in [('work', costs), ('observations', result), ('replay', replay),
                             ('transfer', ledger), ('controls', controls), ('pulse', pulses),
                             ('pilot', pilot), ('samples', samples)]:
        write(out / (file+'.csv'), table_rows)
    print(f'Checked {len(result)} crash histories, {len(replay)} serial and restart comparisons, '
          f'{len(controls)} control histories.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('input')
    parser.add_argument('output')
    parser.add_argument('--records', type=Path, default=HERE.parent / 'crash-records')
    args = parser.parse_args()
    sys.path.insert(0, str(args.records.resolve(strict=True)))
    import records
    assert (WORK / args.output).resolve().parent == WORK
    reduce(WORK / args.input, WORK / args.output, records)

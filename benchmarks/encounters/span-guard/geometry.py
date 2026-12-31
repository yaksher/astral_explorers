"""Check captured 27/29 solids independently of the cast, impulse and support test."""
import csv
import gzip
import hashlib
import json
import subprocess as sp
from pathlib import Path
from run import ROOT

DEPTH = '73b15770a1c4d8d22e2ccee7a8d400b3c50b9d23'
HULL = '22af627f8d54bf86d9e4c57c5db5f3bf036a399f1b22317c0842f75de594d9c2'


def independent():
    file = f'{DEPTH}:benchmarks/encounters/impact-depth/hull.py'
    source = sp.check_output(['git', 'show', file], cwd=ROOT)
    assert hashlib.sha256(source).hexdigest() == HULL
    namespace = {}
    exec(compile(source, file, 'exec'), namespace)
    return namespace['bounds']


def key(r):
    return r['tick'], r['seq']


def reduce(packet):
    bounds = independent()
    for mode, trial in packet.items():
        raw = trial['shapes']
        assert len(raw) % 2 == 0
        measures = {}
        for a, b in zip(raw[::2], raw[1::2]):
            assert key(a) == key(b) and (a['id'], b['id']) == ('27', '29')
            assert (a['time'], a['phase']) == (b['time'], b['phase'])
            if a['phase'] == 'separate':
                continue
            low, high, _ = bounds(a, b, 96)
            measures[key(a), a['phase']] = dict(
                tick=a['tick'], seq=a['seq'], phase=a['phase'], time_s=a['time'],
                lower_m=low if low > 0 else '', upper_m=high, y27_m=a['center'].split()[1])
        start = float(trial['witness']['epoch'])
        target = start + float(trial['witness']['span_s'])
        steps = [m for m in measures.values() if m['phase'] == 'motion'
                 and start < float(m['time_s']) <= target + 1e-12]
        cuts = [m for m in measures.values() if m['phase'] == 'cut']
        assert len(steps) == {'53': 8, '56': 15, '58': 15}[mode]
        peak = max(steps, key=lambda m: m['upper_m'])
        assert peak['seq'] == {'53': '27', '56': '7', '58': '20'}[mode]
        assert peak['lower_m'] > {'53': .04, '56': 1.34, '58': 1.08}[mode]
        if mode == '53':
            assert peak['upper_m'] < .05
        if mode == '56':
            assert peak['lower_m'] > float(trial['witness']['initial_m'])
        if mode == '58':
            assert measures[(mode, '19'), 'cut']['upper_m'] < -.03
        selected = [('peak', peak), ('after', measures[key(peak), 'cut'])]
        if mode == '56':
            selected.extend([('before jump', measures[(mode, '44'), 'cut']),
                             ('jump', measures[(mode, '47'), 'motion'])])
        if mode == '58':
            selected.append(('before peak', measures[(mode, '19'), 'cut']))
        for count in (1, 2):
            epoch = float(peak['time_s']) + count / 60
            cut = next((c for c in cuts if float(c['time_s']) >= epoch), None)
            assert (cut is None) == (mode != '58')
            if cut:
                assert cut['upper_m'] < 0
                selected.append((f'+{count} tick', cut))
        for label, state in selected:
            paths = [p for p in trial['paths'] if key(p) == key(state)]
            hits = [r for r in trial['impulse'] if key(r) == key(state)]
            assert len(paths) <= 1
            path = paths[0] if paths and state['phase'] == 'motion' else {}
            if label == 'peak':
                assert path['cast'] == 'hit' and path['projected'] == 'true'
                assert (path['curved'] == 'false') == (mode == '56')
                assert float(path['start']) + float(path['time']) == float(state['time_s'])
                if mode == '58':
                    assert float(path['depth']) == 0 and 0 < float(path['time']) < float(path['dt'])
            yield dict(arm=mode, label=label, **state,
                       curved=path.get('curved'), projected=path.get('projected'),
                       supported=path.get('supported'), trial_s=path.get('dt'),
                       hit_s=path.get('time'), predicted_m=path.get('depth'),
                       normal_Ns=sum(float(r['push']) for r in hits) if path else '',
                       loss_J=sum(float(r['loss']) for r in hits) if path else '')


if __name__ == '__main__':
    assert __debug__
    root = Path(__file__).resolve().parent / 'results'
    with gzip.open(root / 'poses.json.gz') as f:
        computed = [{k: str(v) if v is not None else '' for k, v in row.items()}
                    for row in reduce(json.load(f))]
    with (root / 'geometry.csv').open() as f:
        assert list(csv.DictReader(f)) == computed
    print(f'Checked {len(computed)} witnesses against the saved solids')

"""Audit a later approved collection, never certify restoration or release speed."""
import argparse
import csv
import json
import re
from collections import Counter
from pathlib import Path
from statistics import median

from generate import BASE, HERE, LEDGER, PLAN, digest, need, pins, source_id
from observe import FOCUS, census_counts, history

REPS = (1, 2, 3)
ARMS = ('census', 'count', 'stamp')


def bias(samples):
    reasons = []
    for key in ['extra', 'polls', 'visible', 'reports', 'contested']:
        arms = ARMS if key == 'extra' else ARMS[1:]
        arrays = [[samples[a, n][key] for n in REPS] for a in arms]
        centers = [median(x) for x in arrays]
        tolerance = max(3, centers[0]/10)
        if max(centers)-min(centers) > tolerance:
            reasons.append(key+' center')
        if any(max(x)-min(x) > 2*tolerance for x in arrays):
            reasons.append(key+' spread')
    return reasons


def validate(root):
    pins(BASE)
    overlay = json.loads((HERE/'overlay.json').read_text())
    need(overlay['revision'] == BASE and overlay['source'] == source_id(BASE)
         and overlay['plan'] == PLAN, 'unpinned overlay')
    meta = json.loads((root/'inputs.json').read_text())
    need(meta['revision'] == BASE and meta['threads'] == 4 and meta['plan'] == PLAN and
         meta['overlay'] == digest(HERE/'overlay.json'), 'wrong collection')
    need(set(meta['binary']) == {'off','census','observer'} and
         len(set(meta['binary'].values())) == 3 and
         all(re.fullmatch('[0-9a-f]{64}', v) for v in meta['binary'].values()), 'binary roles')
    expected = {'controls.csv'}
    for case in FOCUS:
        for arm in ARMS:
            for n in REPS:
                expected.update(f'{case}-{arm}-{n}.{suffix}' for suffix in ('raw','csv'))
    need(set(meta['files']) == expected, 'incomplete collection')
    for name in expected:
        need(digest(root/name) == meta['files'][name], 'wrong file '+name)
    need(meta['files']['controls.csv'] == json.loads((LEDGER/'combined/inputs.json').read_text())['controls'],
         'off controls changed')
    with (root/'controls.csv').open() as stream:
        controls = list(csv.DictReader(stream))
    results = []
    for case, ticks in FOCUS.items():
        ref = [r for r in controls if r['case'] == case]
        need([int(r['tick']) for r in ref] == list(range(1200 if case=='fly' else 181)), 'bad ticks')
        identity, common, totals = None, {}, {}
        distinct = {meta['files'][f'{case}-stamp-{n}.raw'] for n in REPS}
        need(len(distinct) == 3, 'duplicate stamped trace')
        for arm in ('count','stamp','census'):
            for n in REPS:
                stem = root/f'{case}-{arm}-{n}'
                # Census CSV is its paired, separately checked trace/work merge.
                with stem.with_suffix('.csv').open() as stream:
                    got = list(csv.DictReader(stream))
                for row in got:
                    row.pop('step_ms', None)
                need(all(row.get('case',case)==case for row in got) and
                     [dict(row, case=case) for row in got] == ref, 'changed state/work')
                raw = stem.with_suffix('.raw')
                if arm == 'census':
                    totals[arm,n] = census_counts(raw, expected_census)
                    continue
                current, totals[arm,n], census = history(raw, arm=='stamp', ref, common)
                if identity is None:
                    identity, expected_census = current, census
                need(current == identity and census == expected_census, 'private parity failure')
        for tick in ('all', *ticks):
            samples = {}
            for key, per_tick in totals.items():
                c = Counter()
                for t, values in per_tick.items():
                    if tick == 'all' or t == tick:
                        c.update(values)
                if key[0] == 'stamp':
                    c.setdefault('elapsed_ns', 0)
                    c.setdefault('worker_ns', 0)
                if key[0] != 'census':
                    c.setdefault('probes', 0)
                    c.setdefault('pool', 0)
                samples[key] = c
            reasons = bias(samples)
            if case=='500' and tick==32:
                if any(samples['stamp',n]['elapsed_ns'] < 1_000_000 for n in REPS):
                    reasons.append('exposure below threshold')
            ranges = {}
            for arm in ARMS:
                metrics = ['extra']
                if arm != 'census':
                    metrics.extend(['polls','visible','reports','contested'])
                ranges[arm] = {k: sorted(samples[arm,n][k] for n in REPS) for k in metrics}
            results.append(dict(case=case, tick=tick, failures=reasons, ranges=ranges,
                                arms={a:[samples[a,n] for n in REPS] for a in ARMS}))
    return dict(review=False, pending='independent full scratch and provenance checks', results=results)


if __name__ == '__main__':
    args = argparse.ArgumentParser()
    args.add_argument('root', type=Path)
    audit = validate(args.parse_args().root)
    print(json.dumps(audit, indent=2, sort_keys=True))
    need(not any(t['failures'] for t in audit['results']), 'screen failed')

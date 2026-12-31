"""Charge extra passes in units of an average fragment segment. No new clocks."""
import csv
import json
from pathlib import Path
import sys
from zipfile import ZipFile

from reduce import save

# Disjoint phase indices from strike/loads/{observe,phase}.py. The broad
# fraction overcredits all initial heat prediction and ablation checks.
OLD = Path('benchmarks/encounters/strike/loads/records.zip')


def historical():
    records = []
    with ZipFile(OLD) as z:
        for case in ('500', '250', 'fly'):
            for run in (1, 2, 3):
                total = broad = narrow = whole = 0
                for line in z.read(f'counts/{run}-{case}.log').decode().splitlines():
                    if line.startswith('tick,'):
                        whole += int(line.split(',')[2])
                    if not line.startswith('pieces,'):
                        continue
                    fields, values = line.split('[')
                    _, _, outcome, lane, shape, _ = fields.split(',')
                    if lane not in ('0', '1') or shape == '2':
                        continue
                    v = json.loads('[' + values)
                    assert len(v) == 22
                    total += sum(v[6:18])
                    narrow += sum(v[13:18])
                    broad += v[8] + v[10] + sum(v[13:18])
                assert 0 < narrow < broad < total < whole
                records.append(dict(case=case, run=run, path_ns=total, narrow_ns=narrow,
                                    broad_ns=broad, call_ns=whole, broad_pct=f'{100*broad/total:.2f}'))
    return records


def price(row, mode, share, charge_pass, charge_join):
    """Sensitivity only. Unchanged serial/last worker assignment, no context cost."""
    saved = row['path_early_segments']
    if mode == 'staged':
        saved += row['path_late_segments']
    costs = charge_pass * row[mode + '_passes'] + charge_join * row[mode + '_joins']
    return 100 * (saved * share - costs) / row['path_segments']


def report(root):
    rows = []
    with (root / 'totals.csv').open() as f:
        for raw in csv.DictReader(f):
            r = {k: int(v) for k, v in raw.items() if v.isdigit()}
            if not r['path_segments']:
                continue
            for mode in ('simple', 'staged'):
                def fmt(share, p=0., j=0.):
                    return f'{price(r, mode, share, p, j):.2f}'
                rows.append(dict(case=raw['case'], capture=raw['capture'], group=raw['group'], mode=mode,
                                 whole_free=fmt(1), half_free=fmt(.5), third_free=fmt(1/3),
                                 half_charged=fmt(.5, .1, .25), third_charged=fmt(1/3, .1, .25)))
    save(root / 'exposure.csv', rows)
    save(root / 'historical.csv', historical())


if __name__ == '__main__':
    report(Path(sys.argv[1]))

"""Link candidate trials to a checked reference only on exact capture identity."""
from collections import defaultdict
from pathlib import Path
import sys

from controls import records, digest
from audit import emit, require
from review import manifest_for


def publications(folder):
    fields = ('tick','start_s','end_s','requested_s','interrupt','limited','debris','mass_kg')
    return [tuple(row[k] for k in fields) for row in records(folder/'ticks.csv')]


def check(base, capture, extra, baseline):
    pins = defaultdict(dict)
    for row in records(base):
        label, name = row['case'], row['file']
        if name != 'grid':
            require(name not in pins[label], 'duplicate pin')
            pins[label][name] = row['sha256']
    cases = set()
    for path in sorted(capture.glob('*/ground-*' if extra else 'ground-*')):
        case = path.parent.name if extra else path.name
        require(case not in cases, 'duplicate case')
        cases.add(case)
        got = dict(manifest_for(path))
        clock = publications(path)
        require(clock and clock == publications(baseline/path.relative_to(capture)),
                f'{case} changed clock, mass or debris count')
        changed = [name for name in sorted(set(got)|set(pins[case]))
                   if got.get(name) != pins[case].get(name)]
        require(not changed, f'{case} needs a fresh audit of {changed}')
        yield dict(case=case, files=len(got), publications=len(clock), pose=got['path.csv'], frames=got['frames.csv'],
                   clock=got['ticks.csv'], pin_table=digest(base))
    require(cases and cases == set(pins), 'incomplete or changed roster')


if __name__ == '__main__':
    reference, nominal, shifted, out = map(Path, sys.argv[1:])
    results = list(check(reference/'refit/inputs.csv', nominal, False, nominal.parent/"stock"))
    results.extend(check(reference/'refit-extras/inputs.csv', shifted, True, shifted.parent/"extras"))
    emit(out, results)
    print(len(results), 'cases', sum(r['files'] for r in results), 'files matched')

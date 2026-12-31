"""Compare both worker counts to the independent frozen model-457 marker set."""
from pathlib import Path
import sys

from reduce import save


def compare(base, records, arm):
    expected = records.stock()
    results = []
    for w in ['4', '1']:
        for case in records.SATURN:
            original = expected[case]
            stock = records.load(base / 'stock' / w, case, False)
            assert not records.differences(original, stock), case
            trial = records.load(base / arm / w, case)
            assert all(r['reversals'] == '0' for r in trial)
            changes = records.differences(original, trial)
            assert not {'start_s', 'end_s', 'time_s', 'limited'} & changes.keys(), (arm, w, case)
            if case == 'fly':
                assert not changes
            for key, (tick, old, new, count) in changes.items():
                results.append(dict(workers=w, case=case, field=key, tick=tick,
                                    stock=old, trial=new, changed=count))
        for case in records.PAIRS | records.GROUND:
            control = records.load(base / arm / ('controls-' + w), case)
            assert not records.differences(expected[case], control), (w, case)
        for suffix in ['trace', 'work']:
            name = f'160-{suffix}.csv'
            assert (base / 'stock' / w / name).read_bytes() == (base / arm / w / name).read_bytes()
    save(base / arm, 'changes.csv', results)


if __name__ == '__main__':
    sys.path.insert(0, str(Path(sys.argv[2]).resolve()))
    import records
    compare(Path(sys.argv[1]), records, sys.argv[3])

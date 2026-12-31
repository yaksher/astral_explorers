"""Check the raw observer stream independently and emit compact per-side records."""
import csv
from math import dist, isfinite, sqrt
from pathlib import Path
import sys

if not __debug__:
    raise RuntimeError("Assertions required")

SCHEMA = {
    'internal': "clips first_clip first_set jx jy jz mx my mz",
    'match': "centroid allowance left positive signed absorbed clips ratio set plastic damage first_set offered_j offered_m applied_j applied_m delta_j delta_m peak_force pressure_centroid",
    'body': "mass parts revision jam set plastic damage max_set max_plastic max_damage seized peak strikes jx jy jz mx my mz budget work lost remaining tail stored damping vx vy vz lx ly lz",
    'state': "epoch collisions debris solves bypass clearance attempts accepted handoffs transfers peak loss closing jx jy jz dissipated opening",
    'prepared': "nx ny nz offset_a offset_b speed_a speed_b axial_a axial_b restitution",
    'pose': "epoch angle intended wx wy wz x y z axial",
    'rim': "a b feature_a feature_b ax ay az bx by bz closing"
}


def records(lines, rate=120):
    out = {}
    for row in csv.reader(lines):
        if not row:
            continue
        kind, *data = row
        if kind == 'case':
            speed, spin = map(float, data)
            arm = 'live'
        elif kind == 'arm':
            arm, hz = data
            assert int(hz) == rate and arm in ('false', 'true')
        elif kind in SCHEMA:
            names = SCHEMA[kind].split()
            split = len(data) - len(names)
            assert split == {'body':2, 'internal':2, 'match':2, 'state':1, 'prepared':0, 'pose':1, 'rim':1}[kind]
            key = (speed, spin, arm, kind, *data[:split])
            assert key not in out, key
            out[key] = dict(zip(names, map(float, data[split:])))
            assert all(map(isfinite, out[key].values()))
    return out


def vector(row, prefix):
    return tuple(row[prefix + c] for c in 'xyz')


def norm(row, prefix):
    return sqrt(sum(x * x for x in vector(row, prefix)))


def validate(raw, rate):
    """The live first touch and both replayed patches must agree bit for bit."""
    expected = {(1., .0201), (1.8, .0201)}
    if rate == 120:
        expected = {(v, w) for v in (.5, 1., 1.8) for w in (.0199, .0201)}
    assert {(k[0], k[1]) for k in raw} == expected
    rows = []
    for v, w in sorted(expected):
        high = w > .02
        def live(*suffix):
            return raw[v, w, 'live', *suffix]
        prepared = live('prepared')
        t0 = live('state', 'live')['epoch']
        assert max(prepared['offset_a'], prepared['offset_b']) < 2.2e-7
        assert prepared['restitution'] == 0
        for side in '01':
            pose = live('pose', side)
            assert pose['epoch'] == t0 and abs(pose['axial'] - w) < 1e-12
            assert abs(pose['angle'] - w * t0) < 1e-9
        for arm in ('false', 'true'):
            def get(*suffix):
                return raw[v, w, arm, *suffix]
            coupled = arm == 'true' or not high
            assert get('prepared') == prepared
            for i in '0123':
                assert get('rim', i) == live('rim', i)
                assert abs(get('rim', i)['closing'] - v) < .0001
            entry = get('state', 'entry')
            release = get('state', 'release')
            end = get('state', 'tail')
            if arm == 'false':
                assert entry == live('state', 'live')
            assert entry['epoch'] == t0
            assert end['epoch'] == release['epoch'] + .125
            assert end['solves'] == end['collisions'] == 1
            assert end['bypass'] == int(high and coupled)
            assert end['debris'] == end['handoffs'] == 0
            assert end['attempts'] >= end['accepted']
            if coupled:
                assert norm(entry, 'j') == end['transfers'] == 0
                assert end['accepted'] > 0 and release['epoch'] > t0 and release['opening'] > 0
            else:
                assert end['accepted'] == 0 and end['transfers'] == 8 and release == entry
                assert abs(release['opening']) < 1e-7
            released = [get('body', 'release', i) for i in '01']
            reduced = 1 / sum(1 / s['mass'] for s in released)
            incident = .5 * reduced * entry['closing']**2
            missing = incident - .5 * reduced * release['opening']**2
            ledger = release['dissipated'] + sum(s['stored'] for s in released)
            share = sum(s['budget'] + s['damping'] + s['plastic'] for s in released)
            assert abs(ledger - missing) < 1e-6 * incident
            assert abs(share + release['loss'] - release['dissipated']) < 1e-6
            for i in '01':
                initial = live('body', 'initial', i)
                if arm == 'false':
                    assert get('body', 'entry', i) == live('body', 'live', i)
                at = get('body', 'release', i)
                b = get('body', 'tail', i)
                m = get('internal', 'tail', i)
                assert b['parts'] == initial['parts'] == (500 if i == '0' else 50)
                assert b['revision'] == initial['revision']
                assert b['seized'] == b['jam'] == initial['set'] == initial['damage'] == 0
                assert (b['set'] > 0) == (b['plastic'] > 0) == (b['damage'] > 0) == (v >= 1.)
                assert (at['set'] > 0) == (coupled and v >= 1.)
                assert b['strikes'] == (0 if coupled else 4)
                assert dist(vector(b, 'j'), [a * (1 if i == '1' else - 1) for a in vector(end, 'j')]) < 1e-7
                delta_l = [a - z for a, z in zip(vector(b, 'l'), vector(initial, 'l'))]
                assert dist(delta_l, vector(b, 'm')) < 1e-6
                assert abs(b['budget'] - b['work'] - b['lost'] - b['remaining']) < 1e-6
                if coupled:
                    assert m['clips'] == b['budget'] == b['work'] == 0
                else:
                    assert m['clips'] > 0 and m['first_clip'] > m['first_set']
                    assert abs(b['work'] - b['stored'] - b['plastic'] - b['damping']) < 1e-5
                if rate > 120:
                    assert t0 < m['first_set'] < end['epoch']
                    assert b['set'] == b['max_set']
                    if coupled:
                        assert m['first_set'] < release['epoch']
                    else:
                        assert release['epoch'] < m['first_set']
                if not high:
                    for kind in ('body', 'internal'):
                        for phase in ('entry', 'release', 'tail'):
                            assert get(kind, phase, i) == raw[v, w, 'false', kind, phase, i]
                rows.append(dict(hz=rate, speed=v, spin=w, arm='skip' if arm == 'true' else 'ordinary', side=i,
                    route='pressure' if coupled else 'strike',
                    impact_s=t0, roll_rad=live('pose', i)['angle'], spin_rad_s=live('pose', i)['axial'],
                    closing=entry['closing'], opening=release['opening'], duration_s=release['epoch'] - t0,
                    pressure_N=end['peak'], clear_trials=end['clearance'], steps=end['accepted'], discarded=end['attempts'] - end['accepted'],
                    handoffs=end['handoffs'], strikes=b['strikes'], J_Ns=norm(b, 'j'), M_Nms=norm(b, 'm'),
                    release_residual_J=ledger - missing, pair_loss_J=end['dissipated'], pad_loss_J=end['loss'], budget_J=b['budget'],
                    release_frame_J=at['stored'] + at['plastic'] + at['damping'] - initial['stored'],
                    frame_J=b['stored'] + b['plastic'] + b['damping'] - initial['stored'],
                    pulse_work_J=b['work'], lost_J=b['lost'], left_J=b['remaining'], nominal_tail_Ns=b['tail'],
                    internal_Ns=norm(m, 'j'), internal_Nms=norm(m, 'm'), clips=m['clips'],
                    first_clip_ms=1000 * (m['first_clip'] - t0) if m['clips'] else '',
                    first_set_ms=1000 * (m['first_set'] - t0) if b['set'] else '',
                    load_ratio=b['peak'], release_set_um=1e6 * at['set'], tail_set_um=1e6 * b['set'],
                    peak_set_um=1e6 * b['max_set'], plastic_J=b['plastic'], stored_J=b['stored'],
                    damping_J=b['damping'], damage=b['damage'], jam=b['jam'], cuts=b['revision'] - initial['revision']))
    return rows


def matches(raw, rate):
    rows = []
    for speed in (1., 1.8):
        for i in '01':
            def get(arm, *key):
                return raw[speed, .0201, arm, *key]
            ordinary = get('false', 'body', 'tail', i)
            pressure = get('true', 'body', 'tail', i)
            for mode in ('accepted', 'native', 'free', 'shape', 'exp', 'centroid'):
                m = get('true', 'match', i, mode).copy()
                if mode == 'accepted':
                    assert abs(m['ratio'] - pressure['peak']) < 1e-8
                    assert abs(m['set'] - pressure['set']) < 1e-10
                    assert abs(m['applied_j'] - norm(pressure, 'j')) < 1e-6
                    # Direct pressure has no deposited pulse credit.
                    for k in ('allowance', 'left', 'positive', 'signed'):
                        m[k] = ''
                else:
                    assert m['allowance'] == ordinary['budget']
                    assert abs(m['signed'] - m['absorbed']) < 1e-6
                    if mode == 'native':
                        assert m['clips'] > 0 and m['left'] == 0
                        assert abs(m['ratio'] / ordinary['peak'] - 1) < .001
                        assert abs(m['set'] / ordinary['set'] - 1) < .001
                        j = norm(get('false', 'internal', 'tail', i), 'j')
                        assert abs(m['applied_j'] / j - 1) < .001
                    else:
                        assert m['clips'] == 0 and m['left'] > 0
                        assert abs(m['positive'] + m['left'] - m['allowance']) < 1e-7
                        if mode != 'free':
                            assert m['delta_j'] < 1e-6 and m['delta_m'] < 1e-10
                            if mode != 'exp':
                                assert abs(m['centroid'] - m['pressure_centroid']) < 1e-12
                            assert (m['set'] > 0) == (mode != 'shape' or speed > 1)
                rows.append(dict(hz=rate, speed=speed, side=i, profile=mode, **m))
    return rows


def write(out, name, rows):
    with (out / name).open('x', newline='') as f:
        writer = csv.DictWriter(f, rows[0], lineterminator='\n')
        writer.writeheader()
        for row in rows:
            writer.writerow({k:format(v, '.12g') if isinstance(v, float) else v for k, v in row.items()})


RATES = (120, 15360, 30720, 61440, 122880, 245760)


def errors(rows):
    common = ('pressure_N', 'J_Ns', 'load_ratio', 'internal_Ns')
    extra = ('pair_loss_J', 'tail_set_um', 'plastic_J', 'damage')
    result = []
    for a in rows:
        if a['spin'] < .02 or a['speed'] < 1 or a['hz'] == RATES[-1]:
            continue
        ref = next(b for b in rows if b['hz'] == RATES[-1] and
                   all(a[k] == b[k] for k in ('speed', 'spin', 'arm', 'side')))
        diff = {k:abs(a[k] / ref[k] - 1) if ref[k] else '' for k in common + extra}
        for k in common:
            if diff[k] != '':
                if a['hz'] == 120:
                    assert diff[k] <= .02
                if a['hz'] == RATES[-2]:
                    assert diff[k] < .001
        result.append({k:a[k] for k in ('hz', 'speed', 'arm', 'side')} | diff)
    return result


def witnesses(raw):
    return [dict(speed=k[0], spin=k[1], point=k[-1], **v,
                 **raw[k[0], k[1], 'live', 'prepared'])
            for k, v in raw.items() if k[2:4] == ('live', 'rim')]


def collect(path):
    rows = []
    replays = []
    for rate in RATES:
        root = path / str(rate)
        log = (root / 'events.log').read_text()
        assert '1 passed' in log and '3 passed' in (root / 'controls.log').read_text()
        raw = records(log.splitlines(), rate)
        checked = validate(raw, rate)
        if rate == 120:
            baseline = raw
            rims = witnesses(raw)
            assert len(rims) == 24
        else:
            for k, v in raw.items():
                if k[2] == 'live':
                    assert v == baseline[k], k
        for row in checked:
            if rate > 120 and row['side'] == '0':
                other = next(r for r in checked if r['speed'] == row['speed']
                             and r['arm'] == row['arm'] and r['side'] == '1')
                assert other['first_set_ms'] < row['first_set_ms']
        if rate in (15360, 30720):
            replays.extend(matches(raw, rate))
        rows.extend(checked)
    for coarse, fine in zip(replays[:24], replays[24:], strict=True):
        assert (coarse['speed'], coarse['side'], coarse['profile']) == (fine['speed'], fine['side'], fine['profile'])
        for key in ('ratio', 'applied_j', 'peak_force', 'set'):
            if fine[key]:
                assert abs(coarse[key] / fine[key] - 1) <= .02
            else:
                assert coarse[key] == 0
    return rows, replays, errors(rows), rims


if __name__ == '__main__':
    source = Path(sys.argv[1])
    output = source / (sys.argv[2] if len(sys.argv) > 2 else 'results')
    tables = collect(source)
    output.mkdir()
    for name, data in zip(('pairs.csv', 'history.csv', 'relative-errors.csv', 'witnesses.csv'), tables):
        write(output, name, data)
        print(name, len(data))

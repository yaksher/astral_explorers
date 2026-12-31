"""Recompute analytic witnesses, check each decision and compare one/four-worker exports."""
import argparse
import csv
import gzip
import io
import itertools
import math
from pathlib import Path

T = 0.005843
SLOP, BAND = 50e-6, 120e-6
CASES = ('quad20', 'quad200', 'return20', 'return200')
BOOL = ('false', 'true')
HORIZONS = (0.25, 0.5, 0.8, 1.0)
# Scalar inputs only, borrowed from 21-cut-depth. These define new axial cubics.
STRESS = {
    'stress53': (0.0058426434562076635, -0.0000499997583869316, -0.3820613592062667,
                 0.0051839788852295, -67.8610197259089),
    'stress56': (0.005912917889631997, -1.3021138329511384, -1.5580491116537107,
                 -4.304173337188466e-12, -32.14286465920172),
    'stress58': (0.004769289730144344, -0.0020217906296573496, -1.0790690407190462,
                 12.026708655775142, 15.296015547063378),
}


def near(a, b, tol=1e-12):
    assert abs(float(a) - float(b)) <= tol, (a, b)


def floats(row, names):
    return [float(row[k]) for k in names.split()]


def roots(a, b, c):
    """Real derivative roots of a cubic gap."""
    if a == 0:
        return [-c / b] if b else []
    disc = b * b - 4 * a * c
    if disc < 0:
        return []
    q = -0.5 * (b + math.copysign(math.sqrt(disc), b))
    return [q / a, c / q] if q else [0.]


def cubic(t, start, v, b, c):
    # g = start + v*t*u + b*u^2 + c*u^3 in normalized time.
    def sample(u):
        return start + u * (t*v + u*(b + u*c)), v + u*(2*b + u*3*c)/t
    return t, sample, roots(3*c, 2*b, v*t)


def reference(name):
    if name == 'fast':
        return T, lambda u: (-0.05*T*u, -0.05), []
    if name in STRESS:
        t, start, end, v, w = STRESS[name]
        return cubic(t, start, v, 3*(end-start)-t*(2*v+w), 2*(start-end)+t*(v+w))
    d = 200e-6 if name.endswith('200') else 20e-6
    if name.startswith('quad'):
        return T, lambda u: (-d*u*u, -2*d*u/T), []
    return T, lambda u: (-16*d*u*u*(1-u)**2, -32*d*u*(1-u)*(1-2*u)/T), [0.5]


def limits(curve, lo, hi):
    """Extrema split the span into monotone pieces. Report elapsed time since lo."""
    t, sample, turns = curve
    nodes = sorted([lo, hi] + [u for u in turns if lo < u < hi])
    peak = min(nodes, key=lambda u: sample(u)[0])

    def crossing(depth):
        for j, end in enumerate(nodes):
            if -sample(end)[0] < depth:
                continue
            if j == 0:
                return 0., sample(lo)[1]
            left = nodes[j - 1]
            for _ in range(60):
                m = (left + end) / 2
                if -sample(m)[0] >= depth:
                    end = m
                else:
                    left = m
            return (end-lo)*t, sample(end)[1]
        return None, None

    return [-sample(peak)[0], (peak-lo)*t, *crossing(SLOP), *crossing(BAND)]


def decision(r):
    return r['decision'] if r['decision'] != 'hit' else ('start' if r['time']=='0' else 'end')


def check_spans(pair, sweep):
    def keyed(rows, key):
        result = {(r['case'], int(r['pieces']), int(r['index']), r['reverse'], r['prior'], key(r)): r
                  for r in rows}
        assert len(result) == len(rows)
        return result

    queries = keyed(pair, lambda r: float(r['until']))
    trials = keyed(sweep, lambda r: r['supported'])
    outputs = [['case','pieces','index','until','peak_m','peak_s','first50_s','v50_mps',
                'first120_s','v120_mps','pair_new','pair_prior','sweep_new','sweep_supported']]
    for name in [*CASES, 'fast', *STRESS]:
        curve = reference(name)
        t, sample, _ = curve
        for n in ([1, 2, 4] if name in CASES else [1]):
            for i in range(n):
                dt = t/n
                g0, v0 = sample(i/n)
                g1, v1 = sample((i+1)/n)
                chord = (g1-g0)/dt
                drift = v0-chord
                q = -16*(200e-6 if name=='return200' else 20e-6)/T/n**3 if name.startswith('return') else 0.
                immediate = v0 < -0.025
                closing = v1 < -1e-5 or -g1 > SLOP
                base = (name, n, i)
                block = {h: [*base, h, *limits(curve, i/n, (i+h)/n)] for h in HORIZONS}
                labels = []
                for reverse, prior in itertools.product(BOOL, BOOL):
                    key = (*base, reverse, prior)
                    nx = -1 if reverse=='true' else 1
                    aligned = prior=='true' and v1 < 0.
                    for horizon in HORIZONS:
                        r = queries.pop((*key, horizon))
                        for k, expected in zip('dt g0 g1 v0 v1 chord drift cubic quartic nx0 nx1 alignment'.split(),
                                               [dt,g0,g1,v0,v1,chord,drift,drift+v1-chord,q,nx,nx,1]):
                            near(r[k], expected)
                        assert 0 <= float(r['path_error']) < 1e-12
                        route = 'aligned' if aligned else 'parallel+curved-slide'
                        assert r['branch'] == ('' if immediate else route), r
                        end = horizon == 1 and (aligned or closing)
                        expect = 'start' if immediate else 'end' if end else 'clear'
                        assert decision(r) == expect, r
                        if expect != 'clear':
                            near(r['nx'], nx)
                            near(r['depth'], -(g0 if immediate else g1))
                            near(r['time'], 0 if immediate else dt)
                        else:
                            assert not any(r[k] for k in ('time','nx','depth'))
                        if reverse == 'false':
                            block[horizon].append(expect)
                    for supported in BOOL:
                        w = trials.pop((*key, supported))
                        for k, expected in zip('dt g0 g1 v0 v1 drift burn'.split(),[dt,g0,g1,v0,v1,drift,0]):
                            near(w[k], expected)
                        assert w['projected']=='false'
                        kind = 'curved' if abs(drift)*dt/4 > SLOP/2 else 'uniform'
                        tags = [kind]
                        if prior=='true':
                            tags.append('prior')
                        if supported=='true':
                            tags.append('supported')
                        if immediate and supported=='false':
                            expect = 'start'
                            tags.append('simultaneous')
                        elif immediate and -v0*dt > BAND:
                            expect = 'retry'
                            tags.append('cap')
                        else:
                            expect = 'end' if immediate or closing else 'clear'
                            if not immediate:
                                tags.extend(['aligned'] if aligned and kind=='curved'
                                            else ['parallel', kind+'-slide'])
                        assert w['branch']=='+'.join(tags) and decision(w)==expect, w
                        near(w['time'], -119e-6/v0 if expect=='retry' else 0 if expect=='start' else dt)
                        hit = expect in ('start','end')
                        assert int(w['contacts']) == (4 if hit else 0)
                        if hit:
                            near(w['depth'], -(g0 if expect=='start' else g1))
                            near(w['nx'], nx)
                        if reverse=='false' and supported==prior:
                            labels.append(w['branch']+' '+expect)
                for horizon, row in block.items():
                    outputs.append(row + (labels if horizon == 1 else ['', '']))
    assert not (queries or trials)
    for name in ('quad200', 'return200'):
        row, = [row for row in outputs if row[:4]==[name,1,0,1.]]
        for depth, measured in ((SLOP,row[6]), (BAND,row[8])):
            u = math.sqrt(depth/200e-6)
            if name=='return200':
                u = (1-math.sqrt(1-u))/2
            near(measured, u*T)
    return outputs


def check_prefix(rows):
    expected = set(itertools.product([20e-6,200e-6], HORIZONS[:-1], BOOL, ['other-first','focus-first']))
    for r in rows:
        d, h, choice = floats(r, 'depth until time')
        expected.remove((d,h,r['prior'],r['order']))
        assert r['decision']=='ok' and (r['slots'],r['focus'])==('4','0')
        near(choice, h*T)
        near(r['at_choice'], d*h*h)
        assert ('prior' in r['branch']) == (r['prior']=='true')
        assert 'cap' not in r['branch']
    assert not expected


def check_live(rows):
    out = [['ship','initial','pieces','first_route','first_point_mps','later_slides','peak_pre_m',
            'peak_post_m','peak_public_m','public_excess50_m','pre_over50','pre_over120','public_over50']]
    expected = set(itertools.product(['BaDa','Ga'], ['0','-0.05'], [1,2,4,8]))
    for (ship, initial, n), block in itertools.groupby(rows, lambda r:(r['ship'],r['initial'],int(r['pieces']))):
        expected.remove((ship,initial,n))
        live = list(block)
        touch = initial=='-0.05'
        before, after, public = [], [], []
        for i in range(n):
            part = [r for r in live if int(r['index']) == i]
            zero = touch and i==0
            phases = ['start'] + (['accepted','after'] if zero else []) + ['accepted','after','publish']
            assert [r['phase'] for r in part] == phases
            start, accept, finish, publish = part[0], *part[-3:]
            near(start['time'], 1/60+i*T/n)
            near(start['centre_velocity'], initial if not i else public[-1]['centre_velocity'])
            near(start['static_depth'], 0. if not i else public[-1]['static_depth'])
            if zero:
                assert part[1]['branch']=='curved+simultaneous' and part[1]['decision']=='0'
                near(part[1]['point_velocity'], -0.05)
                near(part[1]['time'], start['time'])
                near(part[2]['point_velocity'], 0., 1e-9)
                assert part[2]['loaded']=='1'
            branch = 'curved+parallel+curved-slide'
            if zero:
                branch = ('uniform+prior+supported+parallel+uniform-slide'
                          if ship=='Ga' and n>=4 else 'curved+prior+supported+aligned')
            assert accept['branch']==branch and int(accept['loaded'])==int(zero)
            assert int(accept['rows']) > 0 and float(accept['point_velocity']) < 0
            assert float(accept['mass_a']) < float(start['mass_a']) and float(accept['thrust']) > 0
            near(accept['row_depth'], accept['static_depth'])
            near(accept['decision'], T/n)
            near(accept['dt'], T/n)
            for r in part[-3:]:
                near(r['time'], 1/60+(i+1)*T/n)
                near(r['nx'], 1.)
            assert finish['static_depth']==publish['static_depth']
            before.append(accept)
            after.append(finish)
            public.append(publish)
        assert len(live)==4*n+2*touch
        peak, corrected, final = [max(float(r['static_depth']) for r in g) for g in [before, after, public]]
        assert (peak>BAND)==(n<=2)
        def over(group, depth):
            return sum(float(r['static_depth'])>depth for r in group)
        out.append([ship,initial,n,before[0]['branch'],before[0]['point_velocity'],n-1,
                    peak,corrected,final,final-SLOP,over(before,SLOP),over(before,BAND),over(public,SLOP)])
    assert not expected
    return out


def check_paths(rows, live):
    out = [['ship','initial','v0_mps','v1_mps','dot','peak_m','peak_s','first50_s','v50_mps',
            'first120_s','v120_mps','max_error_m']]
    expected = set(itertools.product(['BaDa','Ga'], ['0','-0.05']))
    for (ship, initial), group in itertools.groupby(rows, lambda r: (r['ship'], r['initial'])):
        expected.remove((ship, initial))
        points = list(group)
        assert [int(r['j']) for r in points]==list(range(65))
        t, chord, drift, c, q, dot, start, finish, g = floats(
            points[0], 'dt chord drift cubic quartic dot v0 v1 gap')
        near(t,T)
        near(dot,1.)
        near(start,0.,1e-9)
        assert finish < -0.025 and q == 0.
        curve = cubic(t, g, chord+drift, -t*(drift+c), t*c)
        error = 0.
        for j,r in enumerate(points):
            near(r['nx'], 1.)
            near(r['plane'], r['gap'])
            error = max(error, abs(curve[1](j/64)[0]-float(r['gap'])))
        assert error < 1e-12, (ship, initial, error)
        event, = [r for r in live if (r['ship'],r['initial'],r['pieces'])==(ship,initial,'1')
                  and r['phase']=='accepted' and r['decision']!='0']
        near(finish,event['point_velocity'],1e-9)
        span = limits(curve,0.,1.)
        near(span[0],event['static_depth'])
        near(span[1],T)
        assert 0. < span[2] < span[4] < T
        out.append([ship,initial,start,finish,dot,*span,error])
    assert not expected
    return out


def main():
    if not __debug__:
        raise SystemExit('Checks require assertions')
    parser = argparse.ArgumentParser()
    parser.add_argument('--raw', type=Path, help='directory containing workers-1 and workers-4')
    parser.add_argument('--save', type=Path, help='write verified results to a new directory')
    args = parser.parse_args()
    results = Path(__file__).with_name('results')
    files = {}

    def read(name):
        file = name+'.csv'
        record = file+'.gz'
        if args.raw:
            data = (args.raw/'workers-1'/file).read_bytes()
            assert data == (args.raw/'workers-4'/file).read_bytes(), file
        else:
            data = gzip.decompress((results/record).read_bytes())
        files[record] = data
        return list(csv.DictReader(io.StringIO(data.decode())))

    def reduce(file, rows):
        buffer = io.StringIO()
        csv.writer(buffer, lineterminator='\n').writerows(rows)
        files[file] = buffer.getvalue().encode()

    reduce('limits.csv', check_spans(read('pair'), read('sweep')))
    check_prefix(read('prefix'))
    live = read('live')
    reduce('powered.csv', check_live(live))
    reduce('crossings.csv', check_paths(read('path'), live))
    if args.save:
        args.save.mkdir()
    for name, data in files.items():
        compressed = name.endswith('.gz')
        if args.save:
            (args.save/name).write_bytes(gzip.compress(data, mtime=0) if compressed else data)
        else:
            original = (results/name).read_bytes()
            assert data == (gzip.decompress(original) if compressed else original), name
    print('Verified 512 casts, 256 sweeps, 24 competing prefixes, 16 powered runs and 4 powered curves.')


if __name__ == '__main__':
    main()

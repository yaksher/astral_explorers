"""Check the instrumented replay against the frozen controls and reduce its work."""
import csv
import gzip
import hashlib
import json
import re
from math import isclose
import subprocess as sp
import sys

import geometry
from run import OUT, ROOT, sha

OLD = 'a3dbd2096aa7c1c2e0fddb8b438d8f68ce0db683'
POSES = 'ce82068c3fd8f5b29b23a4aad63234e215889165687c70925fb990e3d7374ab1'
REF = {
    '500': 'a065005bb3589bc307e65f11fec43c8e2a9d039aaca80367d28061f30ad5b404',
    '250': 'b8f84c20cfe199d72781df94fdc4afb47c586834163f866db64d7d54f5fea035',
    'fly': '95b106401fd16e5a4ff4b3bd0de3f726804f7e4d29003294bb92b8f994633087',
}


def rows(folder, table):
    with (folder / f'{table}.csv').open() as f:
        return list(csv.DictReader(f))


def write(folder, table, values):
    values = list(values)
    with (folder / f'{table}.csv').open('x') as f:
        out = csv.DictWriter(f, list(values[0]), lineterminator='\n')
        out.writeheader()
        out.writerows(values)


def same(left, right):
    def files(root):
        return {p.name: sha(p) for p in root.iterdir() if p.suffix in ('.csv', '.ter')}
    a, b = files(left), files(right)
    assert {'motion.csv', 'casts.csv', 'markers.csv', 'retry.csv', 'work.csv',
            'paths.csv', 'shapes.csv', 'impulse.csv'} <= set(a)
    assert a == b, (left, right, a.items() ^ b.items())


def archived(name):
    return sp.check_output(['git', 'show', f'{OLD}:benchmarks/encounters/cut-depth/results/{name}'], cwd=ROOT)


def references(folder):
    raw = archived('poses.json.gz')
    assert hashlib.sha256(raw).hexdigest() == POSES
    data = json.loads(gzip.decompress(raw))['500']
    advances = list(csv.DictReader(archived('advances.csv').decode().splitlines()))
    contacts = list(csv.DictReader(archived('contacts.csv').decode().splitlines()))
    stock = folder / '500-shadow-1'
    assert rows(stock, 'markers') == data['markers']
    for seq in (4133, 4287, 4404):
        [base] = [r for r in data['audit'] if r['kind'] == 'cast' and int(r['seq']) == seq-1]
        [step] = [r for r in advances if int(r['seq']) == seq]
        [contact] = [r for r in contacts if int(r['seq']) == seq+1]
        tick, start = base['tick'], base['start']
        [journal] = {r['journal'] for r in data['floor'] if int(r['seq']) == seq and r['journal']}
        payload = bytes.fromhex(data['journals'][journal])
        assert payload[:4] == b'TER\x07'
        for path in (stock, folder/f'500-{tick}-1'):
            assert (path / f'{tick}.ter').read_bytes() == payload
            [cast] = [r for r in rows(path, 'casts') if r['start'] == start and r['dt']==base['dt']
                      and (r['i'], r['j']) == ('27','29')]
            for old, new in [('initial','initial'), ('depth','last'), ('align','alignment'),
                             ('opening','v0'), ('prior','prior'), ('supported','supported'),
                             ('earliest','until')]:
                assert base[old] == cast[new], (old, cast, base)
            assert cast['safe'] == 'false' and cast['fast'] == 'true'
            assert base['route'].removeprefix('curved-') == cast['route']
            assert float(base['finish']) == -float(cast['v1'])
            assert (cast['active']=='true') == (path != stock)
        [motion] = [r for r in rows(stock,'motion') if r['time']==step['time'] and r['phase']=='motion']
        assert abs(float(motion['depth'])-float(step['upper_m'])) < 1e-7
        for prefix, body in [('a','27'),('b','29')]:
            [pose] = [r for r in data['audit'] if r['kind']=='pose' and r['id']==body and int(r['seq'])==seq]
            assert list(map(float,pose['center'].split())) == [float(motion[prefix+k]) for k in 'xyz']
        pushed = [r for r in rows(stock,'impulse') if r['time']==step['time'] and r['seq']==motion['seq']]
        assert isclose(sum(float(r['push']) for r in pushed),float(step['pair_Ns']),abs_tol=1e-6)
        assert isclose(sum(float(r['loss']) for r in pushed),float(contact['loss_J']),abs_tol=1e-6)
        yield dict(tick=tick,stock_seq=seq,epoch=start,span_s=cast['dt'],route=cast['route'],
                   initial_m=cast['initial'],closing_mps=-float(cast['v1']),cap_m=cast['limit'],
                   stock_min_m=step['lower_m'],stock_max_m=step['upper_m'],
                   ground_shift_m=step['moved27_m'],normal_Ns=step['pair_Ns'],loss_J=contact['loss_J'],
                   correction_J=contact['split_J'],journal_sha256=hashlib.sha256(payload).hexdigest())


def check(folder):
    markers, work, retry = (rows(folder, key) for key in ('markers','work','retry'))
    assert markers and len(markers) == len(work)
    for tick, row in enumerate(markers):
        assert int(row['tick']) == tick == int(work[tick]['tick'])
        assert row['reversals'] == '0'
        if tick:
            assert markers[tick-1]['end_s'] == row['start_s']
        if row['limited']=='true':
            assert tick==len(markers)-1
        else:
            assert float(row['end_s']) > float(row['start_s'])
    for a, b in zip(retry, retry[1:]):
        if a['start'] == b['start']:
            assert float(a['dt']) > float(b['dt'])
    # Events are logged only for the observed pair. A failed attempt
    # must have neither an accepted motion nor a pair impulse.
    attempts = {geometry.key(r) for r in retry}
    assert len(attempts) == len(retry)
    for table in ('impulse', 'motion'):
        assert all(geometry.key(r) not in attempts for r in rows(folder, table)
                   if r.get('phase', 'motion') == 'motion')
    for row in retry:
        start, dt, h = (float(row[k]) for k in ('start','dt','next'))
        assert int(row['streak']) <= 8 and int(row['added'])<=32
        if row['action']=='retry':
            assert start < start+h < start+dt
            assert row['rejected']=='false' or h <= 0.5*dt
        else:
            assert row is retry[-1] and markers[-1]['limited']=='true'
            assert work[-1]['halted']=='true'
    assert sum(int(r['retries']) for r in work)==sum(r['action']=='retry' for r in retry)
    for r in rows(folder,'casts'):
        assert int(r['splits'])<=4
        assert float(r['through'])<=float(r['until'])
        if r['safe']=='true':
            assert r['through']==r['until']
    return markers, work, retry


def summary(root, selection):
    for case, mode in selection:
        folder = root/f'{case}-{mode}-1'
        same(folder, root/f'{case}-{mode}-4')
        markers, work, retry = check(folder)
        baseline = root/f'{case}-shadow-1'
        if case in REF:
            assert sha(baseline/'markers.csv')==REF[case]
        old=rows(baseline,'markers')
        divergence=next((i for i,(a,b) in enumerate(zip(old,markers)) if a!=b),None)
        if mode in ('53','56','58'):
            for worker in ('1','4'):
                same(folder,root/f'{case}-{mode}-{worker}-save{mode}')
            assert divergence == int(mode)
        first=next((r for r in rows(folder,'casts') if r['safe']=='false' and r['active']=='true'),None)
        end=markers[-1]
        if mode=='trial' and case.startswith('pair-'):
            assert markers[:-1] == old[:len(markers)-1]
            assert end['limited']=='true' and end['start_s']==end['end_s']
            assert len(retry)==9 and len({r['hash'] for r in retry})==1
            assert retry[-1]['action']=='epoch' and retry[-1]['streak']=='8'
            assert float(first['initial']) > float(first['last']) > .15
        if case in ('500','250') and mode in ('trial','53','56'):
            assert end['limited']=='true' and retry[-1]['action']=='request'
            assert retry[-1]['added']=='32'
        elif not case.startswith('pair-') or mode=='shadow':
            assert end['limited']=='false'
        totals={k:sum(int(r[k]) for r in work) for k in ('trials','casts','refinements','checks','planes','unproven','retries')}
        base=rows(baseline,'work')[:len(work)]
        yield dict(case=case,arm=mode,requests=len(work),end_s=end['end_s'],limited=end['limited'],
                   first_changed=divergence,first_unproven=first and first['tick'],
                   bodies=first and f"{first['i']}/{first['j']}",first_s=first and first['start'],
                   branch=first and first['route'],initial_m=first and first['initial'],
                   proposed_m=first and first['last'],limit_m=first and first['limit'],**totals,
                   recast_earlier=sum(r['rejected']=='false' for r in retry),
                   stock_trials=sum(int(r['trials']) for r in base),
                   stock_casts=sum(int(r['casts']) for r in base),
                   last_action=retry[-1]['action'] if retry else None)


def recovery(root):
    for mode in ('53','56','58'):
        focus=root/f'500-{mode}-1'
        [first]=[r for r in rows(focus,'casts') if r['active']=='true' and r['tick']==mode and
                r['i']=='27' and r['j']=='29' and float(r['dt'])>0.004 and
                float(r['start'])=={'53':0.8995344002190967,'56':0.9416287427675042,'58':0.9819117016021458}[mode]]
        for arm in ('shadow',mode):
            moves=rows(root/f'500-{arm}-1','motion')
            start=float(first['start'])
            end=start+float(first['dt'])
            kept=[r for r in moves if float(r['time'])>start and r['phase']=='motion' and float(r['time'])<=end+1e-10]
            after=[r for r in moves if r['phase']=='cut']
            def measure(k):
                row=next((r for r in after if float(r['time'])>=end+k/60-1e-13),None)
                return (row['time'], 'outside-band' if row['depth']=='-inf' else row['depth']) if row else ('','')
            t0,d0=measure(0)
            t1,d1=measure(1)
            t2,d2=measure(2)
            yield dict(tick=mode,arm=arm,stock_target_s=end,accepted=len(kept),
                       peak_before_target_m=max((float(r['depth']) for r in kept),default=None),
                       at_s=t0,depth_m=d0,one_s=t1,one_m=d1,two_s=t2,two_m=d2)


def powered(root):
    ref = 'ddd4bc10f9f889450bdbc5dd16f10efdc5c0d3d0:benchmarks/encounters/support-span/results/crossings.csv'
    data = sp.check_output(['git','show',ref],cwd=ROOT,text=True)
    for old in csv.DictReader(data.splitlines()):
        case = f"{old['ship']}_{old['initial']}"
        for arm in ('shadow','trial'):
            folder=root/f'{case}-{arm}-1'
            moves=rows(folder,'motion')
            def depth(r):
                return float(r['depth'])
            steps=[r for r in moves if r['phase']=='motion']
            first=max((r for r in steps if r['tick']=='0'),key=depth)
            peak=max(steps,key=depth)
            if arm=='shadow':
                assert abs(depth(first)-float(old['peak_m'])) < 1e-10
                path={}
            else:
                [path]=[p for p in rows(folder,'paths') if geometry.key(p)==geometry.key(peak)]
                assert (depth(peak)>120e-6) == case.startswith('Ga')
                assert not case.startswith('Ga') or path['curved']=='false'
            yield dict(case=case,arm=arm,first_peak_m=first['depth'],peak_m=peak['depth'],
                       tick=peak['tick'],seq=peak['seq'],curved=path.get('curved'),
                       max_publish_m=max(depth(r) for r in moves if r['phase']=='publish'))


def controlled(root):
    for worker in ('1','4'):
        log=(root/f'controls-trial-{worker}/run.log').read_text()
        checks=re.findall(r' peak=(\S+) Proof .*safe: (\w+)',log)
        assert len(checks)==64 and sum(safe=='false' for _,safe in checks)==20
        assert all((float(peak)>50e-6)==(safe=='false') for peak,safe in checks)
        assert log.count('prefix u=')==8 and '6 passed; 2 failed;' in log
    advances=list(csv.DictReader(archived('advances.csv').decode().splitlines()))
    fails=[r for r in rows(root/'500-shadow-1','casts')
           if (r['i'],r['j'],r['safe'])==('27','29','false')]
    for i,seq in enumerate(('4109','4117')):
        [step]=[r for r in advances if r['seq']==seq]
        r=fails[i]
        assert r['start']==step['start'] and abs(float(r['last'])-float(step['upper_m']))<1e-10
        assert (float(step['lower_m'])>float(r['limit']))==bool(i)
        yield dict(tick=r['tick'],seq=r['seq'],stock_seq=seq,route=r['route'],epoch=r['start'],
                   dt_s=r['dt'],through_s=r['through'],limit_m=r['limit'],
                   lower_m=step['lower_m'],upper_m=step['upper_m'])


def packet(root,witnesses):
    for witness in witnesses:
        mode=witness['tick']
        folder=root/f'500-{mode}-1'
        yield mode,dict(witness=witness,**{t:[r for r in rows(folder,t) if int(r['tick'])>=int(mode)]
                       for t in ('shapes','impulse','paths','retry','work','markers')})


if __name__=='__main__':
    assert __debug__
    root=(OUT/sys.argv[1]).resolve()
    dest=(root/sys.argv[2]).resolve()
    assert root.parent==OUT and dest.parent==root
    dest.mkdir()
    witnesses=list(references(root))
    write(dest,'witnesses',witnesses)
    cases=[(case,mode) for case in ('500','250','fly','Ga_0','Ga_-0.05','BaDa_0','BaDa_-0.05',
                                      'pair-head:150','pair-head:126.57','pair-opposed:150')
           for mode in ('shadow','trial')]+[('500',str(k)) for k in (53,56,58)]
    write(dest,'summary',summary(root,cases))
    write(dest,'recovery',recovery(root))
    write(dest,'powered',powered(root))
    write(dest,'first',controlled(root))
    trials=dict(packet(root,witnesses))
    with (dest/'poses.json.gz').open('xb') as raw:
        with gzip.GzipFile(fileobj=raw,filename='',mode='wb',mtime=0,compresslevel=9) as f:
            f.write(json.dumps(trials,separators=(',',':')).encode())
    write(dest,'geometry',geometry.reduce(trials))
    print('REJECTED. Verified the stops, saved replays, workers, terrain and selected shape bounds.')

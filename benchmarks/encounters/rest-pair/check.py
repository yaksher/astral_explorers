"""Check worker, clock, counter, simulation-state and event parity."""
import argparse
import csv
import hashlib
import itertools
from pathlib import Path

def read(path):
    with path.open() as f:
        return list(csv.DictReader(f))

def sha(p):
    with p.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()

def check_deposit(prior):
    manifest = prior/'SHA256SUMS'
    assert sha(manifest) == '9c7b11df1ff8b4d21f2df02f6ce3651936895a65c5dc363173aee8505a496ec0'
    count = 0
    for line in manifest.read_text().splitlines():
        digest, file = line.split('  ', 1)
        if file.startswith(('after/', 'before/', 'control/', 'late/')):
            assert sha(prior/file) == digest, file
            count += 1
    return count

def compare(a, b):
    assert len(a) == len(b), (len(a), len(b))
    for row, ref in zip(a,b):
        assert all(row[k]==ref[k] for k in row), (row,ref)

def gaps(d, prior):
    samples = []
    with (d/'shapes.txt').open() as f:
        next(f)
        for line in f:
            tick, call, _, phase, count, gap, *_ = line.split(',', 6)
            assert int(count) == 6
            if int(tick) >= 607 and phase == 'publish':
                samples.append(dict(tick=tick, call=call, a='10', b='11', gap=gap,
                                    rest_a='false', rest_b='false'))
    assert len(samples) == 6594
    compare(samples, read(prior/'late/replay/gaps.csv'))

def check(root, prior):
    left, right = (root/f'workers-{n}' for n in (1,4))
    files = lambda d: sorted(p.relative_to(d) for p in d.glob('*/*') if p.is_file())
    assert files(left) == files(right)
    for name in files(left):
        assert sha(left/name)==sha(right/name), name
    for case, ticks in [('500',7200), ('250',1800), ('fly',1800)]:
        natural = read(right/f'natural-{case}'/'calls.csv')
        modes = ['natural','common','game']
        if case != '500':
            modes.append('long-game')
        for mode in modes:
            key = mode+'-'+case
            d = right/key
            calls = read(d/'calls.csv')
            events = read(d/'events.csv')
            targets = 7200 if mode=='long-game' else ticks
            assert len(calls) >= targets
            assert set(int(c['tick']) for c in calls) == set(range(targets))
            assert sum(int(r['starts']) for r in calls)==len(events)==int(calls[-1]['hits'])
            for a,b in itertools.pairwise(calls):
                assert a['end']==b['start']
                if a['tick']==b['tick']:
                    assert mode=='common' and a['request']==b['request'] and a['request']!=a['end']
                elif mode=='common':
                    assert a['request']==a['end']
            if mode in ('common','natural'):
                old = prior/'after'/('long-'+key if case=='500' else 'windows/'+key)
                compare(calls,read(old/'windows.csv'))
                assert sha(d/'last.ter')==sha(old/'last.ter')
            elif mode == 'long-game':
                assert len(calls)==7200
                assert calls[:ticks]==read(right/f'game-{case}'/'calls.csv')
                assert events==read(right/f'game-{case}'/'events.csv')
            else:
                # Pilot control sampling affects the pre-pitch state hash only.
                assert len(calls)==len(natural)
                assert [int(x['tick']) for x,y in zip(calls,natural) if x!=y] == (
                    list(range(120)) if case=='fly' else [])
                for x,y in zip(calls,natural):
                    assert dict(x,state=y['state'])==y
                for name in ('events.csv','last.ter'):
                    assert sha(d/name)==sha(right/f'natural-{case}'/name)
            late = [r for r in events if int(r['tick'])>=600]
            if key=='common-500':
                compare(late,read(prior/'late/replay/events.csv'))
                gaps(d,prior)
                assert len(late)==4136
            tail = calls[-1]
            yield dict(case=key, calls=len(calls), shorts=sum(c['request']!=c['end'] for c in calls),
                       end=tail['end'], hits=len(events), after_600=len(late),
                       after_1800=sum(int(r['tick'])>=1800 for r in late),
                       trials=sum(int(c['trials']) for c in calls), casts=sum(int(c['casts']) for c in calls),
                       edits=tail['edits'],debris=tail['debris'],parked=tail['parked'],state=tail['state'],
                       last_start=events[-1]['tick'],
                       last_moving=max(int(c['tick']) for c in calls if c['debris']!=c['parked']),
                       first_vs_natural=next((x['tick'] for x,y in zip(calls,natural) if x!=y), ''))

def table(path, rows):
    rows=list(rows)
    with path.open('x') as f:
        writer=csv.DictWriter(f,fieldnames=rows[0],lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('report',type=Path)
    p.add_argument('coast',type=Path)
    p.add_argument('out',type=Path)
    args=p.parse_args()
    print('Prior inputs checked:',check_deposit(args.coast))
    table(args.out,check(args.report,args.coast))

"""Recover missing neighbors with an existing, unmodified model 457 observer."""
import csv
import gzip
import hashlib
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[2]
OUT=ROOT/'dist/21-floor-feasible'
INPUT=OUT/'inputs'
sys.path.insert(0,str(INPUT/'impact-depth'))
import record
record.REPO=ROOT
PIN='c2ed502a7d7a812f543fba1dd8edbdbf47cad335f1cd2f2ec3036dc30aa0bd7e'
TICKS=list(range(42,54))+list(range(56,62))


def read(path):
    with path.open() as f:
        yield from csv.DictReader(f)


def pin(d):
    p=d/'tests'
    assert record.sha(p)==PIN==(d/'tests.sha256').read_text().split()[0]
    assert (d/'overlay.txt').read_text().split()[0]==record.REVS['after']
    return p


def extract(d, archive):
    v=archive['500']
    clocks=list(read(d/'clock.csv'))
    assert all(r['common']=='true' for r in clocks)
    # Changing the detailed tick list only changes observer serial numbers.
    # Preserve execution order at repeated epochs, including zero durations.
    mapping={}
    for tick in ('53','56','57','58','59','60','61'):
        original=[r for r in v['clock'].values() if r['tick']==tick]
        now=[r for r in clocks if r['tick']==tick]
        for a,b in zip(original,now,strict=True):
            assert all(a[k]==b[k] for k in a if k!='seq')
            mapping[b['seq']]=a['seq']
    dates={r['seq']:r for r in clocks}
    follow={'4077','4078','4287','4403','4404','4410','4552'}
    points=[]
    early=[]
    for r in read(d/'shapes.csv'):
        t=dates[r['seq']]
        if 42<=int(t['tick'])<=51 and r['id'] in ('27','29') and t['phase'] in ('accepted','cut','publish'):
            early.append(dict(r,epoch=t['time'],phase=t['phase'],tick=t['tick']))
        q=mapping.get(r['seq'])
        if q in follow:
            item=dict(r,seq=q)
            if item['id'] in ('27','29'):
                assert item in v['shapes']
            points.append(item)
    for q in follow:
        ids={int(r['id']) for r in points if r['seq']==q}
        assert ids==set(range(int(v['clock'][q]['bodies']))),(q,ids)
    old=[]
    for r in read(d/'floor.csv'):
        s=dates[r['seq']]
        if s['phase']=='accepted' and int(s['tick'])<52 and r['id'] in ('27','29'):
            old.append(dict(r,tick=s['tick']))
    return dict(early=early,neighbors=points,prior=old)


def run(observer, dest):
    exe=pin(observer)
    dest.mkdir()
    with gzip.open(INPUT/'cut-depth/results/poses.json.gz') as f:
        archive=json.load(f)
    assert archive['source']==record.REVS['after']
    for n in ('1','4'):
        with TemporaryDirectory(dir=dest) as scratch, (dest/(n+'.log')).open('w') as log:
            d=Path(scratch)
            e=record.env(d)
            e.update(IMPACT_OUT=str(d),IMPACT_ROOT=(observer/'source.txt').read_text(),
                     IMPACT_SPEED='500',IMPACT_TICKS=','.join(map(str,TICKS)),ASTRAL_PHYSICS_THREADS=n)
            subprocess.run([exe,'--ignored','::witness::impact_depth','--nocapture'],
                           env=e,cwd=ROOT,stdout=log,stderr=subprocess.STDOUT,check=True)
            digests={}
            for p in sorted(d.glob('*.csv')):
                with p.open('rb') as f:
                    digests[p.stem]=hashlib.file_digest(f,'sha256').hexdigest()
            for k in ('markers','starts'):
                assert digests[k]==archive['500']['digests'][k],k
            assert len(digests)==9
            print(n,'all 181 markers and starts matched',flush=True)
            if n=='1':
                paired=digests
                data=extract(d,archive)
            else:
                assert paired==digests
        assert '1 passed; 0 failed;' in (dest/(n+'.log')).read_text()
    data.update(pin=PIN,workers=['1','4'],digests=paired,ticks=TICKS)
    (dest/'neighbors.json.gz').write_bytes(gzip.compress(
        json.dumps(data,separators=(',',':')).encode(),compresslevel=9,mtime=0))


if __name__=='__main__':
    run(Path(sys.argv[1]).resolve(),OUT/sys.argv[2])

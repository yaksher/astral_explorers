"""Repeat workloads on private copies, never on a shared Cargo executable."""
import gzip
import hashlib
import shutil
import sys

from lab import OUT, LATE, run, sha, ROOT, record
import lzma
import subprocess as sp
from tempfile import TemporaryDirectory


def compress(p):
    with p.open('rb') as f, gzip.open(str(p)+'.gz','wb',compresslevel=2) as z:
        shutil.copyfileobj(f,z)
    with gzip.open(str(p)+'.gz','rb') as f:
        assert hashlib.file_digest(f,'sha256').hexdigest()==sha(p)
    p.unlink()


def pair(out, mode, speed, until, ticks, trial):
    for n in ('1','4'):
        print(out.name,mode,speed,until,trial,n,flush=True)
        d = out / f'{trial}-{mode}-{speed}-{n}'
        run(out,mode,n,speed,until,ticks,trial)
        assert 'test result: ok.' in (d/'run.log').read_text()
        if n=='1':
            first=d
        elif mode!='tests':
            with (d/'matches.txt').open('w') as log:
                for p in sorted(d.iterdir()):
                    if p.name in ('matches.txt','run.log'):
                        continue
                    f=first/p.name
                    assert sha(p)==sha(f),(f,p)
                    print(sha(f),f.name,file=log)
                    p.unlink()
                    if f.stat().st_size>1024*1024 and mode in ('witness','birth'):
                        compress(f)


def late(out):
    sys.path.insert(0,str(LATE))
    import replay
    dest = out/'frozen'
    dest.mkdir()
    pin = out/'observer'
    assert sha(pin) == (out/'pin.sha256').read_text().split()[0]
    rows = []
    with lzma.open(LATE/'snapshots.xz','rb') as stream:
        for ref in replay.read(LATE/'expected.csv'):
            begin = ref['first']
            before = stream.read(int(ref['bytes']))
            assert hashlib.sha256(before).hexdigest()==ref['sha256']
            seed = OUT/'dry4/base-common-500-1'/(begin+'.kss')
            new = seed.read_bytes()
            assert before[:4]==new[:4]==b'KSS4' and before[8:]==new[8:]
            assert [int.from_bytes(b[4:8],'little') for b in [before,new]]==[457,459]
            for n in ['1','4']:
                d=dest/(begin+'-'+n)
                d.mkdir()
                with TemporaryDirectory(dir=d) as tmp, (d/'run.log').open('w') as log:
                    e=record.env(tmp)
                    e.update(REST_MODE='common',REST_CASE='500',REST_SEED=str(seed),
                             REST_BEGIN=begin,REST_TICKS=ref['stop'],REST_OUT=str(d),
                             RIM_CHECK='1',ASTRAL_PHYSICS_THREADS=n)
                    sp.run([pin,'--ignored','--exact','flight::intercraft::observer::follow'],
                           env=e,cwd=ROOT,stdout=log,stderr=sp.STDOUT,check=True)
                for name in replay.FILES:
                    assert sha(d/name)==ref[name],(d,name)
                rows.append(dict(start=begin,workers=n,files=len(replay.FILES),stock=ref['sha256'],dry=sha(seed)))
        assert not stream.read(1)
    replay.table(dest/'checked.csv',rows)
    replay.table(dest/'cycles.csv',replay.cycles(dest))
    assert (dest/'cycles.csv').read_bytes() == (LATE/'cycles.csv').read_bytes()


if __name__=='__main__':
    out = OUT/sys.argv[1]
    if sys.argv[2]=='late':
        late(out)
    elif sys.argv[2]=='birth':
        pair(out,'birth','500','66','55,56,57,58,59,60,61,62,63,64,65','trial')
    elif sys.argv[2]=='early':
        for speed in ['500','250']:
            for trial in ['base','trial']:
                pair(out,'witness',speed,'181','0,1,2,30,31,32,33,34,35,36,37,38',trial)
    elif sys.argv[2]=='refined':
        for speed in ('500','250'):
            pair(out,'witness',speed,'181','0,1,2,30,31,32,33,34,35,36,37,38','trial')
        if out.name=='dry5':
            pair(out,'tests','all','0','0','trial')
            for mode in ('game','common'):
                for speed in ('500','250','fly'):
                    pair(out,mode,speed,'7200' if mode=='game' or speed=='500' else '1800','0','trial')
    elif sys.argv[2]=='long':
        pair(out,'tests','all','0','0','trial')
        for mode in ['game','common']:
            for speed in ['500','250','fly']:
                for trial in ['base','trial']:
                    pair(out,mode,speed,'7200' if mode=='game' or speed=='500' else '1800','0',trial)
    else:
        raise SystemExit('unknown run type')

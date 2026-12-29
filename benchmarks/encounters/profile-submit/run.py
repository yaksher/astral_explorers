"""Frozen 250 m/s confirmation. The launch and parity code comes from the screened study."""
import datetime
import os
from pathlib import Path
import random
import shutil
import sys
import time
import zipfile

if not __debug__:
    raise RuntimeError('Assertions must be enabled')
study = Path(__file__).resolve().parent
prior = study.parent/'profile-lunar'
source = Path(sys.argv[2]).resolve()
dest = Path(sys.argv[4]).resolve()/'series'
assert Path(sys.argv[1]).resolve() == source/'build'
assert not dest.is_relative_to(source)
with zipfile.ZipFile(prior/'evidence.zip') as archive:
    for name in ['capture.py','verify.py','series.py','inputs.csv','identity.csv']:
        key = 'method/'+name
        assert (source/key).read_bytes() == archive.read(key)
    for name in ['inputs.csv','identity.csv']:
        assert (source/'method'/name).read_bytes() == (prior/name).read_bytes()
    for name in ['frames.csv','steps.csv','frames.csv.err']:
        key = 'checks/base/250/timeline/'+name
        assert (source/key).read_bytes() == archive.read(key)
    frozen = archive.read('frozen.log').decode().splitlines()
sys.dont_write_bytecode = True
sys.path.insert(0,str(source/'method'))
from series import arms, check, digest, launch, rows, timeline


def order():
    rng = random.Random(2909250)
    yield 'launch,block,pair,first,arm'
    for block in range(6):
        first = arms*5
        rng.shuffle(first)
        for i, starter in enumerate(first):
            pair = 10*block+i
            for j, arm in enumerate(sorted(arms,key=lambda a:a!=starter)):
                yield f'{2*pair+j+1:03},{block+1},{pair+1},{starter},{arm}'


def eligible():
    check()
    assert len(rows(prior/'inputs.csv')) == 295
    for arm in arms:
        name = f'checks/{arm}/250/timeline'
        ref = source/name
        timeline(ref,'250')
        hashes = [digest(ref/file) for file in ('frame.kfr','frame.png')]
        assert ' '.join([name,*hashes]) in frozen
        print(name,*hashes,flush=True)
    assert (study/'order.csv').read_text().splitlines() == list(order())
    assert shutil.disk_usage(dest).free > 2**31


def run():
    assert (dest/'preflight.log').stat().st_size > 0
    start = datetime.datetime.fromisoformat(sys.argv[5]).timestamp()
    deadline = start+510
    delay = start-time.time()
    assert 0 <= delay <= 120
    time.sleep(delay)
    runs = dest/'runs'
    runs.mkdir()
    try:
        for item in rows(study/'order.csv'):
            assert time.time() < deadline-8
            path = runs/item['launch']
            print('launch',path.name,item['arm'],time.time(),flush=True)
            launch(path,item['arm'],'250','timeline',deadline-time.time()-3)
            _, hosts = timeline(path,'250')
            assert all(float(row[k]) > 0 for row in hosts for k in ('submit_ms','submit_cpu_ms'))
            with (path/'hashes.txt').open('x') as log:
                for file in sorted(path.iterdir()):
                    if file.is_file() and file.name != 'hashes.txt':
                        print(digest(file),file.name,file=log)
            if path.name != '001':
                for name in ('frame.kfr','frame.png'):
                    first = runs/'001'/name
                    assert first.read_bytes() == (path/name).read_bytes()
                    os.link(first,path/'matched')
                    os.replace(path/'matched',path/name)
            print('ok',path.name,time.time(),flush=True)
    finally:
        eligible()
    assert time.time() <= deadline
    print('complete',time.time(),flush=True)


if __name__ == '__main__':
    if sys.argv[3] == 'plan':
        print(*order(),sep='\n')
    else:
        eligible()
        if sys.argv[3] == 'reserved':
            run()
        else:
            assert sys.argv[3] == 'check'

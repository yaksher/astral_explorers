"""Reserve one exclusive interval. Never re-use a results directory."""
import datetime
import os
import random
import shutil
import time
from verify import *

def plan():
    rng = random.Random(590499)
    workloads = list(cases)[:3]
    first = {name:arms*6 for name in workloads}
    for pair in first.values():
        rng.shuffle(pair)
    yield 'launch,block,case,arm,first'
    i = 0
    for block in range(12):
        rng.shuffle(workloads)
        for case in workloads:
            starter = first[case][block]
            for arm in sorted(arms,key=lambda a:a!=starter):
                i += 1
                yield f'{i:02d},{block+1:02d},{case},{arm},{starter}'

def check():
    identity()
    for entry in rows(here/'inputs.csv'):
        p = (c if entry['root']=='confirm' else root)/entry['path']
        assert p.stat().st_size == int(entry['bytes']) and digest(p)==entry['sha256'], p

def run():
    folder = root/'series'
    order = here/'order.csv'
    assert order.read_text().splitlines()==list(plan())
    assert (folder/'preflight.log').stat().st_size>0
    check()
    assert shutil.disk_usage(root).free>2**31
    start = datetime.datetime.fromisoformat(sys.argv[4]).timestamp()
    budget = int(sys.argv[5])
    delay = start-time.time()
    assert 0 <= delay <= 120, delay
    time.sleep(delay)
    deadline = start+budget
    (folder/'runs').mkdir()
    try:
        for entry in rows(order):
            assert time.time() < deadline-8
            arm, case = entry['arm'],entry['case']
            path = folder/'runs'/entry['launch']
            print('launch',entry['launch'],arm,case,time.time(),flush=True)
            launch(path,arm,case,'timeline',deadline-time.time()-3)
            timeline(path,case)
            with (path/'hashes.txt').open('x') as out:
                for f in sorted(path.iterdir()):
                    if f.is_file() and f.name != 'hashes.txt':
                        print(digest(f), f.name, file=out)
            # Retain every path to the exact bytes. Only link validated outputs within this study.
            for name in ['frame.kfr','frame.png']:
                os.link(root/'checks/base'/case/'timeline'/name,path/'matched')
                os.replace(path/'matched',path/name)
            print('ok',entry['launch'],time.time(),flush=True)
    finally:
        check()
    print('complete', time.time(),flush=True)

if __name__ == '__main__':
    if not __debug__:
        raise RuntimeError('Run with assertions enabled')
    if sys.argv[3]=='plan':
        print(*plan(),sep='\n')
    elif sys.argv[3]=='check':
        check()
    elif sys.argv[3]=='reserved':
        run()
    else:
        raise ValueError('Expected plan, check or reserved')

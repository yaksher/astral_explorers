"""One bounded, paired ordinary Metal desktop pilot."""
from contextlib import redirect_stdout
from datetime import datetime
import io
import random
import shutil
import sys
import time
from control import arms, capture, cases, finish, here, identities, prior, root, timeline


def plan():
    rng = random.Random(512905)
    first = {case:arms*6 for case in cases}
    for order in first.values():
        rng.shuffle(order)
    yield 'launch,block,case,arm,first'
    work = cases.copy()
    i = 0
    for block in range(12):
        rng.shuffle(work)
        for case in work:
            starter = first[case][block]
            for arm in sorted(arms,key=lambda a:a!=starter):
                i += 1
                yield f'{i:02},{block+1:02},{case},{arm},{starter}'


def check():
    assert (here/'order.csv').read_text().splitlines()==list(plan())
    output = io.StringIO()
    with redirect_stdout(output):
        identities()
    assert output.getvalue()==(here/'identity.txt').read_text()
    assert (root/'controls.log').read_text().splitlines()[-1]=='verified'
    assert (root/'ordinary.log').read_text().splitlines()[-1]=='verified'
    assert shutil.disk_usage(root).free > 1200*1024**2
    print('verified identities',flush=True)


def run():
    folder = root/'series'
    assert (folder/'preflight.log').stat().st_size
    start = datetime.fromisoformat(sys.argv[4]).timestamp()
    deadline = start+350
    delay = start-time.time()
    assert 0 <= delay <= 120
    time.sleep(delay)
    runs = folder/'runs'
    runs.mkdir()
    try:
        for row in capture.rows(here/'order.csv'):
            assert time.time()<deadline-8 and shutil.disk_usage(root).free>1152*1024**2
            arm,case = row['arm'],row['case']
            path = runs/row['launch']
            print('launch',path.name,arm,case,time.time(),flush=True)
            capture.launch(path,arm,case,'timeline',deadline-time.time()-3)
            timeline(path,case)
            ref = prior/'checks/base'/case/'timeline'
            finish(path,ref/'frame.kfr',ref/'frame.png',False)
            print('ok',path.name,time.time(),flush=True)
    finally:
        check()
    assert time.time() <= deadline
    print('complete',time.time(),flush=True)


if __name__=='__main__':
    if sys.argv[3]=='plan':
        print(*plan(),sep='\n')
    else:
        check()
        if sys.argv[3]=='reserved':
            run()

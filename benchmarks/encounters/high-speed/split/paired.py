"""Only in an exclusive build window. Plain play profile for ships, release for Saturn."""
import csv
from datetime import datetime, timezone
from pathlib import Path
import sys
from time import monotonic
import os, subprocess

from saturn import CASES as ROCKETS
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / 'pair'))
from run import CASES, run


def read(path):
    with path.open() as stream:
        return list(csv.DictReader(stream))


def measure(root, stock, split, reference, candidate, big0, big1):
    root.mkdir(parents=True)
    deadline = monotonic()+100
    prior = {}
    with (root/'order.csv').open('x') as out:
        print('block,case,arm,utc',file=out)
        for suite, blocks in [(ROCKETS,12),(CASES,20)]:
            cases = list(suite)
            for block in range(blocks+1):
                shift = block%len(cases)
                for i,case in enumerate(cases[shift:]+cases[:shift]):
                    arms = [(stock,reference,big0,'stock'),(split,candidate,big1,'split')]
                    if (block+cases.index(case))%2:
                        arms.reverse()
                    for binary, control, saturn, arm in arms:
                        if monotonic() > deadline:
                            raise TimeoutError('reservation ending')
                        print(block,case,arm,datetime.now(timezone.utc).isoformat(),sep=',',file=out,flush=True)
                        run_root = root/str(block)/arm
                        if case in ROCKETS:
                            run_root.mkdir(parents=True,exist_ok=True)
                            path = run_root/(case+'.csv')
                            with path.open('xb') as f, path.with_suffix('.log').open('xb') as log:
                                subprocess.run([saturn,*ROCKETS[case]],check=True,timeout=15,stdout=f,stderr=log,
                                               env=dict(os.environ,ASTRAL_PHYSICS_THREADS='4'))
                            rows = read(path)
                            assert len(rows)==int(ROCKETS[case][-1])
                            for row in rows:
                                del row['step_ms']
                            assert prior.setdefault(case,rows)==rows
                        else:
                            run(binary,run_root,[case],5,timed=True)
                            rows = read(run_root/case/'steps.csv')
                            for row in rows:
                                assert int(row['wall_ns']) > 0
                                row['wall_ns']=''
                            assert rows == read(control/case/'steps.csv')
    print(datetime.now(timezone.utc).isoformat())


if __name__=='__main__':
    measure(*map(Path,sys.argv[1:]))

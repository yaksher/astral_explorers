"""Offscreen-only. The time command needs a coordinated CPU and GPU window."""
import csv
import os
from pathlib import Path
import resource
import subprocess
import sys
import time

here = Path(__file__).resolve().parent
root = here.parents[2]
lab = root/'target/metal'
cases = {
    'pad': ['pad'],
    'orbit': ['orbit','Moon','20'],
    'flight': ['flight','28'],
    'map': ['map','90','0','21','1'],
}

def run(folder, index, arm, scene, count):
    folder.mkdir(exist_ok=True)
    prefix = folder / f'{index}-{arm}-{scene}'
    options = {key:value for key,value in os.environ.items() if not key.startswith('ASTRAL_EXPLORERS_')}
    options.update(ASTRAL_EXPLORERS_PROFILE=str(count),ASTRAL_EXPLORERS_PROFILE_CPU='1',
                   ASTRAL_EXPLORERS_TERRAIN='0.35',ASTRAL_EXPLORERS_CLOUDS='balanced')
    if scene == 'map':
        options['ASTRAL_EXPLORERS_MAP_SWEEP']='1'
    print(time.strftime('%H:%M:%S',time.gmtime()),prefix.name,flush=True)
    with prefix.with_suffix('.log').open('wb') as err,prefix.with_suffix('.csv').open('wb') as out:
        before = resource.getrusage(resource.RUSAGE_CHILDREN)
        subprocess.run([lab/arm,'--capture',prefix.with_suffix('.png'),*cases[scene]],
                       cwd=root,env=options,stdout=out,stderr=err,check=True)
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
    if folder.name in ('clean','repeat'):
        with (lab/('process.csv' if folder.name=='clean' else 'repeat-process.csv')).open('a') as f:
            f.write(f'{prefix.name},{after.ru_utime-before.ru_utime:.6f},{after.ru_stime-before.ru_stime:.6f}\n')
    with prefix.with_suffix('.csv').open() as f:
        rows = list(csv.DictReader(f))
    assert len(rows) == count
    return prefix.with_suffix('.png').read_bytes(), [r['patches'] for r in rows]

def series(folder, arms, count):
    reference = {}
    for index,arm in enumerate(arms):
        for scene in list(cases)[::1 if index<(len(arms)+1)//2 else -1]:
            result = run(lab/folder,index,arm,scene,count)
            assert reference.setdefault(scene,result)==result, (arm,scene,index)

if __name__=='__main__':
    if sys.argv[1]=='check':
        series('check',['stock','verify','forced'],24)
    elif sys.argv[1]=='time':
        (lab/'process.csv').write_text('run,user_s,system_s\n')
        series('clean',['stock','trial','trial','stock'],120)
        series('probe',['copy-stock','copy-trial','copy-trial','copy-stock'],48)
    elif sys.argv[1]=='repeat':
        (lab/'repeat-process.csv').write_text('run,user_s,system_s\n')
        series('repeat',['trial','offsets','stock','stock','offsets','trial'],120)
    else:
        raise SystemExit('check, time or repeat')

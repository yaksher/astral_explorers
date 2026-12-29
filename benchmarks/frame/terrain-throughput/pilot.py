"""Paired release CPU and offscreen GPU pilot. Run only during a reserved window."""
from locations import root, work, narrow, report
import resource
import subprocess
import os
import csv
import random
import sys
import time

def invoke(cmd,path,**opts):
    print(time.strftime('%H:%M:%S',time.gmtime()),path.name,flush=True)
    with path.with_suffix('.csv').open('wb') as out,path.with_suffix('.log').open('wb') as err:
        before = resource.getrusage(resource.RUSAGE_CHILDREN)
        subprocess.run(cmd,cwd=root,stdout=out,stderr=err,check=True,env=dict(os.environ,**opts))

        if narrow and '--capture' in cmd:
            after = resource.getrusage(resource.RUSAGE_CHILDREN)
            user = after.ru_utime - before.ru_utime
            system = after.ru_stime - before.ru_stime
            with (report / 'process.csv').open('a') as f:
                f.write(f'{path.stem},{user:.6f},{system:.6f},{user + system:.6f}\n')

cases='flight hold cut fast camera forest orbit seam map edits'.split()
def check():
    result=[]
    for arm in ['base','trial']:
        folder=work/arm
        path=folder/'fingerprint'
        invoke([folder/'route','--verify',*cases],path,SAMPLES='80')
        with path.with_suffix('.csv').open() as f:
            result.append([[r[k] for k in ('case','frame','patches','trees','sprites','hash')] for r in csv.DictReader(f)])
    assert result[0]==result[1],next((a,b) for a,b in zip(*result) if a!=b)
    with (work/'fingerprint.csv').open('w') as f:
        out=csv.writer(f,lineterminator='\n')
        out.writerow(['case','frame','patches','models','sprites','hash'])
        out.writerows(result[0])

def pilot(initial=False):
    if narrow:
        (report / 'process.csv').write_text('run,user_s,system_s,total_s\n')
    out=work/('initial' if initial else 'pilot')
    out.mkdir(exist_ok=True)
    for i,arm in enumerate(('base','trial','trial','base')):
        folder=work/arm
        invoke([folder/'route',*cases],out/f'{i}-{arm}-cpu',SAMPLES='96')
        workloads=[
            ('flight',['flight','28'],96,dict(ASTRAL_EXPLORERS_FLIGHT_SWEEP='1')),
            ('map',['map','90','0','21','1'],60,dict(ASTRAL_EXPLORERS_MAP_SWEEP='1')),
            ('control',['pad'],40 if initial else 120,{})]
        if not initial:
            workloads.append(('steady',['flight','28'],96,{}))
            if i>=2:
                workloads.reverse()
        for scene,args,count,extra in workloads:
            path=out/f'{i}-{arm}-{scene}'
            invoke([folder/'astral-explorers','--capture',path.with_suffix('.png'),*args],path,
                ASTRAL_EXPLORERS_PROFILE=str(count), ASTRAL_EXPLORERS_PROFILE_CPU='1',
                ASTRAL_EXPLORERS_TERRAIN='0.35',ASTRAL_EXPLORERS_CLOUDS='balanced',**extra)

def qualify():
    out=work/'qualify'
    out.mkdir(exist_ok=True)
    orders=['AB','BA']*15
    random.Random(5129).shuffle(orders)
    for pair,order in enumerate(orders):
        for step,letter in enumerate(order):
            arm='base' if letter=='A' else 'trial'
            invoke([work/arm/'route','cut','flight','fast','camera','map','hold','edits'],
                   out/f'{pair:02}-{step}-{arm}',SAMPLES='352')

if __name__=='__main__':
    if sys.argv[1]=='check': check()
    elif sys.argv[1]=='time': pilot()
    elif sys.argv[1]=='qualify': qualify()
    elif sys.argv[1]=='initial': pilot(True)
    else: raise SystemExit('check, time, initial or qualify')

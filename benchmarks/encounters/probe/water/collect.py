"""Two untimed invocations per speed, full payload and all work columns."""
import csv
import json
from pathlib import Path
import subprocess
import sys

from inject_water import BASE, HERE, digest, need
from capture import run
from reader import inputs

REF='25136534195e54fc415ea2ce9c08ab4260d4bd85'
TICKS={'500':(32,33),'250':(0,45,47,101,102,169)}


def refs(root):
    info=inputs(root,REF)
    need(info==json.loads((HERE.parent/'ledger/combined/inputs.json').read_text()),'unexpected ledger')
    shared='src/debris.rs src/debris_parallel.rs src/intercraft.rs'.split()
    shared+='src/splash.rs src/ground.rs src/rotation.rs src/airframe.rs src/displacement.rs src/fluid.rs examples/saturn_crash.rs examples/common/crash_trace.rs content'.split()
    subprocess.run(['git','diff','--quiet',BASE,REF,'--',*shared],check=True)
    with (root/'controls.csv').open() as f:
        controls=list(csv.DictReader(f))
    return {case:[r for r in controls if r['case']==case] for case in TICKS}


def collect(home,root,dest):
    controls=refs(root)
    files=json.loads((home/'files.json').read_text())
    need(all(digest(home/name)==h for name,h in files.items()),'source export modified')
    observed=home/'target/play/examples/probe_ledger'
    need(digest(observed)==(home/'binary.sha256').read_text().split()[0],'binary mismatch')
    dest.mkdir()
    meta=dict(revision=BASE,files=digest(home/'files.json'),binary=digest(observed),
              ledger=digest(root/'inputs.json'),reference=digest(root/'controls.csv'),runs={})
    for case in TICKS:
        results={}
        for trace,label in [(True,'trace'),(False,'work')]:
            path=dest/f'{label}-{case}.raw'
            got=run(observed,case,trace,dest,label,True)
            results[label]=got
            meta['runs'][path.name]=digest(path)
        merged=[dict(case=case,**w,state=t['state']) for w,t in zip(results['work'],results['trace'])]
        need(len(merged)==len(controls[case])==181,'incomplete control')
        for a,b in zip(merged,controls[case]):
            need(a==b,f'control mismatch: {a} vs {b}')
        print(case,'181 matching states and work rows',flush=True)
    (dest/'identity.json').write_text(json.dumps(meta,sort_keys=True,indent=2)+'\n')


if __name__=='__main__':
    collect(*(Path(s) for s in sys.argv[1:]))

"""Capture diagnostics only. Never retain the example's step clock."""
from pathlib import Path
import csv
import json
import os
import subprocess
import sys

from export import BASE, HERE, digest, need, source_id

CASES = {'500':['parked','500','181'], '250':['parked','250','181'], 'fly':['fly','120','1200']}


def check_build(root,arm,revision):
    folder=root/arm
    manifest=json.loads((folder/'source.json').read_text())
    need(manifest['revision']==revision and manifest['source']==source_id(revision),
         f'{arm}: source revision mismatch')
    need(manifest['arm']==arm,'wrong executable role')
    for name,expected in manifest['files'].items():
        need(digest(folder/name)==expected,f'{arm}: changed input {name}')
    for sub in ('src','examples','native','content','tests','benchmarks'):
        files={str(p.relative_to(folder)) for p in (folder/sub).rglob('*') if p.is_file()}
        need(files=={p for p in manifest['files'] if p.startswith(sub+'/')},'additional input file')
    path=folder/'target/play/examples'/('probe_ledger' if arm!='control' else 'saturn_crash')
    need(digest(path)==(folder/'binary.sha256').read_text().split()[0],f'{arm}: executable mismatch')
    return path,manifest


def run(exe,case,trace,out,label,probe):
    args=[exe,*(['--trace'] if trace else []),*CASES[case]]
    env=dict(os.environ,ASTRAL_PHYSICS_THREADS='4')
    if probe:
        env['PROBE_ROWS']=str((out/f'{label}-{case}.raw').resolve())
    p=subprocess.run(args,env=env,capture_output=True,text=True,check=True,timeout=150)
    rows=list(csv.DictReader(p.stdout.splitlines()))
    need([int(r['tick']) for r in rows]==list(range(int(CASES[case][-1]))),f'{case} incomplete')
    if not trace:
        for r in rows:
            r.pop('step_ms')
    return rows


def capture(root,revision,dest):
    control,a=check_build(root,'control',revision)
    observed,b=check_build(root,'probe',revision)
    need(a['scene']==b['scene'] and digest(control)!=digest(observed),'scene or binary identity')
    delta={k for k in set(a['files'])|set(b['files']) if a['files'].get(k)!=b['files'].get(k)}
    need(delta=={'src/'+p+'.rs' for p in ('debris','debris_parallel','intercraft','intercraft/rest',
                  'flight','observer')}|{'examples/probe_ledger.rs'},'unexpected source edits')
    dest.mkdir()
    names=['control','probe']
    meta=dict(revision=revision,source=a['source'],scene=a['scene'],threads=4,
              binary=dict(control=digest(control),probe=digest(observed)),
              private={k:b['files'][k] for k in sorted(delta)},runs={})
    refs=[]
    for case in CASES:
        print('control',case,flush=True)
        states=run(control,case,True,dest,'control',False)
        work=run(control,case,False,dest,'control',False)
        refs.extend(dict(case=case,**row,state=state['state']) for row,state in zip(work,states))
        for label in ('trace1','trace2','work'):
            print('probe',case,label,flush=True)
            rows=run(observed,case,label!='work',dest,label,True)
            expected=states if label!='work' else work
            need(len(rows)==len(expected),'row count')
            for i,(v,w) in enumerate(zip(rows,expected)):
                need(v==w,f'{case} {label} changed tick {i}')
            key=f'{label}-{case}.raw'
            meta['runs'][key]=digest(dest/key)
    if revision==BASE:
        prior=list(csv.DictReader((HERE.parents[1]/'high-speed/work/ticks.csv').open()))
        need(refs==prior,'base reference mismatch')
    with (dest/'controls.csv').open('x') as f:
        writer=csv.DictWriter(f,list(refs[0]),lineterminator='\n')
        writer.writeheader()
        writer.writerows(refs)
    meta['controls']=digest(dest/'controls.csv')
    (dest/'inputs.json').write_text(json.dumps(meta,indent=2,sort_keys=True)+'\n')


if __name__=='__main__':
    capture(Path(sys.argv[1]),sys.argv[2],Path(sys.argv[3]))

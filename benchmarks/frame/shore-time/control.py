"""Use the verified lunar timeline harness with two ordinary local executables."""
import csv
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import zipfile

if not __debug__:
    raise RuntimeError('Run with assertions enabled')
here = Path(__file__).resolve().parent
study = here.parents[1]/'encounters/profile-lunar'
root, prior = [Path(arg).resolve() for arg in sys.argv[1:3]]
ordinary = Path('/private/tmp/astral-23-lunar-check-04ffed92-7a4/target/lunar-check/build/release/astral-explorers')
assert not root.is_relative_to(prior)
with zipfile.ZipFile(study/'evidence.zip') as archive:
    for name in ('capture.py','verify.py'):
        member = 'method/'+name
        assert (prior/member).read_bytes() == archive.read(member)
    for case in ('500','250','lune'):
        for name in ('frames.csv','steps.csv','frames.csv.err'):
            member = f'checks/base/{case}/timeline/{name}'
            assert (prior/member).read_bytes()==archive.read(member)
    frozen = archive.read('frozen.log').decode().splitlines()
sys.dont_write_bytecode = True
sys.path.insert(0,str(prior/'method'))
import capture
from verify import timeline

# capture.c points to the new source and capture.root to old controls only.
capture.app = lambda arm: ordinary if arm=='ordinary' else root/arm/'astral-explorers'
capture.c = root
digest = capture.digest
arms = ['base','trial']
cases = ['500','250','lune']


def identities():
    assert digest(ordinary)=='025d49ccabcd956188152a11e1d7eb00ea4b14df75fcd3116642866ea901ed14'
    inputs = json.loads((root/'trial/inputs.json').read_text())
    for name,sha in inputs.items():
        assert digest(root/'source'/name)==sha,name
    with (study/'inputs.csv').open() as f:
        original = {r['path']:r['sha256'] for r in csv.DictReader(f)}
    for case in cases:
        name = f'helper/base/{case}.kmr' if case!='lune' else 'source/benchmarks/mission/lune.kmr'
        tape = (prior if case!='lune' else root)/name
        assert digest(tape)==original[name]
        print(name,digest(tape))
        helper = f'helper/base/{case}.csv'
        assert digest(prior/helper)==original[helper]
        ref = f'checks/base/{case}/timeline'
        hashes = [digest(prior/ref/file) for file in ('frame.kfr','frame.png')]
        assert ' '.join([ref,*hashes]) in frozen
        print(ref,*hashes)
    for arm in arms:
        exe = capture.app(arm)
        print(arm,exe.stat().st_size,digest(exe))
        for name in ('assets.json','inputs.json','rust.txt','compile.log'):
            print(arm,name,digest(root/arm/name))
    print('ordinary',digest(ordinary))


def finish(path, kfr, png, replay=True):
    files = ['frame.kfr','frame.png']
    if replay:
        files.append('replay.png')
    expected = [kfr,png,png]
    for name,ref in zip(files,expected):
        assert (path/name).read_bytes()==ref.read_bytes(),(path,name)
    with (path/'hashes.txt').open('x') as log:
        for item in sorted(path.iterdir()):
            if item.is_file() and item.name!='hashes.txt':
                print(digest(item),item.name,file=log)
    for name in files:
        (path/name).unlink()


def extra(arm, name, args):
    folder = root/'checks'/arm/name
    folder.mkdir(parents=True)
    for child in ['home','tmp']:
        (folder/child).mkdir()
    env = dict(HOME=str(folder/'home'),CFFIXED_USER_HOME=str(folder/'home'),
               TMPDIR=str(folder/'tmp')+'/',ASTRAL_PHYSICS_THREADS='4',
               ASTRAL_KSP_PARTS='',ASTRAL_STOCK_PARTS=str(root/'source/content/parts.toml'))
    exe = ordinary if arm=='ordinary' else capture.app(arm)
    frame, png = folder/'frame.kfr',folder/'frame.png'
    with (folder/'host.log').open('xb') as log:
        subprocess.run([exe,'--capture',png,*args],cwd=folder,check=True,timeout=90,
                       stdout=log,stderr=log,env={**env,'ASTRAL_EXPLORERS_RECORD_FRAME':str(frame)})
        subprocess.run([exe,'--replay-frame',frame,folder/'replay.png'],check=True,
                       cwd=folder,stdout=log,stderr=log,env=env,timeout=90)
    if name=='map':
        ref = root/'checks/ordinary/map'
        if arm=='ordinary':
            assert png.read_bytes()==(folder/'replay.png').read_bytes()
            return
        finish(folder,ref/'frame.kfr',ref/'frame.png')
    else:
        ref = prior/'signed/base'/name
        finish(folder,ref.with_suffix('.kfr'),ref.with_suffix('.png'))


def saturation(case, frame):
    # Preserve exactly the same history from tape tick zero through the requested endpoint.
    steps = frame+1
    capture.cases[case] = steps
    original = prior/'checks/base'/case/'timeline'
    slots = []
    for arm in ['ordinary',*arms]:
        path = root/'checks'/arm/f'{case}-{frame}'
        slots.append(path)
        capture.launch(path,arm,case,'timeline')
        for file, count, fields in [
            ('steps.csv',steps+30,['frame','tick','seconds','body','status','stages','thrust',
                                   'parts','debris','revision','contacts','starts']),
            ('frames.csv',steps,['frame','in_flight','visible','patches','target_ms','presented_ms','interval_ms'])
        ]:
            observed = capture.rows(path/file)
            reference = capture.rows(original/file)[:count]
            assert len(observed)==count
            assert all(a[k]==b[k] for a,b in zip(observed,reference,strict=True) for k in fields)
        assert (path/'replay.png').read_bytes()==(path/'frame.png').read_bytes()
        for file in ('frame.kfr','frame.png'):
            assert (path/file).read_bytes()==(slots[0]/file).read_bytes()
    for path in reversed(slots):
        finish(path,slots[0]/'frame.kfr',slots[0]/'frame.png')
    capture.cases[case] = 181


def controls():
    for arm in arms:
        path = root/'checks'/arm
        capture.launch(path/'mission',arm,None,None)
        assert (path/'mission/mission.txt').read_bytes()==(prior/'checks/base/mission/mission.txt').read_bytes()
        for case in cases:
            print(arm,case,flush=True)
            folder = path/case
            capture.launch(folder,arm,case,'timeline')
            timeline(folder,case)
            ref = prior/'checks/base'/case/'timeline'
            finish(folder,ref/'frame.kfr',ref/'frame.png')
        extra(arm,'rendezvous-480-hidden',['rendezvous','--hypervelocity','8','--paused','--hide-flashes'])
        for angle in ['vertical','angled']:
            for tick in ['1','4']:
                extra(arm,f'{angle}-{tick}-hidden',['lunar-impact',angle,'--tick',tick,'--paused','--hide-flashes'])
    for arm in ['ordinary',*arms]:
        extra(arm,'map',['map'])
    for case,frame in [('500',37),('500',38),('500',39),('250',98)]:
        print('saturation',case,frame,flush=True)
        saturation(case,frame)
    print('verified')


if __name__=='__main__':
    identities()
    if sys.argv[3]=='controls':
        controls()

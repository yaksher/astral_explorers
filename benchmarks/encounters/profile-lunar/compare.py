"""Same-mode verification against retained signed-release proofs for Moon, Saturn and the fast pair."""
from hashlib import sha256
from pathlib import Path
import subprocess
import sys
import os

x, history, bundle = [Path(p).resolve() for p in sys.argv[1:]]
folder = x/'signed'
folder.mkdir()
signed = bundle.parent/'verification'
manifest = {k:v for v,k in (r.split('  ',1) for r in (signed/'raw.sha256').read_text().splitlines())}

def digest(p):
    return sha256(p.read_bytes()).hexdigest()

assert digest(bundle/'Contents/MacOS/astral-explorers')=='03684987d5d35b96bb18ff960a58262d1b2e5ed452a312f5429d66b75b0e672d'
assert digest(history/'build/release/astral-explorers')=='025d49ccabcd956188152a11e1d7eb00ea4b14df75fcd3116642866ea901ed14'
assert digest(history/'build/release/examples/saturn_crash')=='cba058522acc96dd1d19233b260d01d4274fb8ea30bd8c9954ea5621ce9eb5b0'
for arm in ('base','trial'):
    exe=x/'build'/arm/'target/release/astral-explorers'
    p=folder/arm
    p.mkdir()
    for sub in ['home','tmp']:
        (p/sub).mkdir()
    env=dict(HOME=str(p/'home'),CFFIXED_USER_HOME=str(p/'home'),TMPDIR=str(p/'tmp')+'/',
             ASTRAL_PHYSICS_THREADS='4', ASTRAL_KSP_PARTS='',
             ASTRAL_STOCK_PARTS=str(x/'build/source/content/parts.toml'))
    assert (x/'checks'/arm/'mission/mission.txt').read_bytes()==(signed/'logs/mission.txt').read_bytes()==(history/'logs/mission').read_bytes()

    def match(path, reference):
        value = digest(path)
        assert value==manifest[reference],(path,value,reference,manifest[reference])
        print(arm, reference, value, flush=True)

    def capture(tag, *args, save=False):
        frame, png = p/(tag+'.kfr'), p/(tag+'.png')
        params = ['--capture', png, *args]
        group='direct'
        if save:
            group='replay'
            params += ['--save-flight',p/tag]
        subprocess.run([exe,*params],cwd=p,env={**env,'ASTRAL_EXPLORERS_RECORD_FRAME':str(frame)},
                       timeout=90,check=True)
        for f in (frame,png):
            match(f,group+'/'+f.name)
        if save:
            match(p/tag/'1.kms',f'replay/{tag}/1.kms')
        replay=p/(tag+'-replay.png')
        subprocess.run([exe,'--replay-frame',frame,replay],cwd=p,env=env,check=True,timeout=90)
        assert replay.read_bytes()==png.read_bytes()

    for speed,tick in [('500','33'),('250','46')]:
        capture('saturn-'+speed,'saturn',speed,'--tick',tick,'--paused','--hide-flashes')
        tape=x/'helper'/arm/(speed+'.kmr')
        assert tape.read_bytes()==(signed/'controls'/('strike-'+speed+'.kmr')).read_bytes()
        capture('strike-'+speed+'-181','recording',tape,'--tick','181',save=True)
    capture('rendezvous-480-hidden','rendezvous','--hypervelocity','8','--paused','--hide-flashes')
    for angle,name in [('vertical','ground-normal'),('angled','ground-oblique')]:
        tape=x/'helper'/arm/'4'/(name+'.kmr')
        assert tape.read_bytes()==(signed/'controls'/tape.name).read_bytes()
        for i in ('1','4'):
            tag=f'{angle}-{i}'
            for mode in ('shown','hidden'):
                capture(tag+'-'+mode,'lunar-impact',angle,'--tick',i,'--paused',
                        *(['--hide-flashes'] if mode=='hidden' else []))
            assert digest(p/(tag+'-shown.png'))!=digest(p/(tag+'-hidden.png'))

"""Only invoke the two retained applications. Separate correctness from timed launches."""
import csv
from hashlib import sha256
from pathlib import Path
import struct
import subprocess
import sys

here = Path(__file__).resolve().parent
c, root = [Path(p).resolve() for p in sys.argv[1:3]]
helper = root/'helper/base'
arms = ['base', 'trial']
cases = {'500':181, '250':181, 'lune':181, 'impact':68}

def rows(p):
    return list(csv.DictReader(p.read_text().splitlines()))

def digest(p):
    return sha256(p.read_bytes()).hexdigest()

def app(arm):
    return c/arm/'target/release/astral-explorers'

def identity():
    assert digest(c/'train.profdata') == 'bf2f98389af69ad41413a16a2fdc0086278b6a6c86b7c7d99583e01d25e5209e'
    for r in rows(here.parent/'profile-confirm/identity.csv'):
        if r['target'] == 'desktop':
            assert app(r['arm']).stat().st_size == int(r['bytes'])
            assert digest(app(r['arm'])) == r['sha256']
            print(r['arm'],r['sha256'],flush=True)

def launch(out, arm, case, mode, timeout=120):
    out.mkdir(parents=True)
    home = out/'home'
    home.mkdir()
    tmp = out/'tmp'
    tmp.mkdir()
    env = dict(HOME=str(home), CFFIXED_USER_HOME=str(home), TMPDIR=str(tmp)+'/',
               ASTRAL_PHYSICS_THREADS='4', ASTRAL_KSP_PARTS='',
               ASTRAL_STOCK_PARTS=str(c/'source/content/parts.toml'),
               ASTRAL_EXPLORERS_PANEL='1')
    args = ['--mission']
    if case:
        tape = (helper if case in ['500','250'] else c/'source/benchmarks/mission')/f'{case}.kmr'
        n = str(cases[case])
        env['ASTRAL_EXPLORERS_RECORD_FRAME'] = str(out/'frame.kfr')
        args = ['--capture',out/'frame.png']
        if mode == 'timeline':
            env.update(ASTRAL_EXPLORERS_PROFILE=n, ASTRAL_EXPLORERS_PROFILE_CPU='1')
            args += ['timeline',tape,'0',out/'steps.csv']
        elif mode == 'scene':
            assert case in ('500','250')
            args += ['saturn',case,'--tick',n]
        else:
            assert mode == 'direct'
            args += ['recording',tape,'--tick',n]
    def run(name, command):
        with (out/name).open('xb') as log, (out/(name+'.err')).open('xb') as err:
            subprocess.run([app(arm),*command], env=env, cwd=out, timeout=timeout,
                           stdout=log, stderr=err, check=True)
    run('frames.csv' if case else 'mission.txt',args)
    if case and 'series' not in out.parts:
        del env['ASTRAL_EXPLORERS_RECORD_FRAME']
        env.pop('ASTRAL_EXPLORERS_PROFILE', None)
        env.pop('ASTRAL_EXPLORERS_PROFILE_CPU', None)
        run('replay.log',['--replay-frame',out/'frame.kfr',out/'replay.png'])

if __name__ == '__main__':
    target = root/sys.argv[3]
    target.mkdir()
    identity()
    for arm in arms:
        launch(target/arm/'mission',arm,None,None)
        for case in cases:
            for mode in ['timeline','direct']:
                print(arm,case,mode,flush=True)
                launch(target/arm/case/mode,arm,case,mode)
    identity()

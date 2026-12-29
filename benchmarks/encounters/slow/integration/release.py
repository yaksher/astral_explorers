"""Offscreen controls from the ordinary, unmodified release executable."""
import os
from pathlib import Path
import subprocess
import sys

binary, target, prior, content = map(Path, sys.argv[1:])
output = target / 'release'
output.mkdir()
env = dict(PATH='/usr/bin:/bin', HOME=str(target/'home'), TMPDIR=str(target/'tmp'),
           ASTRAL_STOCK_PARTS=str(content/'parts.toml'), ASTRAL_PHYSICS_THREADS='4')
def run(*args, **extra):
    return subprocess.check_output([binary,*args],cwd='/private/tmp',env=dict(env,**extra),timeout=170)
log = run('--mission')
(output/'mission.txt').write_bytes(log)
assert log == (prior/'logs/mission.txt').read_bytes()
print(log.decode())

def capture(tag, *args, scale=100, previous=None):
    png, kfr = output/(tag+'.png'), output/(tag+'.kfr')
    replay = output/(tag+'-replay.png')
    run('--capture', png, *args, ASTRAL_EXPLORERS_RECORD_FRAME=str(kfr),
        ASTRAL_EXPLORERS_UI_SCALE=str(scale))
    run('--replay-frame', kfr, replay)
    assert png.read_bytes() == replay.read_bytes(),tag
    if previous:
        assert png.read_bytes() == (prior/'direct'/(previous+'.png')).read_bytes(),tag
        assert kfr.read_bytes() == (prior/'direct'/(previous+'.kfr')).read_bytes(),tag
    print(tag, 'ordinary release captured and KFR replay matched',flush=True)
capture('vertical-opening', 'lunar-impact', 'vertical', '--paused', scale=70)
capture('vertical-1-hidden', 'lunar-impact', 'vertical', '--tick','1','--paused','--hide-flashes')
capture('angled-4-hidden', 'lunar-impact', 'angled', '--tick','4','--paused','--hide-flashes', scale=120)
capture('saturn-500','saturn','500','--tick','33','--paused','--hide-flashes')
capture('saturn-250','saturn','250','--tick','46','--paused','--hide-flashes')
capture('rendezvous-480','rendezvous','--hypervelocity','8','--paused','--hide-flashes')

"""Cross-check untimed inputs, replay hashes, logs and release manifests offline."""
from hashlib import sha256
import json
from pathlib import Path
import sys

if not __debug__:
    raise RuntimeError("Keep assertions enabled")
root = Path(sys.argv[1])
here = Path(__file__).resolve().parent
pins = [row.split() for row in (here/'identity.txt').read_text().splitlines()]
assets = {name:sha for sha,name in (line.split(maxsplit=1) for line in
          (here.parent/'shore-charge/assets.sha256').read_text().splitlines())}
assert len(assets)==410
sources = []
for arm in ('base','trial'):
    folder = root/arm
    for name in ('inputs.json','assets.json','rust.txt'):
        assert [arm,name,sha256((folder/name).read_bytes()).hexdigest()] in pins
    assert json.loads((folder/'assets.json').read_text())==assets
    sources.append(json.loads((folder/'inputs.json').read_text()))
a,b = sources
assert len(a)==1178 and a.keys()==b.keys()
assert {k for k in a if a[k]!=b[k]}=={'src/landscape.rs','src/terrain/edits.rs'}
checks = root/'checks'
assert (checks/'base/mission/mission.txt').read_bytes()==(checks/'trial/mission/mission.txt').read_bytes()
cases = {'500','250','lune','500-37','500-38','500-39','250-98'}
extras = {'map','rendezvous-480-hidden','angled-1-hidden','angled-4-hidden',
          'vertical-1-hidden','vertical-4-hidden'}
for case in sorted(cases|extras):
    images = set()
    for arm in (['base','trial','ordinary'] if case in cases else ['base','trial']):
        path = checks/arm/case
        digests = {key:val for val,key in (r.split() for r in (path/'hashes.txt').read_text().splitlines())}
        assert digests['frame.png']==digests['replay.png']
        images.add((digests['frame.kfr'],digests['frame.png']))
        for name,sha in digests.items():
            if name not in ('frame.kfr','frame.png','replay.png'):
                assert sha256((path/name).read_bytes()).hexdigest()==sha
    assert len(images)==1
    if case in ('500','250','lune'):
        assert [f'checks/base/{case}/timeline',*images.pop()] in pins
print('Release manifests, mission output and 33 capture/replay ledgers agree')

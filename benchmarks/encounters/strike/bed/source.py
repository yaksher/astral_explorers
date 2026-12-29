"""Require the cleaned source to reproduce the prior-pose experiment end to end."""
from pathlib import Path
from filecmp import cmp
import sys
from checks import same
from phases import INPUTS
from reduce import write

root, out = map(Path, sys.argv[1:])
rows=[["arm","reference","case","ticks","frames_match"]]
for current, ref in [('source-plain','source-observed'),('source-disabled','stock'),('source-restore','source-plain'),
                     ('source-observed','prior'),('source-phases','prior-extras')]:
    current_paths=sorted((root/current).glob('*/ground-*' if current=='source-phases' else 'ground-*'))
    assert len(current_paths)==(len(INPUTS) if current=='source-phases' else 2 if current in ('source-disabled','source-restore') else 8)
    for a in current_paths:
        name=a.relative_to(root/current)
        b=root/ref/name
        n=same(a,b)
        frames=''
        if current in ('source-observed','source-phases'):
            for f in ('path.csv','frames.csv','pairs.csv','events.csv'):
                assert cmp(a/f,b/f,shallow=False),(name,f)
            beds=sorted(p.name for p in (a/'beds').glob('*.bin'))
            assert beds and beds==sorted(p.name for p in (b/'beds').glob('*.bin'))
            assert all(cmp(a/'beds'/f,b/'beds'/f,shallow=False) for f in beds)
            frames=1
        rows.append([current,ref,name,n,frames])
write(out,'source',rows)

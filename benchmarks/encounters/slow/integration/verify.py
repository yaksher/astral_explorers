"""Audit the retained integration tree and the 1/4-worker control outputs."""
from collections import Counter
import csv
from pathlib import Path
from urllib.parse import unquote, urlsplit
import posixpath
import re
import subprocess as sp
import sys

target, lunar = map(Path, sys.argv[1:])
def git(*args):
    return sp.check_output(['git', *args], text=True)

def read(path):
    with path.open() as h:
        return list(csv.DictReader(h))

base = '7bf5060d14cb3b40180cf3e3128e68395a02a728'
local = 'c246d0203f430916444c65447223611344b45e75'
slow = 'bc1376c9ba4931a63f30aef6e0f94140c7af8aad'
source = (target/'logs/source').read_text().strip()
first = git('rev-parse', source+'^1').strip()
assert git('show','-s','--format=%P',first).split() == [base,local]
assert git('show','-s','--format=%P',source).split() == [first,slow]
for d in ('src','native','content','Cargo.toml','Cargo.lock','build.rs','Makefile','benchmarks/encounters/slow'):
    assert git('rev-parse',source+':'+d)==git('rev-parse',slow+':'+d),d
for d in ('benchmarks/encounters/pool-small','benchmarks/encounters/pool-scale','.conductor'):
    assert git('rev-parse',source+':'+d)==git('rev-parse',base+':'+d),d
d='benchmarks/encounters/lunar/local'
assert git('rev-parse',source+':'+d)==git('rev-parse',local+':'+d)
for ancestor, branch in [(base,local),(base,slow)]:
    shared=git('merge-base',ancestor,branch).strip()
    for f in git('diff','--name-only',shared,branch,'--','tracker').splitlines():
        changes=git('diff',shared,branch,'--',f).splitlines()
        assert not [s for s in changes if s.startswith('-') and not s.startswith('---')]
        new=[s[1:] for s in changes if s.startswith('+') and not s.startswith('+++') and s[1:].strip()]
        text=git('show',source+':'+f)
        for line in new:
            assert text.count(line)==1,(f,line)
sp.check_call(['git','diff','--check',base,source])
prior=read(Path('benchmarks/encounters/lunar/parity.csv'))
actual=read(target/'logs/parity.csv')
assert actual==[r for r in prior if r['workers'] in ('1','4')]
assert len(actual)==54
print('2329 publication rows and two KMR digests per worker count match the approved ordinary report')
counts=Counter()
for f in (target/'saves').rglob('*'):
    if f.suffix in ('.png','.kfr','.kmr','.kms'):
        assert f.read_bytes()==(lunar/'replay'/f.relative_to(target/'saves')).read_bytes(),f
        counts[f.suffix]+=1
assert counts=={'.png':26,'.kfr':26,'.kmr':4,'.kms':18}
for f in sorted((target/'serial').iterdir()):
    assert f.read_bytes()==(target/'parallel'/f.name).read_bytes(),f
assert len(list((target/'serial').iterdir()))==12
print('74 earlier save/replay files and 12 serial/four-worker slow exports match byte for byte')

for label in ('wide','narrow'):
    d=target/'visual'
    for extension in ('kfr','png'):
        held=lambda mode: (d/(f'{label}-{mode}.{extension}')).read_bytes()
        assert held('held-hidden')==held('held-hidden-again')
        assert held('active-hidden')!=held('held-hidden')!=held('held-shown')
print('Both restored inspection frames match at the same simulation epoch')

changed=git('diff','--name-only',base,'HEAD').splitlines()
allowed=('benchmarks/encounters/lunar/local/','benchmarks/encounters/slow/','tracker/')
exact={'README.md','src/instruments.rs','src/mission.rs','src/mission/paused_step.rs',
       'src/mission/paused_step/tests.rs','src/mission/paused_step/tests/slow.rs'}
assert all(f in exact or f.startswith(allowed) for f in changed)
links=0
for f in changed:
    if not f.endswith('.md'):
        continue
    old_status=sp.run(['git','cat-file','-e',base+':'+f],stderr=sp.DEVNULL)
    prior=git('show',base+':'+f) if old_status.returncode==0 else ''
    current=git('show','HEAD:'+f)
    def found(data):return Counter(re.findall(r'\]\(<?([^<>\s)]+)>?\)',data))
    for link,count in (found(current)-found(prior)).items():
        uri=urlsplit(link)
        if uri.scheme or uri.netloc:
            continue
        dest=posixpath.normpath(posixpath.join(posixpath.dirname(f),unquote(uri.path))) if uri.path else f
        sp.check_call(['git','cat-file','-e',f'HEAD:{dest}'])
        if uri.fragment and dest.endswith('.md'):
            headings=re.findall(r'^#{1,6}\s+(.+?)\s*#*$',git('show','HEAD:'+dest),re.M)
            assert unquote(uri.fragment) in {re.sub(r'[^\w\s-]','',h.lower()).replace(' ','-') for h in headings},(f,link)
        links+=count
print(links,'added relative Markdown links resolved against Git')

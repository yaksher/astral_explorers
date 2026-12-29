"""Check identical release compiler commands and independently recover the two-file patch."""
from pathlib import Path
import hashlib
import json
import subprocess
import sys

here = Path(__file__).resolve().parent
root = Path(sys.argv[1]).resolve()
prior = Path(sys.argv[2]).resolve()
patch = here.parent/'shore-charge/candidate.patch'
assert __debug__ and hashlib.sha256(patch.read_bytes()).hexdigest()=='ae363f8f88b8bdfba6da6573d23a7c2e5756dfb596fb7f98f9a2855da6b9e75c'
assert (root/'base/rust.txt').read_bytes()==(root/'trial/rust.txt').read_bytes()
assert (root/'base/assets.json').read_bytes()==(root/'trial/assets.json').read_bytes()
expected = json.loads((prior/'build/source.json').read_bytes())
assert json.loads((root/'base/inputs.json').read_bytes())==expected
trial = json.loads((root/'trial/inputs.json').read_bytes())
assert set(trial)==set(expected)
assert {k for k,v in trial.items() if expected[k]!=v}=={'src/landscape.rs','src/terrain/edits.rs'}
for name in ('src/landscape.rs','src/terrain/edits.rs'):
    base = subprocess.check_output(['git','show',f'e85bf475:{name}'])
    assert hashlib.sha256(base).hexdigest()==expected[name]
    data = (root/'source'/name).read_bytes()
    assert hashlib.sha256(data).hexdigest()==trial[name]
    print(name,expected[name],trial[name])
    section = patch.read_text().split(f'diff --git a/{name} b/{name}\nindex ')[1]
    before,after = section.split()[0].split('..')
    for blob,oid in [(base,before),(data,after)]:
        assert subprocess.check_output(['git','hash-object','--stdin'],input=blob).decode().startswith(oid)

def commands(arm):
    log = (root/arm/'compile.log').read_text()
    assert 'profile-generate=' not in log and 'profile-use=' not in log
    args = [s.split('rustc --crate-name ')[-1].rstrip('`') for s in log.splitlines()
            if 'rustc --crate-name astral_explorers ' in s]
    assert len(args)==2
    for s,file in zip(args,['lib','main']):
        assert all(flag in s for flag in (f'src/{file}.rs','opt-level=3','codegen-units=1',
                                          'feature="default"','feature="desktop"'))
    assert 'lto=thin' in args[1]
    return args

commands_base = commands('base')
assert commands_base==commands('trial')
print(*commands_base,sep='\n')

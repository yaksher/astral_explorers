"""Derive a frozen run from the reviewed 24966e15 method without editing it."""
import hashlib
import json
from pathlib import Path
import shutil
import sys
from method import original

x = Path(sys.argv[1]).resolve()
out = x/'method'
out.mkdir()
profile = json.loads((x/'build/profile.json').read_text())['train.profdata']
assert len(profile)==64 and profile==hashlib.sha256((x/'build/train.profdata').read_bytes()).hexdigest()
shutil.copyfile(x/'build/identity.csv',out/'identity.csv')
for file in ['capture.py','scene.py','verify.py','inputs.py','series.py','reduce.py','evidence.py']:
    text = original(file)
    if file=='capture.py':
        text = text.replace('bf2f98389af69ad41413a16a2fdc0086278b6a6c86b7c7d99583e01d25e5209e',profile)
        text = text.replace("here.parent/'profile-confirm/identity.csv'","here/'identity.csv'")
    if file=='inputs.py':
        text = text.replace("neutral.args","verify.args")
        text = text.replace("if p.is_file():","if p.is_file() and p.suffix in ('.kmr','.kss','.args','.csv','.bin','.txt','.rs'):")
    if file=='series.py':
        text = text.replace('590499','688699')
    if file=='reduce.py':
        text = text.replace('45,101,102]', '45,101,102,169]')
        assert text.count('102,169]') == 2
    (out/file).write_text(text)

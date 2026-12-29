"""Bundle an offline audit of the compiler inputs, IR, and replay checks."""
from pathlib import Path
from hashlib import sha256
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED
import sys

root = Path(sys.argv[1])
out = root / 'pilot'
inputs = [
    'train/source.sha', 'train/params.txt', 'base/functions.txt', 'trial/functions.txt',
    'counts.txt', 'hashes.txt', 'raw/350.csv', 'raw/450.csv', 'raw/350.profraw',
    'raw/450.profraw', 'train.profdata', 'coverage.txt', 'check.log', 'replay.log',
    'resume-base/1.log', 'states.sha',
    'pilot/before.csv', 'pilot/after.csv'
]
# Only the original host probe attempted the two incompatible profile readers.
for log in ('probe/apple.log', 'probe/brew.log'):
    if (root/log).exists():
        inputs.insert(-2, log)
for arm in ('train', 'base', 'trial'):
    inputs += [f'{arm}/build.log']
    inputs += sorted(str(p.relative_to(root)) for p in (root/arm).glob('*.args'))
checks = sorted(root.glob('check-*/*.csv')) + sorted(root.glob('resume-*/[1245].log'))
checks += sorted(root.glob('resume-*/[1245]/*.kmr')) + sorted(root.glob('resume-*/[1245]/*.bin'))
assert len(checks) == 8 * (4 + 1 + 5 + 147)
with ZipFile(out/'proof.zip', 'x') as archive:
    def add(name, data):
        archive.writestr(ZipInfo(name), data, ZIP_DEFLATED, compresslevel=9)
    for name in inputs:
        data = (root/name).read_bytes()
        if name.endswith('.args'):
            data = data.replace(str(Path.home()).encode(), b'$HOME')
        assert str(Path.home()).encode() not in data, name
        add(name, data)
    add('checks.sha', ''.join(f'{sha256(p.read_bytes()).hexdigest()}  {p.relative_to(root)}\n'
                              for p in checks).encode())

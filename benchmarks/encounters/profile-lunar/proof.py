"""Assemble a compact text-only build and verification record. Never ship the profile."""
import hashlib
from pathlib import Path
import sys
import zipfile

root = Path(sys.argv[1]).resolve()
files = ['test.log', 'build.log', 'history-3.log', 'signed.log', 'all.sha256',
         'build/versions.txt', 'build/tool.json', 'build/source.json',
         'probe/example.rs', 'probe/probe.rs', 'probe/ir.txt', 'probe/err']
for arm in ['base', 'trial', 'train']:
    folder = root/'build'/arm
    files.extend(str(p.relative_to(root)) for p in sorted(folder.glob('*.args')))
    files.extend([f'build/{arm}/command.json', f'build/{arm}/build.log'])

with zipfile.ZipFile(root/'proofs.zip', 'x') as out:
    def write(name, data):
        out.writestr(zipfile.ZipInfo(name), data, compress_type=zipfile.ZIP_DEFLATED,
                     compresslevel=9)
    for name in files:
        data = (root/name).read_bytes()
        data.decode('utf-8')
        write(name, data)
    for name, files in [
        ('probe', sorted((root/'probe').iterdir())),
        ('method', sorted((root/'method').iterdir())),
        ('snapshots', sorted((root/'helper').rglob('*.kss'))),
        ('ordinary', sorted((root/'signed').rglob('*.kms'))),
    ]:
        lines = [f'{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.relative_to(root)}\n'
                 for path in files if path.is_file()]
        write(name+'.sha256', ''.join(lines).encode())

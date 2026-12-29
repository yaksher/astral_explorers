"""Archive only the inputs and diagnostics needed for offline audit, never executables."""
import hashlib
from pathlib import Path
import sys
import zipfile

root = Path(sys.argv[1])
series = root / 'series'
checks = sorted(root.glob('check-*/*.csv')) + sorted(root.glob('replay/*/[1245].log'))
checks += sorted(root.glob('replay/*/[1245]/*.kmr'))
assert len(checks) == 8 * (4 + 1 + 5)
names = [
    "versions.txt", "tool.sha", "train/source.sha", "train/params.txt", "counts.txt",
    "base/functions.txt", "trial/functions.txt", "coverage.txt", "hashes.txt",
    "raw/350.csv", "raw/450.csv", "raw/350.profraw", "raw/450.profraw", "train.profdata",
    "series/before.csv", "series/after.csv", "check.log", "replay.log", "replay/base/1.log",
]
for arm in ("train", "trial", "base"):
    names += [f"{arm}/build.log", f"{arm}/build.jsonl"]
    names += sorted(str(p.relative_to(root)) for p in (root/arm).glob('*.args'))

with zipfile.ZipFile(series/'proof.zip', 'x') as z:
    def add(name, data):
        z.writestr(zipfile.ZipInfo(name), data, zipfile.ZIP_DEFLATED, compresslevel=9)
    for name in names:
        data = (root/name).read_bytes()
        if name.endswith(('.args', '.jsonl')):
            data = data.replace(str(Path.home()).encode(), b'$HOME')
        assert str(Path.home()).encode() not in data, name
        add(name, data)
    add('checks.sha', ''.join(f'{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(root)}\n'
                              for p in checks).encode())

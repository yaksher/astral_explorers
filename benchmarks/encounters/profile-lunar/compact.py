"""Publish the full measurement series with one copy of repeated helper files."""
from hashlib import sha256
from pathlib import Path
import sys
import zipfile

root = Path(sys.argv[1]).resolve()
refs = {}
duplicates = []
with zipfile.ZipFile(root/'archive.zip') as source, zipfile.ZipFile(root/'evidence.zip', 'x') as out:
    def write(name, data):
        out.writestr(zipfile.ZipInfo(name), data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    for name in source.namelist():
        data = source.read(name)
        if name.startswith('helper/') and name.count('/') >= 3:
            digest = sha256(data).hexdigest()
            other = refs.setdefault(digest, name)
            if other != name:
                assert source.read(other) == data
                duplicates.append(f'{digest}  {name}  {other}\n')
                continue
        write(name, data)
    write('repeated-helper-files.txt', ''.join(duplicates).encode())
    for path in sorted((root/'method').iterdir()):
        if path.suffix in ['.csv', '.py']:
            write('method/'+path.name, path.read_bytes())

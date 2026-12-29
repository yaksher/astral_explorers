"""Retain all clock rows, excluding machine-specific paths and process lists."""
from pathlib import Path
from tarfile import open as archive
import sys

root, dest = map(Path,sys.argv[1:])
series = root/'series'
paths = [series/'identity.csv', series/'order.log', *sorted((series/'time').glob('*.csv'))]
for folder in (series, root/'extra'):
    for pattern in ('trace-*.csv','work-*.csv'):
        paths.extend(sorted(folder.glob(pattern)))
with archive(dest,'x:xz',preset=4) as tar:
    for path in paths:
        key = path.relative_to(series) if path.parent!=root/'extra' else Path(path.name)
        info = tar.gettarinfo(str(path), str(key))
        info.uid = info.gid = info.mtime = 0
        info.uname = info.gname = ''
        with path.open('rb') as f:
            tar.addfile(info,f)

"""Bundle the four untimed traces. No histories from other experiments."""
import gzip
import io
from pathlib import Path
import sys
import tarfile

root = Path(sys.argv[1])
with tarfile.open(sys.argv[2], 'x:xz', preset=3) as archive:
    for speed in (500, 250):
        for arm in ('stock', 'trial'):
            for file in ('events', 'steps.csv', 'checks.log'):
                key = f'{speed}-{arm}/{file}'
                data = (gzip.decompress((root / (key + '.gz')).read_bytes())
                        if file == 'events' else (root / key).read_bytes())
                info = tarfile.TarInfo(key)
                info.size = len(data)
                archive.addfile(info, io.BytesIO(data))

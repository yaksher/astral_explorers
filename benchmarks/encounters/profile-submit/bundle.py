"""Bundle every launch ledger and raw CSV. Keep original preflight and captures locally."""
from pathlib import Path
import sys
import zipfile

root = Path(sys.argv[1])
prior = Path(sys.argv[2])
with zipfile.ZipFile(root/'evidence.zip','x') as archive:
    def put(name, data):
        archive.writestr(zipfile.ZipInfo(name),data,compress_type=zipfile.ZIP_DEFLATED,compresslevel=9)

    controls = root/'controls'
    controls.mkdir()
    for path in [prior/'helper/base/250.csv',prior/'checks/base/250/timeline/frames.csv']:
        data = path.read_bytes()
        (controls/path.name).write_bytes(data)
        put('controls/'+path.name,data)
    for name in ['series/run.log','eligible.log']:
        put(name,(root/name).read_bytes())
    preflight = (root/'series/preflight.log').read_bytes().splitlines(True)
    put('series/preflight.log',b''.join(line for line in preflight if
        line.startswith((b'Note:',b'/dev/',b'CPU usage:')) or b' UTC ' in line))
    for path in sorted((root/'series/runs').glob('*/*')):
        if path.name in ('frames.csv','frames.csv.err','steps.csv','hashes.txt'):
            put(path.relative_to(root).as_posix(),path.read_bytes())

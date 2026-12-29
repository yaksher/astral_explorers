"""Bundle reproducible text evidence and tiny input tapes. Retain every original locally."""
import zipfile
from capture import *

def retain(p):
    name = p.relative_to(root).as_posix()
    if name.startswith('series/runs/'):
        return p.name in ['frames.csv','frames.csv.err','steps.csv','hashes.txt']
    if name.startswith(('checks/','scene/')):
        return p.name in ['frames.csv','frames.csv.err','steps.csv','mission.txt','mission.txt.err',
                          'replay.log','replay.log.err']
    if name.startswith('helper/'):
        return p.suffix in ['.kmr','.args','.txt','.rs','.csv','.log'] or p.name=='err'
    return name in ['series/run.log','series/preflight.log','helper.log','checks.log','scene.log','frozen.log']

with zipfile.ZipFile(root/sys.argv[3],'x',zipfile.ZIP_DEFLATED,compresslevel=9) as out:
    for p in sorted(root.rglob('*')):
        if p.is_file() and retain(p):
            info = zipfile.ZipInfo(p.relative_to(root).as_posix())
            data = p.read_bytes()
            if info.filename == 'series/preflight.log':
                # Keep unrelated process names and IDs out of version control.
                data = b''.join(line for line in data.splitlines(True)
                                if line.startswith((b'Note:',b'CPU usage:',b'/dev/')) or b' UTC ' in line)
            out.writestr(info,data,compress_type=zipfile.ZIP_DEFLATED,compresslevel=9)
print(digest(root/sys.argv[3]))

"""Pack only study text, excluding private home data and unrelated host processes."""
from pathlib import Path
import sys
from zipfile import ZipFile, ZIP_DEFLATED

root = Path(sys.argv[1])
paths = ['controls.log', 'ordinary.log', 'audit.txt', 'series/run.log']
for arm in ['base','trial']:
    paths.extend(arm+'/'+name for name in ['rust.txt','inputs.json','assets.json'])
for folder in ['checks/*/*','series/runs/*']:
    for path in root.glob(folder+'/*'):
        if path.is_file() and path.suffix in ('.txt','.err','.csv','.log'):
            paths.append(str(path.relative_to(root)))

with ZipFile(root/'evidence.zip','x',ZIP_DEFLATED) as archive:
    for name in sorted(paths):
        archive.writestr(name,(root/name).read_bytes())
    for when in ['pre','post']:
        name = 'series/'+when+'flight.log'
        lines = (root/name).read_text().splitlines()
        archive.writestr(name,''.join(line.rstrip()+'\n' for line in lines
                         if ' UTC ' in line or 'powermode' in line
                         or line.startswith(('CPU usage:','/dev/','Note:', 'Now drawing'))))

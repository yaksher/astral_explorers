"""Preserve checks and timed outputs without private homes or unrelated process names."""
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
import sys

root = Path(sys.argv[1])
with ZipFile(root/'evidence.zip','x',ZIP_DEFLATED) as z:
    for pattern in ['pin.json','check.log','series/run.log','refs/*.csv',
                    'checks/*/*/*/pool.json','checks/*/*/*/err','checks/*/*/*/rows.csv',
                    'series/runs/*/rows.csv','series/runs/*/err']:
        for path in sorted(root.glob(pattern)):
            z.writestr(str(path.relative_to(root)),path.read_bytes())
    for which in ['preflight','postflight','deferred']:
        name = 'series/'+which+'.log'
        z.writestr(name,''.join(s.rstrip()+'\n' for s in (root/name).read_text().splitlines()
                     if ' UTC ' in s or 'powermode' in s or s.startswith(
                         ('Now drawing','CPU usage:','Note:','/dev/'))))

"""Supplemental reflected approaches. Keep these apart from the frozen audit set."""
from pathlib import Path
from math import sqrt
from run_bed import capture
from reduce import audit, write
import sys

cases={'reflect-steep':(6400,-4800,6.4),'reflect-oblique':(4800,-6400,4.8),
       'left':(sqrt(8000**2-20**2),-20,8.),'right':(sqrt(8000**2-20**2),20,8.)}
stock,wall,out=map(lambda s:Path(s).resolve(),sys.argv[1:])
rows=[['arm','case','ticks','tick1_s','end_s','mass_kg','edits','debris','samples','selected_differs','equal_checkpoints','patch_step','patch_part','min_patch_m','legacy_step','legacy_part','min_legacy_m','pair_peak_m']]
for key,v in cases.items():
    for name,exe in [('stock',stock),('wall',wall)]:
        print(key,name,flush=True)
        path=out/key/name
        capture(exe,path,'normal',','.join(map(str,v)))
        rows.append([name,key]+audit(path/'ground-normal',out/key/'stock'/'ground-normal'))
        print(rows[-1],flush=True)
write(out,'mirror',rows)

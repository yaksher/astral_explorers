"""Confirm each accepted contact has a positive impulse and paid rigid work."""
from pathlib import Path
from math import hypot
import sys
from balance import vector, cross, sub, dot
from reduce import read_csv, write

root=Path(sys.argv[1])
hits={(r["case"],r["in_step"]):r for r in read_csv(root/"full/balance.csv") if r["arm"]=="prior"}
checks=[['case','step','mass_kg','impulse_ns','normal_ns','spin_nms','arm_residual_nms','center_shift_m','kinetic_loss_j']]
seen=set()
for r in read_csv(root/"proofs.csv"):
    key=(r["case"],r["step"])
    assert key not in seen
    seen.add(key)
    hit=hits[key]
    assert hit["time_s"]==r["time_s"] and hit["owner"]==r["owner"]
    j=vector(hit,'j')
    l=vector(hit,'dl')
    n=dot(vector(r,'n'),j)
    residual=hypot(*sub(cross(vector(r,'arm_'),j),l))
    d=float(hit["center_shift_m"])
    loss=float(hit["rigid_loss_j"])
    assert n>0 and loss>0 and float(r["fold_shift_m"])==0
    assert residual<1e-4*hypot(*l) and 0<d<.05
    checks.append([*key,hit["mass_kg"],hypot(*j),n,hypot(*l),residual,d,loss])
assert len(seen)==16 and ('normal','3312') in seen
write(root,'response',checks)

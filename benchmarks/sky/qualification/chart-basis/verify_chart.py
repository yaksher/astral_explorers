#!/usr/bin/env python3
"""Validate the production chart matrix expression and alternate lowering."""
import pathlib
import struct
import math
import sys

if len(sys.argv) != 3:
    raise SystemExit('usage: verify_chart.py baseline.f32 candidate.f32')
a,b = (pathlib.Path(p).read_bytes() for p in sys.argv[1:])
if len(a)!=32768 or a != b:
    raise SystemExit('readback length/differential mismatch')
values=list(struct.iter_unpack('<4f',a))
for basis in range(4):
    left=values[512*basis:512*basis+256];right=values[512*basis+256:512*basis+512]
    if not all(math.isfinite(v) for p in left+right for v in p):
        raise SystemExit('nonfinite chart direction')
    worst=max(abs(x-y) for p,q in zip(left,right) for x,y in zip(p,q))
    if worst>1e-6:
        raise SystemExit(f'basis {basis} reference mismatch {worst}')
    print(f'basis {basis}: max absolute channel error {worst:.9g}')
print('all 1024 independent reference vectors and entire 32768-byte differential exact within tolerance')

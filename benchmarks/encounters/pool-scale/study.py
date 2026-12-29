"""Offline checks shared by the ordinary release pilot and its archive."""
import csv
from hashlib import sha256
from pathlib import Path
from itertools import permutations
from random import Random
import math

if not __debug__:
    raise RuntimeError("Enable assertions")
here = Path(__file__).resolve().parent
cases = {'500':'parked 500 181','250':'parked 250 181','fly':'fly 120 1200'}
counts = {key:int(value.split()[-1]) for key,value in cases.items()}
binary = 'cba058522acc96dd1d19233b260d01d4274fb8ea30bd8c9954ea5621ce9eb5b0'


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def rows(path):
    return list(csv.DictReader(path.read_text().splitlines()))


def order():
    rng = Random(231268)
    orders = {c:list(permutations('468'))*2 for c in cases}
    sequence = list(permutations(cases))*2
    rng.shuffle(sequence)
    for variants in orders.values():
        rng.shuffle(variants)
    yield 'launch,block,case,position,workers,order'
    launch = 0
    for block,group in enumerate(sequence,1):
        for case in group:
            triple = ''.join(orders[case][block-1])
            for pos,n in enumerate(triple,1):
                launch += 1
                yield f'{launch:03},{block:02},{case},{pos},{n},{triple}'


def verify(path,ref,case,trace):
    actual = rows(path)
    assert len(actual)==len(ref)==counts[case]
    for i,(a,b) in enumerate(zip(actual,ref,strict=True)):
        assert b['tick']==a['tick']==str(i)
        if trace:
            assert a==dict(tick=str(i),state=b['state']), (path,i)
        else:
            value = float(a.pop('step_ms'))
            assert math.isfinite(value) and value>0
            assert a=={k:v for k,v in b.items() if k!='state'}, (path,i)


def controls(root):
    import json
    pin = json.loads((here/'identity.json').read_text())
    assert pin['sha256']==binary
    assert (root/'check.log').read_text().splitlines()[-1]=='verified'
    assert (here/'order.csv').read_text().splitlines()==list(order())
    refs = {}
    for case in cases:
        file = root/'refs'/(case+'.csv')
        assert digest(file)==pin['reference'][case]
        refs[case] = rows(file)
        for n in [1,4,6,8]:
            folder = root/'checks'/case/str(n)
            pool = json.loads((folder/'trace/pool.json').read_text())
            names = [f'debris-{i}' for i in range(n)] if n>1 else []
            assert [1+len(names),*names,'main'] in pool
            for mode in ['trace','work']:
                verify(folder/mode/'rows.csv',refs[case],case,mode=='trace')
    return refs

"""Raw observer format and shape tests for the FiveF1 attachment."""
import csv
from pathlib import Path
import sys

HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/'impact-depth'))
from hull import Solid, add, bounds, cross, dot, hypot, mul, sub, vec
from reduce import Case, group, parity, records
from record import REVS, sha

STEP = '''phase failed grid elapsed h dt t e id parent child reversed continuous reseated nseated
coupled refine lever fracture sleeve normal orientation a b ra rb travel rest closing metric opened
damage dissipated initial remaining fraction work count kg'''.split()
for who in ['t','e']:
    STEP.extend(f'{who}_{k}' for k in 'kg x v a force torque joules load couple'.split())
POSE = 'time phase kg center velocity'.split()
ENDS = 'tank_damage engine_damage tank engine'.split()
LABELS = dict(step=STEP,pose=POSE)

def audit(p):
    with p.open() as f:
        for row in csv.reader(f):
            if row:
                keys=['seq','owner','type','start']+LABELS[row[2]]+ENDS
                assert len(keys)==len(row), (len(keys),len(row),row[:6])
                yield dict(zip(keys,row))


def shapes(row):
    return [dict(center='0 0 0',shape=row[k]) for k in ('tank','engine')]


def axial(pair):
    tank,engine=[Solid(r,8) for r in pair]
    n=tank.z
    delta=add(sub(engine.com,tank.com),sub(engine.offset,tank.offset))
    on_axis=dot(delta,n)+engine.h*dot(n,engine.z)+tank.h
    tilt=hypot(*cross(n,engine.z))*engine.s
    return on_axis,tilt


def owner(v,q):
    k=int(q)
    if v==250:
        return '1' if k<18 else '6' if k<29 else '10'
    return '1' if k<14 else '5' if k<26 else '9'


def owners(v,q):
    i=int(q)
    if v==250:
        return owner(v,q),('11' if i>=110 else owner(v,q))
    return ('11' if i>=314 else owner(v,q)),('10' if i>=63 else owner(v,q))


def selected(v,row):
    if row['instance']=='15':
        return row['id']==owners(v,row['seq'])[0]
    return row['instance']=='16' and row['id']==owners(v,row['seq'])[1]


def transfer(v):
    return 109 if v==250 else 62


def is_pair(v,row):
    return set(owners(v,row['seq'])) == {row['a'],row['b']}


def latest(v,reference):
    current=HERE.parents[3]/'wt-604b364f-e0b/dist/23-gear-check/clocks/saturn-4'
    path=current/f'{v}-markers.csv'
    with path.open() as f:
        markers=list(csv.DictReader(f))
    assert len(markers)==len(reference)==181
    first=next((i for i,(x,y) in enumerate(zip(markers,reference)) if x!=y),None)
    assert first==(161 if v==250 else None)
    proofs=dict(combined_markers=sha(path),first_mismatch=first)
    for phase in ['dry-natural','natural']:
        path=current/f'{phase}-{v}/windows.csv'
        with path.open() as f:
            rows=list(csv.DictReader(f))
        assert all(r['state']==m['state'] and r['limited']=='false'
                   for r,m in zip(rows[:3],reference))
        assert len(rows)>=3
        proofs[phase]=[sha(path),rows[:3]]
    return proofs


def extract(v,root):
    key=parity('after',v,root)
    c=Case('after',v,root)
    key['audit']=sha(c.folder/'audit.csv')
    assert key['audit']==sha(root/f'{v}-1/audit.csv')
    markers=list(records(c.folder,'markers'))
    logs=[r for r in audit(c.folder/'audit.csv') if r['owner']==owner(v,r['seq'])
          and int(r['seq'])<=transfer(v)]
    shapes=group(r for r in records(c.folder,'shapes') if selected(v,r))
    keep={}
    for q,rows in shapes.items():
        state=c.clock[q]
        if int(state['tick'])>2:
            continue
        if state['phase'] in ['accepted','cut','initial','publish'] or int(q)<=transfer(v)+5 or q in ('313','314'):
            assert len(rows)==7,(v,q,len(rows))
            keep[q]=rows
    keys={q:owners(v,q) for q in keep}
    def inventory(name):
        return [r for r in records(c.folder,name) if r['seq'] in keys and
                r['id'] in keys[r['seq']] and
                (name=='joints' or r['part'] in ('Part(28)','Part(29)'))]
    clock={q:r for q,r in c.clock.items() if int(r['tick'])<=2}
    # Reuse one previously captured later floor correction. This run's
    # new terrain logging stops at 27 ms, before that distinct event.
    later={}
    if v==500:
        prior=HERE.parents[2]/'dist/21-impact-depth/dry3'
        for workers in [1,4]:
            folder=prior/f'500-{workers}'
            [floor]=[r for r in records(folder,'floor') if r['seq']=='459' and r['id']=='10']
            assert floor['time']==clock['459']['time']
            assert all(floor['applied']==r['center'] for r in keep['459'] if r['id']=='10')
            assert [r for r in records(folder,'shapes') if r['seq']=='459' and selected(v,r)]==keep['459']
            assert not later or later==floor
            later=floor
    return dict(later=later,digests=key,markers=markers[:3],latest=latest(v,markers),audit=logs,shapes=keep,
                clock=clock,joints=inventory('joints'),tanks=inventory('tanks'),
                floor=[r for q in clock for r in c.floor[q] if r['id'] in owners(v,q)],
                rows=[r for q in clock for r in c.rows[q] if c.clock[q]['phase']=='solve'
                      and (is_pair(v,r) or (int(q)<=transfer(v)+3 and owner(v,q) in (r['a'],r['b'])))],
                near=[r for q in keep for r in c.near[q] if is_pair(v,r)])


def export(root,folder):
    import gzip,json
    assert sha(root/'tests')==(root/'tests.sha256').read_text().split()[0]
    data=dict(source=REVS['after'],binary=sha(root/'tests'),
              overlay=(root/'overlay.txt').read_text()+(root/'structure.sha256').read_text())
    for speed in [250,500]:
        data[str(speed)]=extract(speed,root)
    folder.mkdir(parents=True,exist_ok=True)
    with (folder/'steps.json.gz').open('xb') as f:
        with gzip.GzipFile(fileobj=f,filename='',mode='wb',mtime=0) as stream:
            stream.write(json.dumps(data,separators=(',',':')).encode())


if __name__=='__main__':
    export(*map(Path, sys.argv[1:]))

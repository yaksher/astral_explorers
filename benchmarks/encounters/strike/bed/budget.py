"""Check each accepted witness against the ordinary solver work and one actual mark."""
from pathlib import Path
from filecmp import cmp
from collections import defaultdict
from struct import unpack_from
import sys
from checks import same
from reduce import read_csv, write

root,out=map(Path,sys.argv[1:])
rows=[["case","arrival","time_s","owner","solves","edit_step","push_ns","closing_mps",
       "compression_j","contact_loss_j","soil_share","points","scale","mass_kg","density",
       "engaged_kg","crater_radius_m"]]
proofs=defaultdict(list)
for r in read_csv(out/'proofs.csv'):
    proofs[r['case']].append(r)
for case, group in proofs.items():
    folder=root/'shadow2' if case=='normal' else root/'shadow-extra'/case
    base=root/'source-observed' if case=='normal' else root/'source-phases'/case
    d=folder/'ground-normal'
    b=base/'ground-normal'
    same(d,b)
    for name in ('frames.csv','events.csv','pairs.csv','path.csv'):
        assert cmp(d/name,b/name,shallow=False)
    for item in (b/'beds').glob('*.bin'):
        assert cmp(d/'beds'/item.name,item,shallow=False)
    lines=(d/'test.log').read_text().splitlines()
    frames={(f['stage'],f['time_s'],f['owner']):f for f in read_csv(d/'frames.csv')}
    for r in group:
        t=r['time_s']
        edits={(row['step'],row['full']) for row in frames.values() if row['time_s']==t and row['stage']=='edit'}
        (edit,bed),=edits
        a=frames['arrival',t,r['owner']]
        assert a['step']==r['step'] and int(edit)>int(a['step'])
        def binary(id):
            return (d/'beds'/(id+'.bin')).read_bytes()
        data=binary(bed)
        old=binary(a['full'])
        assert len(data)==len(old)+42 and data[8:-42]==old[8:]
        _,x,y,z,radius,depth,profile=unpack_from('<B5dB',data,-42)
        assert profile==1 and depth==.22*radius
        def event(label):
            vals=[s for s in lines if s.startswith(label+','+t+',')]
            row,=set(vals)
            return len(vals),row.split(',')[2:]
        n,values=event('BUDGET')
        m,mark=event('MARK')
        mass,compression,density,speed,engaged,rim=map(float,mark)
        assert m==n==lines.count('CHALLENGE,'+r['start_s']+','+t)
        assert speed==float(values[1]) and radius==rim and compression==float(values[2])
        assert float(values[0])>0 and compression<=float(values[3])
        assert compression>=250000 and engaged==min(mass,2*compression/(speed*speed))
        assert values[4:]==['0','1','1']
        rows.append([case,r['step'],t,r['owner'],n,edit,*values,mass,density,engaged,rim])
assert len(rows)==17
write(out,'budget',rows)

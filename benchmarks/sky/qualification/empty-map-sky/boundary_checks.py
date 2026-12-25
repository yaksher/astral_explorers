from guard import excluded
import math,struct

def scene(key=3):
    s=[0.]*92;s[0]=1440.;s[1]=900.;s[2]=2.;s[16]=720.;s[17]=450.;s[18]=780.;s[37]=-160001.;s[38]=9900.;s[29]=0.;s[42]=float(key);return s

# Strict threshold boundary in actual float-representable inputs:
# D = 160000, 16*r + .01*D = 158400 + 1600 = 160000.
for d,expected in [(159999,False),(160000,False),(160001,True)]:
    s=scene();s[37]=-float(d);assert bool(excluded(s))==expected,(d,excluded(s))
assert excluded(scene(0)) is None  # Earth shader depth override, even if s29 is zero.
assert excluded(scene(3)) is not None
# Directly visible and ambiguous near-sphere cases must keep full pass.
for center in [(0,0,1e8),(0,0,1000),(0,0,0)]:
    s=scene();s[35:38]=center;assert excluded(s) is None
s=scene();s[35:38]=[-1e8,0,1e6];assert excluded(s) is not None
invalid=[(2,1.),(2,3.),(0,63.),(0,8193.),(1,63.),(1,8193.),(16,-1.),(16,1441.),(17,-1.),(17,901.),(18,31.),(18,32769.),(35,math.inf),(36,math.nan),(37,-1.01e18),(38,999.),(38,1.01e12),(29,-1.),(29,1.01e12),(42,-1.),(42,32768.),(42,3.5),(42,20.)]
for index,value in invalid:
    s=scene();s[index]=value;assert excluded(s) is None,(index,value)
print('fallback boundary PASS:',len(invalid),'invalid inputs; strict guard equality; visible/inside sphere; Earth style depth override; lateral positive')
# Count exactly how many divergent Scene keys the real broad sky cache would
# see, in addition to eligible totals; all scene words except slot7 compared.
raw=open('scenes.bin','rb').read();records=list(struct.iter_unpack('<4B92f',raw));keys=[];eligible=[]
for row in records:
    s=row[4:];keys.append(tuple(struct.pack('<f',x) for i,x in enumerate(s) if i!=7));eligible.append(excluded(s) is not None)
changed=[i==0 or keys[i]!=keys[i-1] for i in range(len(records))]
print('actual broad cache-key changes across synthetic camera sequence',sum(changed),'eligible changed keys',sum(a and b for a,b in zip(changed,eligible)))

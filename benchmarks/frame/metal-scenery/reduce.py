"""Check warmed results against clean controls. Preserve warm-up in diagnostics."""
from collections import defaultdict
import csv
import gzip
import hashlib
import math
import shutil
import subprocess
from pilot import lab, here, cases

def stats(values):
    ordered=sorted(values)
    return [len(values),*(ordered[math.ceil(p*len(values))-1] for p in (.5,.95,.99,1)),
            sum(v>1000/60 for v in values),sum(v>1000/30 for v in values),round(sum(values),6)]

def write(name, rows):
    with (here/name).open('w') as out:
        csv.writer(out,lineterminator='\n').writerows(rows)

def compress(name, lines):
    (here/name).write_bytes(gzip.compress(('\n'.join(lines)+'\n').encode(),mtime=0))

def analyze():
    images=[['group','run','sha256']]
    transfer=['group,run,callback,slot,revision,patches,trees,sprites,shapes,glyphs,poses,effects,bytes,copied,total,cpu_ns']
    clocks='callback_ms callback_cpu_ms submit_ms submit_cpu_ms gpu_ms queue_ms slot_wait_ms completion_ms end_to_end_ms'.split()
    timing=[]
    samples=defaultdict(list)
    controls={}
    for group,count in [('check',24),('probe',48),('clean',120)]:
        files=sorted((lab/group).glob('*.csv'))
        assert len(files)==len(cases)*(3 if group=='check' else 4)
        for path in files:
            _,arm_scene=path.stem.split('-',1)
            arm,scene=arm_scene.rsplit('-',1)
            image=hashlib.sha256(path.with_suffix('.png').read_bytes()).hexdigest()
            images.append([group,path.stem,image])
            assert controls.setdefault((group,scene),image)==image
            lines=path.read_text().splitlines()
            rows=list(csv.DictReader(lines))
            assert len(rows)==count
            for i,row in enumerate(rows):
                assert controls.setdefault((scene,i),row['patches'])==row['patches']
            if group=='clean':
                if not timing:
                    timing.append('run,'+lines[0])
                timing.extend(f'{path.stem},{line}' for line in lines[1:])
                for row in rows:
                    for clock in clocks:
                        value=float(row[clock])
                        for key in (arm,path.stem):
                            samples[scene,clock,key].append(value)
                continue
            if arm=='stock':
                continue
            log=path.with_suffix('.log').read_text().splitlines()
            data=[line.split(',')[1:] for line in log if line.startswith('transfer,')]
            assert len(data)==count+30, path
            for i,fields in enumerate(data):
                assert len(fields)==13 and int(fields[0])==i%3
                signature=fields[:10]+fields[11:12]
                assert controls.setdefault(('layout',scene,i),signature)==signature
                transfer.append(','.join([group,path.stem,str(i),*fields]))
                moved=int(fields[10])
                size=int(fields[9])
                if arm in ('forced','copy-stock') or not int(fields[1]):
                    assert moved==size
                if i>=30:
                    assert int(fields[2])==int(rows[i-30]['patches'])
                    if group=='probe':
                        for key in (arm,path.stem):
                            samples[scene,'copy_ms',key].append(int(fields[-1])*1.e-6)
                            samples[scene,'copied_bytes',key].append(moved)
    write('images.csv',images)
    compress('transfer.csv.gz',transfer)
    compress('clean.csv.gz',timing)
    shutil.copyfile(lab/'process.csv',here/'process.csv')
    shutil.copyfile(lab/'queued/results.csv',here/'queued.csv')
    summary=[['case','clock','arm','n','p50','p95','p99','worst','gt16_ms','gt33_ms','total']]
    for key,values in sorted(samples.items()):
        row=stats(values)
        if key[1]=='copied_bytes':
            row[5:7]=['','']
        summary.append([*key,*row])
        if not key[2][0].isdigit() and key[1] in ('submit_cpu_ms','gpu_ms','end_to_end_ms','copy_ms','copied_bytes'):
            print(*key,*row[1:4])
    write('summary.csv',summary)
    pairs=[]
    for scene in cases:
        pair=lab/f'{scene}.png'
        subprocess.run(['magick',lab/'clean'/f'0-stock-{scene}.png',lab/'clean'/f'1-trial-{scene}.png',
                        '-resize','432x280','+append',pair],check=True)
        pairs.append(pair)
    subprocess.run(['magick',*pairs,'-append',here/'panel.jpg'],check=True)

if __name__=='__main__':
    analyze()

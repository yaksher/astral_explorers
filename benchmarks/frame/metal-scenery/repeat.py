"""Reduce an independent reversed series without pooling different host loads."""
from collections import defaultdict
import csv
import hashlib
import shutil
from pilot import here, lab, cases
from reduce import stats, write, compress

ref = {}
data = defaultdict(list)
images = [['run','sha256']]
timing = []
clocks = 'callback_ms callback_cpu_ms submit_ms submit_cpu_ms gpu_ms queue_ms slot_wait_ms completion_ms end_to_end_ms'.split()
for path in sorted((lab/'repeat').glob('*.csv')):
    index,arm,scene = path.stem.split('-')
    baseline = lab/'clean'/f'0-stock-{scene}.png'
    image = path.with_suffix('.png').read_bytes()
    assert baseline.read_bytes() == image, path
    images.append([path.stem,hashlib.sha256(image).hexdigest()])
    lines = path.read_text().splitlines()
    if not timing:
        timing.append('run,'+lines[0])
    timing.extend(f'{path.stem},{line}' for line in lines[1:])
    rows = list(csv.DictReader(lines))
    assert len(rows)==120
    for i,row in enumerate(rows):
        assert ref.setdefault((scene,i),row['patches'])==row['patches']
        for metric in clocks:
            for key in (arm,path.stem):
                data[scene,metric,key].append(float(row[metric]))
assert len(images)==1+6*len(cases)
write('repeat-images.csv',images)
compress('repeat.csv.gz',timing)
shutil.copyfile(lab/'repeat-process.csv',here/'repeat-process.csv')
shutil.copyfile(lab/'offsets-queued/results.csv',here/'offsets-queued.csv')
rows=[['case','clock','arm','n','p50','p95','p99','worst','gt16_ms','gt33_ms','total']]
for key,values in sorted(data.items()):
    row=stats(values)
    rows.append([*key,*row])
    if not key[2][0].isdigit() and key[1] in ('submit_cpu_ms','gpu_ms','end_to_end_ms'):
        print(*key,*row[1:4],row[5],row[6])
write('repeat-summary.csv',rows)

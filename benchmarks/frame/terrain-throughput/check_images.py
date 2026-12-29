"""Match ordered patch counts and actual images without masking screen regions."""
from locations import narrow, work, report
import csv
import hashlib
import subprocess

results=[]
for run in (['pilot'] if narrow else ['initial','pilot']):
    folder=work/run
    scenes={'control','flight','map'}
    if run=='pilot':
        scenes.add('steady')
    for scene in sorted(scenes):
        sample=folder/f'0-base-{scene}.png'
        expected=sample.read_bytes()
        with sample.with_suffix('.csv').open() as f:
            counts=[r['patches'] for r in csv.DictReader(f)]
        assert counts, sample
        for arm in ['0-base','1-trial','2-trial','3-base']:
            path=folder/f'{arm}-{scene}.png'
            assert path.read_bytes()==expected,path
            with path.with_suffix('.csv').open() as f:
                assert [r['patches'] for r in csv.DictReader(f)]==counts,path
        results.append([run,scene,len(counts),hashlib.sha256(expected).hexdigest()])
with (report/'matched.csv').open('w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow('run scene frames_per_arm sha256'.split())
    w.writerows(results)
for scene in ['flight','map','control','steady']:
    for arm in ['0-base','1-trial']:
        subprocess.run(['magick',work/'pilot'/f'{arm}-{scene}.png','-resize','432x280',
                        work/f'{arm}-{scene}.png'],check=True)
    subprocess.run(['magick',work/f'0-base-{scene}.png',work/f'1-trial-{scene}.png',
                    '+append',work/f'{scene}.png'],check=True)
subprocess.run(['magick',*(work/f'{n}.png' for n in ['flight','map','control','steady']),
                '-append',report/'panel.jpg'],check=True)

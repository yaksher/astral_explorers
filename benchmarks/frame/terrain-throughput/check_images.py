"""Match ordered patch counts and actual images without masking screen regions."""
from pathlib import Path
import csv
import hashlib
import subprocess

here=Path(__file__).resolve().parent
study=here.parents[2]/'target/study'
results=[]
for run in ['initial','pilot']:
    folder=study/run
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
with (here/'matched.csv').open('w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow('run scene frames_per_arm sha256'.split())
    w.writerows(results)
for scene in ['flight','map','control','steady']:
    for arm in ['0-base','1-trial']:
        subprocess.run(['magick',study/'pilot'/f'{arm}-{scene}.png','-resize','432x280',
                        study/f'{arm}-{scene}.png'],check=True)
    subprocess.run(['magick',study/f'0-base-{scene}.png',study/f'1-trial-{scene}.png',
                    '+append',study/f'{scene}.png'],check=True)
subprocess.run(['magick',*(study/f'{n}.png' for n in ['flight','map','control','steady']),
                '-append',here/'panel.jpg'],check=True)

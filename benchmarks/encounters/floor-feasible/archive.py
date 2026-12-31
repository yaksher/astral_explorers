"""Optional local replay of retained paired traces and restored slow contacts."""
import argparse
import gzip
from pathlib import Path
from tempfile import TemporaryDirectory

from study import BASE, Data, HERE, INPUT, OUT, encode, one, report
from capture import read
from record import sha
import export
import reduce


def check_cuts(folder, crater):
    reduce.CRATER=crater
    with TemporaryDirectory(dir=OUT) as tmp:
        replay=Path(tmp)
        export.export(folder,replay)
        with gzip.open(BASE/'poses.json.gz') as a,gzip.open(replay/'poses.json.gz') as b:
            assert a.read()==b.read()
        for name,rows in report.report(replay).items():
            assert encode(rows)==(BASE/(name+'.csv')).read_bytes()
    print('Original dry 500 and 250 captures match at 1/4, seven reductions match')


def windows(crater,d):
    def control(name):
        pins=(crater/'SHA256SUMS').read_text().splitlines()
        path=crater/'after/detail-500'/name
        assert f'{sha(path)}  {path.relative_to(crater)}' in pins
        return path
    last=control('last.ter').read_bytes()
    rows=list(read(control('windows.csv')))
    for tick,j in [(51,'0'),(52,'1'),(53,'8'),(56,'11'),(57,'12'),(58,'13'),(59,'14'),(60,'15')]:
        a=rows[tick]
        marker=d.v['markers'][tick]
        assert a['state']==marker['state'] and a['end']==marker['end_s']
        assert a['limited']=='false' and a['manual']=='0'
        bed=d.beds[j]
        assert int(a['edits'])==bed.count and int(a['bowls'])==len(bed.bowls)
        raw=bytes.fromhex(bed.raw)
        assert len(raw)==int(a['bytes'])
        yield dict(journal=j,tick=tick,**{k:a[k] for k in
            ('end','state','edits','bowls','skids','trials','refinements','casts','starts')},
            matches_later_prefix=(raw[8:]==last[8:len(raw)]))


def slow(folder):
    late=INPUT/'rest-pair'
    expected=one(r for r in read(late/'expected.csv') if r['first']=='2675')
    for worker in ('1','4'):
        d=folder/('2675-'+worker)
        files=0
        for name,digest in expected.items():
            if name.endswith(('.csv','.txt')):
                assert sha(d/name)==digest
                files+=1
        assert files==10
        events=list(read(d/'events.csv'))
        assert len(events)==8 and not any(r['tick']=='2679' for r in events)
        assert next(r['tick'] for r in events if int(r['tick'])>2679)=='2681'
        assert all(r['high']=='false' and r['full']=='true' for r in read(d/'selection.csv'))
        for target in read(late/'transition.csv'):
            sample=one(r for r in read(d/'bed.csv') if r['time']==target['time'] and r['id']=='11')
            assert all(sample[k]==target[k] for k in sample)
            stages={r['phase']:r for r in read(d/'states.csv') if r['time']==target['time'] and r['id']=='11'}
            gain=sum(float(stages['bed'][k])-float(stages['free'][k]) for k in ('k','spin','u','cf'))
            assert abs(gain-float(target['net']))<1e-5
        grid=list(read(d/'grid.csv'))
        for r in read(late/'wall.csv'):
            key=r['minimum']
            selected=[s for s in grid if all(s[k]==r[k] for k in ('time','id','phase'))]
            assert len(selected)==576
            low=min(selected,key=lambda s:float(s[key]))
            assert all(low[k]==r[k] for k in low)
    print('Restored 2675 to 2686 matched both worker counts, 2679 samples and work verified')


if __name__=='__main__':
    cli=argparse.ArgumentParser()
    cli.add_argument('cut',type=Path)
    cli.add_argument('crater',type=Path)
    cli.add_argument('restored',type=Path)
    args=cli.parse_args()
    check_cuts(args.cut,args.crater)
    data=encode(windows(args.crater,Data()))
    path=OUT/'report/windows.csv'
    path.parent.mkdir(exist_ok=True)
    assert data==(HERE/'results/windows.csv').read_bytes()
    path.write_bytes(data)
    slow(args.restored)

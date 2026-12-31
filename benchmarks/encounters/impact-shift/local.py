"""Extract or replay only the accepted poses for the three independent checks."""
import csv
import gzip
import io
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

from bracket import OUT
from results import birth, table
from shifts import all_rows, cluster
from screen import records

HERE=Path(__file__).resolve().parent
PINS={
    'stock1/base':({3002},{11,12}),
    'stock1/trial':({2863,2872,2896},{11,12}),
    'stock2/trial':({2863,3296,3303,3766,4003,4729},{11,12,28}),
    'dry4/base':({3030,3063},{11,29}),
    'dry5/trial':({1960,1962,1964,1965,1966,1968},{10,11}),
}


def extract():
    def subset(directory, name, include):
        reader=records(OUT/directory,name,True)
        text=io.StringIO()
        writer=csv.writer(text,lineterminator='\n')
        header=next(reader)
        writer.writerow(header)
        for row in reader:
            if name=='audit':
                r=dict(seq=row[0],id=row[1])
            else:
                r=dict(zip(header,row,strict=True))
            if include(r):
                writer.writerow(row)
        key=f'{directory}/{name}.csv'
        assert key not in files
        files[key]=text.getvalue()

    files={}
    for prefix,(seq,ids) in PINS.items():
        path=prefix+'-witness-500-1'
        names=['clock','audit','floor','shapes']
        if prefix=='dry5/trial':
            names+=['tanks','rows']
        for name in names:
            subset(path,name,lambda r:int(r['seq']) in seq and
                ('id' not in r or int(r['id']) in ids) and
                ('i' not in r or int(r['i']) in (0,3)))
    path='dry4/trial-birth-500-1'
    seq={int(r['seq']) for r in records(OUT/path,'clock') if r['tick'] in ('62','63')}
    seq.update(range(2171,2188))
    for name in ['shapes','tanks','rows','clock','floor','joints']:
        subset(path,name,lambda r: int(r['seq']) in seq and
            ('id' not in r or int(r['id']) in (9,31)) and
            ('i' not in r or int(r['i']) in (0,10,11,14)))
    for directory in (path,'dry4/trial-witness-500-1'):
        subset(directory,'markers',lambda r:int(r['tick'])<66)
    data=json.dumps(files,separators=(',',':')).encode()
    (OUT/'report/poses.json.gz').write_bytes(gzip.compress(data,compresslevel=9,mtime=0))


def verify(infile):
    report=OUT/'report'
    report.mkdir(exist_ok=True)
    with TemporaryDirectory(dir=report) as tmp:
        root=Path(tmp)
        with gzip.open(infile,'rt') as stream:
            for key,text in json.load(stream).items():
                p=(root/key).resolve()
                assert root in p.parents and p.suffix=='.csv'
                p.parent.mkdir(parents=True,exist_ok=True)
                p.write_text(text)
        for name,rows in [('birth',birth(root/'dry4')),('shifts',all_rows(root)),('cluster',cluster(root))]:
            name+='.csv'
            table(root/name,rows)
            assert (root/name).read_bytes()==(HERE/'results'/name).read_bytes()
            print(name,'matched')


if __name__=='__main__':
    if sys.argv[1:]==['extract']:
        extract()
        verify(OUT/'report/poses.json.gz')
    else:
        verify(HERE/'results/poses.json.gz')

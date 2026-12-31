"""Package a single copy after exact prefix, restore and worker checks."""
import csv
import gzip
import json
import sys

from trace import OUT, guard


def files(folder):
    return {p.name: guard.sha(p) for p in folder.iterdir() if p.suffix in ('.csv','.ter','.bed')}


def export(root):
    assert guard.sha(root/'tests') == (root/'tests.sha256').read_text().split()[0]
    for mode,tick in [('shadow',53),('58',58)]:
        ref=root/f'500-{mode}-1'
        baseline=guard.OUT/'audit'/ref.name
        pins=files(ref)
        for w in ('1','4'):
            for save in ('',f'-save{tick}'):
                folder=root/f'500-{mode}-{w}{save}'
                assert pins==files(folder)
                assert '1 passed; 0 failed' in (folder/'run.log').read_text()
        assert len(list(csv.DictReader((ref/'markers.csv').open())))==tick+1
        # Compare only complete prefixes of the unchanged original audit.
        for name in pins:
            if name=='trace.csv' or name.endswith('.bed'):
                continue
            data=(ref/name).read_bytes()
            old=(baseline/name).read_bytes()
            if name.endswith('.csv'):
                previous=old.splitlines(keepends=True)
                active=[previous[0]]+[r for r in previous[1:] if int(r.split(b',',1)[0])<=tick]
                assert data==b''.join(active),name
            else:
                assert data==old
        if mode=='shadow':
            stock=(ref/'trace.csv').read_bytes()
        else:
            trace=(ref/'trace.csv').read_bytes()
            assert trace.startswith(stock)
        print(mode,len(pins),'matched across 4 launches and unchanged original prefix')
    return dict(trace=trace.decode(),beds={p.stem:p.read_bytes().hex() for p in sorted(ref.glob('*.bed'))})


if __name__=='__main__':
    root=(OUT/sys.argv[1]).resolve()
    assert __debug__ and root.parent==OUT
    data=export(root)
    with (root/'records.json.gz').open('xb') as raw:
        with gzip.GzipFile(filename='',fileobj=raw,mode='wb',mtime=0,compresslevel=9) as f:
            f.write(json.dumps(data,separators=(',',':')).encode())

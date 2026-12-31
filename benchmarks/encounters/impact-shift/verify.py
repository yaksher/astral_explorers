"""Recheck pins, observer inputs and the accepted streams across worker counts."""
import gzip
import hashlib

from lab import OUT, LATE, sha
from screen import records
from results import table


def verified():
    for tag in ('stock1','stock2','dry4','dry5'):
        d=OUT/tag
        exe=d/'observer'
        assert sha(exe)==(d/'pin.sha256').read_text().split()[0]
        rev=(d/'overlay.txt').read_text().split()[0]
        paired=list(sorted(d.glob('*-4/matches.txt')))
        assert len(paired)=={'stock1':4,'stock2':2,'dry4':17,'dry5':8}[tag]
        files=tests=restored=0
        for pairs in paired:
            assert 'test result: ok.' in (pairs.parent/'run.log').read_text()
            first=d/(pairs.parent.name[:-1]+'1')
            assert 'test result: ok.' in (first/'run.log').read_text()
            for line in pairs.read_text().splitlines():
                digest,name=line.split()
                path=first/name
                with (path.open('rb') if path.exists() else gzip.open(str(path)+'.gz','rb')) as f:
                    assert hashlib.file_digest(f,'sha256').hexdigest()==digest
                files+=1
        if tag.startswith('dry'):
            for n in ('1','4'):
                result=(d/f'trial-tests-all-{n}/run.log').read_text()
                assert '58 passed; 0 failed; 1 ignored;' in result
                tests+=58
                for row in records(LATE,'expected'):
                    target=d/'frozen'/(row['first']+'-'+n)
                    for name,digest in row.items():
                        if name.endswith(('.csv','.txt')):
                            assert sha(target/name)==digest
                            restored+=1
            assert restored==120 and sha(d/'frozen/cycles.csv')==sha(LATE/'cycles.csv')
        else:
            for n in ('1','4'):
                run=(d/f'trial-witness-500-{n}/run.log').read_text()
                assert 'populated coast survived separating arm' in run
        yield dict(tag=tag,source=rev,binary=sha(exe),sources=sha(d/'overlay.txt'),
                   pairs=len(paired),matched=files,frozen=restored,test_passes=tests)


if __name__=='__main__':
    table(OUT/'report/verified.csv',verified())

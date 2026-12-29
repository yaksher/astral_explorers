"""Materialize only the small-pool harness in a new directory. No historical timings."""
from hashlib import sha256
from pathlib import Path
import sys

here = Path(__file__).resolve().parent
original = here.parent/'pool-scale'
base = '3f3036ce99c75f02c906360bfbc72d18be3f9215'
old = '750d48284f627835dc38b1920085a995864a3465'


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def prepare(dest):
    if not __debug__:
        raise RuntimeError('Keep assertions enabled')
    dest.mkdir()
    for line in (here/'inputs.sha256').read_text().splitlines():
        expected,name = line.split()
        assert digest(original/name)==expected
    changes = {
        'host.py': [('target/pool','target/small'),(old,base)],
        'study.py': [('231268','231234'),("'468'","'234'"),('1,4,6,8','1,2,3,4')],
        'check.py': [('1,4,6,8','1,2,3,4')],
        'reduce.py': [("'468'","'234'"),("'68'","'23'")],
        'test_study.py': [("'468'","'234'")],
        'bundle.py': [("['preflight','postflight','deferred']","['preflight','postflight']")],
        'verify.py': [(digest(original/'identity.json'),digest(here/'identity.json')),
                      ('2ed9ce6cf424fb7c8dabc6374e4eebe46e2e355969071612352ff5e9cbe641db',digest(here/'order.csv')),
                      ('1798542420',"int((root/'series/start.txt').read_text())")],
        'identity.json': [(old,base)],
        'run.py': [("end = start+100","end = start+100\n    with (root/'series/start.txt').open('x') as f:\n        print(int(start),file=f)")],
    }
    changes['bundle.py'].append(("'series/run.log'","'series/run.log','series/start.txt'"))
    for name,edits in changes.items():
        text = (original/name).read_text()
        for a,b in edits:
            assert text.count(a)==1,(name,a)
            text = text.replace(a,b)
        (dest/name).write_text(text)
    assert digest(dest/'identity.json')==digest(here/'identity.json')
    (dest/'order.csv').write_bytes((here/'order.csv').read_bytes())


if __name__=='__main__':
    prepare(Path(sys.argv[1]))

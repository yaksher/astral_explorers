"""Extract a portable slice of the two checked captures, preserving f64 strings."""
import csv
import gzip
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'impact-depth'))
from reduce import Case, feature, parity, records
from record import REVS, sha

PAIR = 27, 0, 29, 0
STATE = 'mass center velocity spin right nose com ix iy iz k rot'
ROW = ('time dt sustained iterations a b mutual depth closing after_close rebound push loss '
       'normal impulse arm_a arm_b vel_a vel_b')
FIELDS = dict(step='id stage time dt high '+STATE+' shape', pose='time phase id '+STATE,
              cast='start dt hit depth supported proj_a proj_b prior curved earliest limit '
                   'route align opening initial finish normal', velocity=ROW, split=ROW)


def read_audit(path):
    with path.open() as source:
        for row in csv.reader(source):
            if row:
                fields = ('tick seq kind '+FIELDS[row[2]]).split()
                assert len(row) == len(fields)
                yield dict(zip(fields, row))


def select(c):
    if c.key['speed'] == 250:
        c.opening()
        q = c.timeline[0][-1]
        c.select('published', q, c.chosen['new-pair'][1])
    else:
        for label, q, pair in [
            ('attached', '1', (0,51,0,54)),
            ('other-stack', '1', (1,51,1,54)),
            ('before-27', '1322', (12,5,13,2)), ('after-27', '1323', (27,0,13,2)),
            ('before-29', '2842', (27,0,13,2)), ('after-29', '2843', PAIR)]:
            c.select(label, q, pair)
        hits = [int(q) for q, rows in c.near.items() if any(feature(r)==PAIR for r in rows)]
        assert min(hits) == 4078 and max(hits) < 4500
        for q, row in c.clock.items():
            if 52 <= int(row['tick']) <= 62 and row['phase'] not in ('solve', 'carried'):
                c.select(q, q, PAIR)
    return c.chosen


def extract(base, speed):
    digests = parity('after', speed, base)
    c = Case('after', speed, base)
    audit = c.folder/'audit.csv'
    digests['audit'] = sha(audit)
    assert digests['audit'] == sha(base/f'{speed}-1/audit.csv')
    chosen = select(c)
    need = {}
    for q, (a,i,b,j) in chosen.values():
        need.setdefault(q,set()).update([(str(a),str(i)), (str(b),str(j))])
    ids = {q: {i for i,_ in v} for q,v in need.items()}
    def states(name):
        return [r for r in records(c.folder,name) if r['seq'] in need
                and r['id'] in ids[r['seq']] and (name != 'shapes' or
                (r['id'],r['i']) in need[r['seq']])]
    out = dict(digests=digests, chosen=chosen, markers=list(records(c.folder,'markers')),
               shapes=states('shapes'), joints=states('joints'), tanks=states('tanks'))
    keep = [q for q,r in c.clock.items() if q in need or
            (speed==500 and 52 <= int(r['tick']) <= 62)]
    out['clock'] = {q:c.clock[q] for q in keep}
    # One or two fixture pairs per sequence, including both intact stacks.
    features = {}
    for q, pair in chosen.values():
        features.setdefault(q, set()).add(pair)
    out['near'] = [r for q in keep for r in c.near[q] if feature(r) in features.get(q, ())]
    out['rows'] = [r for q in keep for r in c.rows[q]]
    if speed == 500:
        out['starts'] = [r for r in records(c.folder,'starts') if (r['a'],r['b'])==('27','29')]
        out['audit'] = [r for r in read_audit(audit) if r['seq'] in out['clock']]
        out['floor'] = [r for q in keep if c.clock[q]['phase']=='accepted' for r in c.floor[q]]
        journals = {}
        for row in out['floor']:
            raw = row['journal']
            if raw:
                row['journal'] = journals.setdefault(raw, str(len(journals)))
        out['journals'] = {key:raw for raw,key in journals.items()}
    return out


def export(base, path):
    assert (base/'tests.sha256').read_text().split()[0] == sha(base/'tests')
    data = dict(source=REVS['after'], overlay=(base/'overlay.txt').read_text()
                +(base/'swing.sha256').read_text(), binary=sha(base/'tests'))
    for speed in [250, 500]:
        data[str(speed)] = extract(base, speed)
    path.mkdir(parents=True, exist_ok=True)
    with (path/'poses.json.gz').open('xb') as f:
        with gzip.GzipFile(fileobj=f, filename='', mode='wb', mtime=0) as output:
            output.write(json.dumps(data, separators=(',',':')).encode())


if __name__=='__main__':
    export(*map(Path, sys.argv[1:]))

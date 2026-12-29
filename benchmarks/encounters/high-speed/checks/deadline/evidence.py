"""Pack only the observed deadline boundaries and per-solid motion coefficients."""
import csv
import gzip
import io
from itertools import groupby
from math import dist

from audit import require
from geometry import Box
from capture import digest, frames, number, records, solid, vector

PUBLICATION = 1e-9


def targets(report):
    return {row['case']:row for row in records(report/'targets.csv')
            if row['half_ticks']=='4' and row['origin']=='free_hi'
            and row['case'].startswith(('pair-','tank-'))}


def archive(path, rows):
    stream = io.StringIO()
    writer = csv.DictWriter(stream, fieldnames=rows[0].keys(), lineterminator='\n')
    writer.writeheader()
    writer.writerows(rows)
    path.write_bytes(gzip.compress(stream.getvalue().encode('ascii'),mtime=0))


def loaded(path):
    with gzip.open(path,'rt',encoding='ascii',newline='') as stream:
        return {case:list(rows) for case,rows in groupby(csv.DictReader(stream), key=lambda r:r['case'])}


def collect(control,report,export,out):
    motion = []
    poses = []
    hashes = {(r['case'],r['file']):r['sha256'] for r in records(report/'inputs.csv')}
    for case,goal in targets(report).items():
        src = control/case
        trial = export/case
        require(digest(trial/'steps.csv')==hashes[case,'steps.csv']==digest(src/'steps.csv'),
                'published state changed')
        require(digest(src/'path.csv')==hashes[case,'path.csv'],'changed pose stream')
        deadline = number(goal['requested_s'])
        solid_motion = trial/'motion.csv'
        if solid_motion.exists():
            rows = list(records(solid_motion))
            start,end = number(rows[0]['start']),number(rows[0]['end'])
            motion.extend(dict(case=case,**r) for r in rows)
        elif case=='tank-glance':
            start,end = number(goal['before_s']),number(goal['after_s'])
        else:
            raise ValueError('missing accepted trial')
        require(start<deadline<=end,'wrong interval')
        # Keep the last state at the start. Check all zero-time states at the end.
        before = after = None
        for _,rr in frames(src/'path.csv'):
            t = number(rr[0]['end_s'])
            if t>end:
                break
            if t==start:
                before = rr
            if start<t<end:
                raise ValueError('intervening sample')
            if t==end:
                if not after:
                    after = rr
                    require(rr[0]['stage']=='advanced' and number(rr[0]['start_s'])==start,
                            'not a single accepted advance')
                else:
                    require(same_geometry(after,rr),'instantaneous change at publication')
        require(before and after,'missing boundaries')
        if case=='tank-glance':
            # The no-candidate path did not build a proxy. Check the two
            # one-part dry tanks were centred on the recorded mass centres.
            ids = {rr[0]['sample']:rr for rr in (before,after)}
            body = {k:rows for k,rows in frames(src/'bodies.csv') if k in ids}
            require(digest(src/'bodies.csv')==hashes[case,'bodies.csv'] and
                    ids.keys()==body.keys(),'missing or changed tanks')
            for k,rr in ids.items():
                centres = {r['owner']:vector(r) for r in body[k]}
                require(all(dist(vector(r),centres[r['owner']])<1e-7 for r in rr),
                        'off-centre tank')
        poses.extend(before+after)
    out.mkdir(parents=True,exist_ok=True)
    archive(out/'motion.csv.gz',motion)
    archive(out/'poses.csv.gz',poses)


def same_geometry(a,b):
    # The stock tick may discharge fuel after the trial. Require the
    # identity and all projected supports to survive that boundary.
    fields = 'owner slot part source_id index kind section shape edited dry'.split()
    if len(a)!=len(b):
        return False
    for x,y in zip(a,b):
        if any(x[k]!=y[k] for k in fields):
            return False
        p,q = solid(x),solid(y)
        movement = dist(p.center,q.center)
        if isinstance(p,Box):
            movement += sum(dist(x,y) for x,y in zip(p.halves,q.halves))
        else:
            movement += (dist(p.axis,q.axis)*p.bound + abs(p.length-q.length)/2
                         + max(abs(p.base-q.base),abs(p.top-q.top)))
        if movement>PUBLICATION:
            return False
    return True

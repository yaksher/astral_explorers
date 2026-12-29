"""Link evidence to a second capture only when the required inputs match."""
import argparse
import csv
import hashlib
import io
import sys
from pathlib import Path

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from audit import emit, require
from capture import digest, records
from deadline.evidence import loaded, targets

HERE = Path(__file__).resolve().parent
SOURCE = '072bad18b91447d236dac093d6be746944c899893e03fcd137c67652c953c285'


def correspond(case,inputs,independent,expected):
    require(independent.get('steps.csv')==inputs['steps.csv'],'changed step records '+case)
    if not expected:
        require(case=='tank-glance' and 'motion.csv' not in independent,
                'missing or unexpected motion '+case)
    else:
        require(independent.get('motion.csv')==expected,'changed motion '+case)


def compare(control,export):
    report = HERE.parent/'split-v2'
    require(digest(export/'src-tree/src/transient.rs')==SOURCE,'wrong material source')
    motion = loaded(HERE/'motion.csv.gz')
    goals = targets(report)
    hashes = {}
    for r in records(report/'inputs.csv'):
        hashes.setdefault(r['case'],{})[r['file']] = r['sha256']
    require(len(hashes)==14 and len(goals)==12 and goals.keys()<=hashes.keys(),
            'incomplete fixture set')
    results = []
    for case,expected in hashes.items():
        require(set(expected)=={'steps.csv','path.csv','events.csv','bodies.csv'},
                'incomplete input manifest '+case)
        inputs = {name:digest(control/case/name) for name in expected}
        require(inputs==expected,'changed path '+case)
        data = dict(case=case,**{name[:-4]+'_sha256':h for name,h in inputs.items()})
        if case in goals:
            trial = export/case
            independent = {p.name:digest(p) for p in trial.glob('*.csv')}
            rows = motion.get(case,[])
            coefficient_hash = None
            if rows:
                # Recreate the exact test-export header and ordered records
                # from the packed v2 observations (without the case key).
                buffer = io.StringIO()
                writer = csv.DictWriter(buffer,[k for k in rows[0] if k!='case'],
                                        extrasaction='ignore',lineterminator='\n')
                writer.writeheader()
                writer.writerows(rows)
                coefficient_hash = hashlib.sha256(buffer.getvalue().encode('ascii')).hexdigest()
            correspond(case,inputs,independent,coefficient_hash)
            data.update(motion_rows=len(rows),motion_sha256=coefficient_hash,
                        published=len(list(records(trial/'steps.csv'))))
        results.append(data)
    return results


if __name__=='__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('control',type=Path)
    parser.add_argument('export',type=Path)
    parser.add_argument('output',type=Path)
    options = parser.parse_args()
    rows = compare(options.control,options.export)
    emit(options.output,rows)
    print(len(rows),'unchanged paths,',sum(r.get('published',0) for r in rows),
          'steps,',sum(r.get('motion_rows',0) for r in rows),'motion rows')

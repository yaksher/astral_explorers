"""Adversarial cases drawn from parked 500 trace1, trials 37 and 174."""
import csv
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from export import BASE, HERE, source_id
from reader import (ancestry, annotation, attempts, batch, check_annotation, group, inputs,
                    published, read)
from reduce import KEYS, overlaps, window


def kind(r):
    return type(r).__name__


class Reader(unittest.TestCase):
    def setUp(self):
        self.rows=list(read(HERE/'base/contest.raw'))
        self.groups=group(self.rows,kind)
        self.cuts=ancestry(self.groups)
        with (HERE.parents[1]/'high-speed/work/ticks.csv').open() as stream:
            self.controls=[r for r in csv.DictReader(stream) if r['case']=='500'][:5]
        self.public=published(self.groups,self.controls,self.cuts)
        self.b=next(r for r in self.groups['B'] if r.batch==177)
        self.block=[r for r in self.rows if r.batch==177 and kind(r) in KEYS]

    def test_contest(self):
        slots,jobs,order,stop,signal,join,e=batch(self.b,self.block,self.cuts)
        self.assertEqual(order,[12,11,10,9,8])
        self.assertEqual((signal.slot,stop,max(jobs,key=lambda i:jobs[i].end)),(8,10,9))
        self.assertEqual((e.kind,e.value,jobs[stop].shortened),(1,jobs[stop].reached,1))
        reports={r.slot:r.when for r in self.groups['H']}
        intervals=window(jobs,signal,join,stop,reports)
        self.assertEqual(intervals['exposed_restored_ns'],63542)
        self.assertEqual(overlaps(jobs[9],signal.when),70292)
        self.assertEqual((slots[10].tag,slots[10].slot),(20,10))
        self.assertNotIn(20,self.public[4])
        self.assertEqual(self.public[0][7],3)  # survivor, in the old slot

    def test_wrong_stop(self):
        for i in [8,9]:
            rows=[r._replace(slot=i) if kind(r)=='I' else r for r in self.block]
            with self.assertRaisesRegex(ValueError,'serial-priority'):
                batch(self.b,rows,self.cuts)

    def test_false_success(self):
        for n in (36,177):
            b=next(r for r in self.groups['B'] if r.batch==n)
            rows=[r._replace(kind=0,value=0) if kind(r)=='E' else r
                  for r in self.rows if r.batch==n and kind(r) in KEYS]
            with self.assertRaisesRegex(ValueError,'suppressed'):
                batch(b,rows,self.cuts)

    def test_missing_evidence(self):
        for k in 'SJHQI':
            row=next(r for r in self.block if kind(r)==k)
            with self.assertRaises((ValueError,KeyError)):
                batch(self.b,[r for r in self.block if r!=row],self.cuts)

    def test_after_stop_claim(self):
        first=next(r.when for r in self.groups['H'] if r.first)
        rows=[r._replace(claim=first+1,begin=first+1) if kind(r)=='J' and r.slot==9
              else r for r in self.block]
        with self.assertRaises(ValueError):
            batch(self.b,rows,self.cuts)

    def test_false_publication(self):
        slots,jobs,_,winner,_,_,e=batch(self.b,self.block,self.cuts)
        for i,field,value in [(10,'tick_end_body',10), (10,'tick_end_body',12),
                              (10,'tick_end_body',9), (10,'tick_end_body',jobs[10].worker),
                              (10,'motion','accepted'),(9,'motion','accepted'),(9,'role','required'),
                              (7,'role','restored'),(8,'role','stop'),(8,'source_body',8)]:
            a=annotation(self.b,e,slots[i],jobs,winner,self.public)
            a[field]=value
            with self.assertRaisesRegex(ValueError,field):
                check_annotation(self.b,e,slots[i],jobs,winner,self.public,a)

    def test_hidden_retry(self):
        # Rebase only the sequence counters of the two extracted trials.
        ts={37:1,174:2}
        bs={36:1,177:2,178:3}
        rows=[r._replace(trial=ts[r.trial],batch=bs.get(r.batch,0)) for r in self.rows
              if kind(r) in 'TDRBE']
        refs=[dict(trials=int(i in [0,4])) for i in range(5)]
        attempts(group(rows,kind),refs)
        wrong=[r._replace(decision=6) if kind(r)=='D' and r.trial==1 else r for r in rows]
        with self.assertRaisesRegex(ValueError,'accepted'):
            attempts(group(wrong,kind),refs)
        wrong=[r._replace(target=self.b.target) if kind(r)=='B' and r.batch==3 else r for r in rows]
        with self.assertRaisesRegex(ValueError,'chronology'):
            attempts(group(wrong,kind),refs)

    def test_source_mask_and_release(self):
        for column in ('source','logical','column'):
            rows=[r._replace(**{column:999}) if kind(r)=='M' and r.tag==7 else r for r in self.rows]
            with self.assertRaisesRegex(ValueError,'parent slot'):
                ancestry(group(rows,kind))
        rows=[r._replace(slot=1-r.slot) if kind(r)=='P' and r.after and r.tick==0 and r.slot<2
              else r for r in self.rows]
        with self.assertRaisesRegex(ValueError,'lifecycle'):
            published(group(rows,kind),self.controls,self.cuts)

    def test_inputs(self):
        with self.assertRaisesRegex(ValueError,'exact'):
            source_id(BASE[:8])
        with TemporaryDirectory() as directory:
            path=Path(directory)
            meta=json.loads((HERE/'base/inputs.json').read_text())
            meta['revision']='0'*40
            (path/'inputs.json').write_text(json.dumps(meta))
            with self.assertRaisesRegex(ValueError,'revision mismatch'):
                inputs(path,BASE)
            meta['revision']=BASE
            (path/'inputs.json').write_text(json.dumps(meta))
            (path/'controls.csv').write_text('corrupt')
            with self.assertRaisesRegex(ValueError,'wrong control'):
                inputs(path,BASE)


if __name__=='__main__':
    unittest.main()

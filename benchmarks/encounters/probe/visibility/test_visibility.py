"""Python only. Markers synthesized here must never be used for measurements."""
import csv
import io
from types import SimpleNamespace
import json
import re
import sys
import unittest
from collections import Counter
from pathlib import Path

from generate import BASE, HERE, LEDGER, PLAN, blob, digest, pins
from observe import K, V, Probe, decode, inspect, history
from reader import ROWS
from reduce_visibility import bias, REPS, ARMS
from replay import load_blocks
from verify import RUNTIME, inputs

OVERLAY = Path(sys.argv.pop(1))
ARCHIVE = Path(sys.argv.pop(1))


def normalized(s):
    return ''.join(s.split())


def ordinary(stock, changed):
    # Remove only the observation statements. Compare all remaining expressions,
    # traversal, exits and retries, including Oldest and both serial paths.
    s = changed.replace('.inspect(|_| super::ledger::claim())','')
    s = s.replace('let was_empty = guard.1.is_none();','')
    s = re.sub(r'if matches!\(order, Order::Newest\) \{\s*super::ledger::(?:publish\(i, was_empty, guard.1.unwrap\(\)\)|join\(pending.len\(\)\));\s*\}', '',s)
    s = s.replace('if parallel::active() { ledger::cleaned(); }','')
    s = re.sub(r'ledger::(?:entry|zero_replan|shortened|segment|replan|exit|stop)\([^;]+?\);|ledger::\w+\(\);','',s)
    s = s.replace('ledger::job(i,piece,self.time,0,paired.then_some(self.time),\n                    |piece| piece.step_piece(self.time, &self.terrain, None, paired.then_some(self.time)));',
                  'piece.step_piece(self.time, &self.terrain, None, paired.then_some(self.time));')
    s = s.replace('ledger::job(i,piece,earliest,1,None,|p|p.step_to(earliest, &self.terrain));',
                  'piece.step_to(earliest, &self.terrain);')
    s = s.replace('ledger::job(i,piece,self.time,2,Some(limit),\n                    |p|p.step_piece(self.time, &self.terrain, None, Some(limit)));',
                  'piece.step_piece(self.time, &self.terrain, None, Some(limit));')
    return normalized(stock) == normalized(s)


def fixture(p, candidate=None, at=2, trigger=None):
    token = {}
    high = -1
    for n, i in enumerate(sorted(p.signals, key=lambda i: (p.signals[i],i!=p.first.slot)),1):
        high = max(high,i)
        token[i] = p.b.batch << 32 | n << 16 | (high+1)
    markers = [K(*p.b[:3],p.join)]
    for i,j in p.jobs.items():
        v = V(*p.b[:3],i,j.segments,0,0,0,0)
        if i == candidate:
            v = v._replace(at=at,token=token[trigger],seen=max(j.begin,p.signals[trigger])+1)
        markers.append(v)
    return markers,token


def check(p, markers, token):
    return inspect(p,markers,token,p.unseen,True)


class Checks(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.batches = {p.b.batch:p for p in load_blocks(LEDGER/'base/contest.raw')}
        cls.p = cls.batches[177]

    def test_pins_and_paths(self):
        pins(BASE)
        with self.assertRaisesRegex(ValueError,'unexpected source'):
            pins(RUNTIME)
        self.assertEqual(digest(HERE/'plan.md'),PLAN)
        self.assertEqual(digest(OVERLAY/'overlay.json'),digest(HERE/'overlay.json'))
        expected = json.loads((HERE/'overlay.json').read_text())['files']
        self.assertEqual(expected,{str(p.relative_to(OVERLAY)):digest(p) for p in OVERLAY.rglob('*.rs')})
        for path, start, end in [('src/debris_parallel.rs','pub(super) fn advance(',None),
                                 ('src/debris.rs','    fn step_piece(','    fn check_rest('),
                                 ('src/debris.rs','    pub(super) fn probe_floor(',None)]:
            def part(s):
                return s[s.index(start):s.index(end) if end else None]
            s = part(blob(BASE,path).decode())
            a = part((OVERLAY/path).read_text())
            self.assertTrue(ordinary(s,a))
            self.assertFalse(ordinary(s,a.replace('target','changed_target',1)))
        text = (OVERLAY/'src/observer.rs').read_text()
        self.assertEqual(text.count('    run(p);'),1)
        self.assertNotIn('record(', text.split('pub fn entry()')[1].split('pub fn zero_replan')[0])
        self.assertIn('w.entries > 1 && w.at == 0', text)

    def test_archive(self):
        self.assertEqual(inputs(ARCHIVE,RUNTIME),json.loads((LEDGER/'combined/inputs.json').read_text()))
        p = next(p for p in load_blocks(ARCHIVE/'trace1-500.raw') if p.b.batch==1162)
        self.assertEqual((p.first.slot,p.stop,p.e.kind),(8,11,2))
        # Invent a marker to verify accounting only. Slot 9 really reported,
        # so its original endpoint still blocks any elapsed credit.
        m,t = fixture(p,9,3,11)
        c = check(p,m,t)
        self.assertEqual((c['suppressed'],c['elapsed_ns']),(1,0))
        self.assertGreater(c['worker_ns'],0)
        self.assertEqual(c['tail_ns']+c['cleanup_ns']+c['return_ns'],p.e.finish-p.end)
        for old in (ARCHIVE/'trace1-500.raw',LEDGER/'base/contest.raw'):
            with old.open() as stream, self.assertRaises(ValueError):
                decode(stream,True)

    def test_first_and_later(self):
        p = self.p
        m,t = fixture(p,9,2,10)
        c = check(p,m,t)
        self.assertEqual((c['contested'],c['dropped']),(1,1))
        self.assertGreater(c['elapsed_ns'],0)
        with self.assertRaisesRegex(ValueError,'priority'):
            check(p,*fixture(p,9,2,8))
        # In the reversed tied order the high reporter also closes the queue.
        for first in (8,10):
            q = Probe(p.b,[r._replace(first=int(first==r.slot),when=p.signals[10])
                           if type(r).__name__=='H' else r for r in p.records],p.cuts)
            self.assertEqual(check(q,*fixture(q,9,2,10))['dropped'],1)

    def test_poll_latches_even_on_tie(self):
        p = self.p
        m, t = fixture(p,9,2,10)
        self.assertEqual(p.jobs[9].segments,8)
        for stamp in (p.signals[10]+1,p.signals[10]):
            rows = [r._replace(seen=stamp) if isinstance(r,V) and r.slot==9 else r for r in m]
            c = check(p,rows,t)
            self.assertEqual([c[k+'_polls'] for k in ('complete','required','winner','restored')],
                             [0,1,0,2])
            self.assertEqual((c['polls'],c['boundaries']),(3,9))
            self.assertEqual(c['ties'],int(stamp == p.signals[10]))
        q = self.batches[178]
        full = check(q,*fixture(q))
        self.assertEqual(full['boundaries'],full['polls'])
        self.assertEqual(full['polls'],full['complete_polls'])
        self.assertGreater(full['polls'],0)

    def test_stale_tie_partial_and_terminal(self):
        p = self.p
        m,t = fixture(p,9,2,10)
        def mutate(**kw):
            return [r._replace(**kw) if isinstance(r,V) and r.slot==9 else r for r in m]
        self.assertEqual(check(p,mutate(seen=p.signals[10]),t)['elapsed_ns'],0)
        self.assertEqual(check(p,mutate(seen=p.jobs[9].end),t)['elapsed_ns'],0)
        self.assertEqual(check(p,*fixture(p))['elapsed_ns'],0)
        for kw in (dict(at=0),dict(at=1),dict(at=9),dict(entries=7),dict(zero=1),
                   dict(token=t[10]-(1<<32)),dict(seen=p.signals[10]-1)):
            with self.assertRaises(ValueError):
                check(p,mutate(**kw),t)
        for truncated in (m[1:],m[:-1],m+m[:1]):
            with self.assertRaises(ValueError):
                check(p,truncated,t)
        with self.assertRaises(ValueError):
            check(p,m,{8:t[8]})
        with self.assertRaises(ValueError):
            inspect(p,m,t,p.unseen-1,True)
        with self.assertRaises(ValueError):
            inspect(p,m,t,p.unseen,False)

    def test_zero_replan_and_controls(self):
        p = self.p
        q = Probe(p.b,[r._replace(replans=1) if r==p.jobs[9] else r for r in p.records],p.cuts)
        m,t = fixture(q,9,2,10)
        m = [r._replace(zero=1) if isinstance(r,V) and r.slot==9 else r for r in m]
        self.assertEqual(check(q,m,t)['zero'],1)
        p = self.batches[178]
        c = check(p,*fixture(p))
        self.assertEqual(c['complete_polls'],c['polls'])
        self.assertEqual(c['elapsed_ns'],0)
        with self.assertRaises(ValueError):
            inspect(self.batches[36],m,t,None,True)

    def test_history_without_credit(self):
        # Entire historical 250 case, test encoding only. Give every job a
        # synthetic "no observation" marker. No files or inferred savings.
        with (ARCHIVE/'controls.csv').open() as stream:
            controls = [r for r in csv.DictReader(stream) if r['case']=='250']
        common = {}
        for stamp, label in [(False,'trace1'),(True,'trace2')]:
            path = ARCHIVE/f'{label}-250.raw'
            pools = {p.b.batch:p for p in load_blocks(path) if p.pool}
            words = {b:fixture(p)[1] for b,p in pools.items()}
            buf = io.StringIO()
            count = 0
            def emit(*args):
                nonlocal count
                count += 1
                print(*args,sep=',',file=buf)
            with path.open() as stream:
                for line in stream:
                    code, *rest = line.strip().split(',')
                    record = ROWS[code](*map(int,rest))
                    b = record.batch
                    if not stamp:
                        clocks = {'claim','begin','finish','when','joined'}
                        if code=='J':
                            clocks.add('end')
                        record = record._replace(**{k:0 for k in clocks if k in record._fields})
                    if code=='Q':
                        emit(code,*record,pools[b].unseen)
                        emit('K',*record)
                    elif code=='H':
                        emit(code,*record,words[b][record.slot])
                    else:
                        emit(code,*record)
                        if code=='J' and b in pools:
                            emit('V',*record[:3],record.slot,record.segments,0,0,0,0)
            emit('Z',1,int(stamp),1362,count)
            buf.seek(0)
            identity, totals, census = history(SimpleNamespace(open=lambda:buf),stamp,controls,common)
            self.assertEqual(sum(c['elapsed_ns'] for c in totals.values()),0)
            self.assertEqual(len(census),1319)
            if not stamp:
                first = identity
            else:
                self.assertEqual(first,identity)

    def test_footer(self):
        valid = 'V,0,1,1,1,2,0,0,0,0\nZ,1,1,0,1\n'
        self.assertEqual(decode(io.StringIO(valid),True)[0]['V'][0].entries,2)
        for s in (valid.split('Z')[0],valid+'x',valid.replace('Z,1,1','Z,1,0'),
                  valid.replace('Z,1,1,0,1','Z,1,1,0,2')):
            with self.assertRaises(ValueError):
                decode(io.StringIO(s),True)

    def test_bias(self):
        samples = {(a,n):Counter(extra=50,visible=10) for a in ARMS for n in REPS}
        self.assertFalse(bias(samples))
        samples['stamp',1]['extra'] = 61
        self.assertEqual(bias(samples),['extra spread'])
        samples['count',1]['visible'] = samples['count',2]['visible'] = 14
        self.assertIn('visible center',bias(samples))


if __name__=='__main__':
    unittest.main()

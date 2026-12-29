"""Replay archived contests and negative controls without running the game."""
import unittest

from verify import HERE, LEDGER
from replay import floor, load_blocks, readers, restored_after_instant
from screen import POLICIES, bound, queue, span, percent


class Checks(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.base={p.b.batch:p for p in load_blocks(LEDGER/'base/contest.raw')}
        cls.combined={p.b.batch:p for p in load_blocks(HERE/'combined.raw')}

    def test_earlier_is_absolute(self):
        p=self.base[177]
        self.assertEqual((p.first.slot,p.stop,max(p.jobs,key=lambda i:p.jobs[i].end)),(8,10,9))
        self.assertEqual((p.stock().kind,p.stock().value),(1,0.08844161052982115))
        self.assertEqual(p.stock().restored,(8,9))
        self.assertEqual(p.stock().unclaimed,tuple(range(8)))
        with self.assertRaisesRegex(ValueError,'incorrect winner'):
            p.stock(bug=True)
        self.assertEqual(self.base[178].e.kind,0)

    def test_relative_rejection(self):
        p=self.combined[1106]
        self.assertEqual((p.first.slot,p.stop,p.stock().kind),(11,21,2))
        self.assertEqual(p.e.value,4554446215532716032)
        self.assertEqual(p.stock().restored,tuple(range(8,21)))
        with self.assertRaisesRegex(ValueError,'incorrect winner'):
            p.stock(bug=True)
        with self.assertRaisesRegex(ValueError,'uncertain'):
            p.queue({11})
        with self.assertRaisesRegex(ValueError,'uncertain'):
            p.queue({21})

    def test_fifo_and_nested_join(self):
        for p in [*self.base.values(),*self.combined.values()]:
            c=bound(p)
            self.assertEqual(p.span,c['joined_ns']+c['finalize_ns']+c['serial_ns'])
            if not p.pool:
                self.assertEqual(c['serial_ns'],p.span)
                continue
            fifo=p.queue(set())
            self.assertEqual(fifo.end+p.tail,p.join)
            self.assertEqual(p.join+p.post,p.e.finish)
            self.assertEqual(fifo.outcome,p.expected)
            self.assertGreaterEqual(p.service,p.active_floor)
            for name in POLICIES:
                d=queue(p,name)
                self.assertGreaterEqual(d['frontier_cap_ns'],d['delta_ns'])

    def test_open_restoration_and_forbidden_priority(self):
        p=self.combined[1035]
        r=p.queue(p.full)
        self.assertEqual((r.first,r.outcome.slot),(8,9))
        self.assertEqual(r.outcome.restored,(7,8))
        self.assertLess(r.frontier,r.closed)
        out=restored_after_instant(p,r,0,p.full)
        self.assertEqual(out[:3],p.expected[:3])
        self.assertEqual(out.restored,(0,7,8))
        self.assertIn(1,out.unclaimed)
        self.assertNotIn(0,out.unclaimed)
        with self.assertRaisesRegex(ValueError,'higher priority'):
            restored_after_instant(p,r,p.stop+1,p.full)

    def test_zero_credit_for_hidden_service(self):
        p=self.combined[1018]
        self.assertTrue(p.full)
        self.assertEqual(p.oracle(p.full),0)
        self.assertEqual(queue(p,'fill')['delta_ns'],0)
        self.assertEqual(floor([1,1,1,1,1]),2)
        self.assertEqual(floor([1,1,1,7]),7)
        self.assertEqual(floor([]),0)

    def test_refinement(self):
        p=self.combined[1075]
        r=p.queue(p.full)
        self.assertTrue(p.must_refine)
        self.assertEqual(readers(p,r.waiting),(9,0,61292))
        self.assertEqual(queue(p,'refine')['delta_ns'],0)
        self.assertEqual(queue(p,'refine')['prior_missing'],0)
        # Service ns cannot be charged as wall if a different lane hides it.
        self.assertEqual(queue(p,'fill')['mandatory_gap_ns'],0)
        self.assertEqual(queue(self.combined[1092],'fill')['mandatory_gap_ns'],8063)

    def test_success_executes_all_work(self):
        p=self.combined[1012]
        r=p.queue(p.full)
        self.assertEqual(set(r.launches),set(p.jobs))
        self.assertFalse(r.waiting)
        self.assertEqual(queue(p,'fill')['delta_ns'],-4544)
        self.assertEqual(queue(p,'barrier')['delta_ns'],-23708)

    def test_no_coverage_no_credit(self):
        self.assertEqual(span({}),0)
        self.assertEqual(percent(0,0),'')
        self.assertEqual(span({32:(120,300),33:(500,650)}),330)


if __name__=='__main__':
    unittest.main()

import unittest

import boundaries
from lookahead import MS, NS, P, attempt, choose, commands, read, run
from prices import prices


class TestCosts(unittest.TestCase):
    def test_selection_is_causal(self):
        self.assertTrue(choose("charged", [4*MS], MS, False))
        self.assertTrue(choose("charged", [NS, NS], MS, False))
        self.assertFalse(choose("charged", [4*MS-NS], MS, False))
        self.assertFalse(choose("charged", [4*MS], MS-NS, False))
        self.assertFalse(choose("charged", [4*MS], MS, True))
        self.assertFalse(choose("charged", None, P, False))

    def test_ready_candidate_does_not_escape(self):
        ticks = [[4*MS], [2*MS], [MS]]
        held = run(ticks, "charged", [])
        self.assertEqual(held.ends, [4*MS, P+NS, 2*P+MS])
        self.assertEqual(held.stats["overhead"], MS//4+NS)
        self.assertEqual(read(held.ends).missed, 0)
        tie = run(ticks, "ideal", [])
        self.assertEqual(tie.ends, [4*MS, P, 2*P])
        self.assertEqual(read(tie.ends).missed, 1)
        self.assertEqual(read(tie.ends, 0, False).missed, 0)

    def test_checkpoint_join_and_due_edges(self):
        parts = [3*MS, 4*MS]
        start = 5*MS
        fee = MS//4
        for at, discarded in ((start+1, 0), (start+fee, 0), (start+fee+NS, 3*MS),
                              (start+fee+3*MS, 3*MS), (start+fee+3*MS+NS, 7*MS),
                              (P-NS, 7*MS), (P, 7*MS)):
            result = attempt(start, P, parts, "charged", at)
            self.assertEqual(result.waste, discarded)
            self.assertEqual(result.end, max(result.unblock, P)+7*MS)
            self.assertEqual(result.overhead, fee*2)
            self.assertGreaterEqual(result.unblock, at+fee)
        relaxed = attempt(start, P, parts, "ideal", start+NS)
        self.assertEqual((relaxed.waste, relaxed.unblock), (NS, start+NS))

    def test_spanning_poll_with_and_without_invalidation(self):
        ticks = [[10*MS], [4*MS, 6*MS], [MS]]
        accepted = run(ticks, "charged", [P+NS])
        self.assertEqual(accepted.stats["carry"], 1)
        self.assertEqual(accepted.stats["carried"], 20*MS+MS//4-P)
        self.assertEqual(accepted.targets, [2])
        self.assertEqual(accepted.stats["split"], 1)
        retry = run(ticks, "charged", [P-NS, P, P+NS])
        self.assertEqual(retry.targets, [1, 1, 2])
        self.assertEqual(retry.dispatch, [20*MS+MS//2, 20*MS+MS//2, 30*MS+MS//2])
        self.assertEqual(retry.stats["total"], 31*MS+MS//2)
        self.assertEqual(retry.stats["discard"], 1)
        self.assertEqual(retry.stats["queue"], 3)

    def test_fifo_capacity(self):
        ticks = [[4*MS], [MS]]
        result = run(ticks, "charged", [P-NS]*128)
        self.assertEqual(result.targets, [1]*128)
        self.assertEqual(result.stats["queue"], 128)
        self.assertEqual(result.stats["discard"], 1)
        with self.assertRaises(ValueError):
            run(ticks, "charged", [P-NS]*129)

    def test_sparse_boundary_counterexample(self):
        case, _, _, sliced = next(prices())
        ticks = [[n*NS for n in t] for t in sliced]
        sent = commands(case, len(ticks), "sparse")
        j = sent.index(33*P + NS)
        old, new = [run(ticks, mode, sent) for mode in ("immediate", "charged")]
        self.assertEqual((old.targets[j], new.targets[j]), (33, 34))
        self.assertLess(new.ends[32], sent[j])
        self.assertGreater(old.ends[32], sent[j])
        self.assertGreater(new.public[j]-old.public[j], 6*MS)


class TestDry(unittest.TestCase):
    def test_authority(self):
        for case, rows in boundaries.load().items():
            self.assertEqual(boundaries.audit(rows), (len(rows),
                             {"500": 581, "250": 612, "fly": 817}[case], rows[-1].state))

    def test_parked_and_changed_paths_stop(self):
        row = boundaries.load()["500"][0]
        for inputs in (["pause"], ["stage"], ["suspend", "save", "resume"]):
            w, _, _ = boundaries.drain(boundaries.Writer(), inputs)
            with self.assertRaises(ValueError):
                w.propose(row)
        with self.assertRaises(ValueError):
            boundaries.drain(boundaries.Writer(), ["neutral"]*129)

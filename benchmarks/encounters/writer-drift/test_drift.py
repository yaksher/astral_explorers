"""Clock-free checks of the observer, including adjacent and overwritten publications."""
from pathlib import Path
import subprocess
import tempfile
import unittest

import overlay
import series
from reduce import breakdown, deadlines, match, offset, reason, reduce, table


class Drift(unittest.TestCase):
    def test_stock_loop_retained(self):
        stock = subprocess.check_output(["git", "show", overlay.BASE + ":src/physics_worker.rs"], text=True)
        actual = overlay.instrument(stock)
        self.assertTrue(actual.startswith(stock))
        self.assertEqual(actual.count("world.tick()"), stock.count("world.tick()") + 1)
        self.assertEqual(actual.count("after_tick(epoch, tick, lag, published, stop)"), 1)
        self.assertEqual(actual.count("self.slot.swap(tagged, Ordering::AcqRel)"), 2)
        self.assertRaises(ValueError, overlay.instrument, stock.replace("world.tick()", "world.step()"))

    def test_order(self):
        plan = list(series.plan())
        self.assertEqual(len(plan), 34)
        for case, count in (("500", 6), ("250", 6), ("fly", 2)):
            cases = [item for item in plan if item["case"] == case]
            for arm in ("natural", "trace", "input"):
                phases = [item["phase"] for item in cases if item["arm"] == arm]
                self.assertEqual(len(phases), 2 if arm == "input" else count)
                self.assertEqual(phases.count(1), phases.count(3))
            for block in range(count):
                self.assertEqual(next(r["arm"] for r in cases if r["block"] == block),
                                 "natural" if block % 2 == 0 else "trace")

    def test_reset_thresholds(self):
        self.assertEqual(reason(100_000_000, 0, 110_000_000, 16, 0), "none")
        self.assertEqual(reason(100_000_001, 0, 110_000_000, 16, 0), "lag")
        self.assertEqual(reason(100_000_001, 0, 110_000_000, 16, 1), "both")
        self.assertEqual(reason(10, 9, 15, 16, 1), "none")
        self.assertEqual(reason(10, 9, 16, 16, 1), "stop")
        self.assertEqual([offset(i) for i in (1, 2, 3)], [16666667, 33333333, 50000000])

    def test_generation_join(self):
        writes = [dict(gen=i, steps=step, hits=0, sim_s=step / 60, overwritten=lost,
                       exchange=10*i-1, published=10*i)
                  for i, (step, lost) in enumerate([(0, 0), (1, 0), (2, 1), (2, 0)], 1)]
        reads = [dict(begin=t-1, consumed=t, steps=step, hits=0, sim_s=step / 60, hit=hit)
                 for t, step, hit in [(2, 0, 0), (11, 0, 1), (18, 0, 0), (31, 2, 1), (42, 2, 1)]]
        match(writes, reads)
        self.assertEqual([r["gen"] for r in reads], [0, 1, 1, 3, 4])
        writes[2]["overwritten"] = 0
        self.assertRaises(ValueError, match, writes, reads)

    def test_input_run(self):
        # The command-only acknowledgement is overwritten by step 1.
        # The reader receives its effects along with step 1, then repeats.
        with tempfile.TemporaryDirectory(dir=Path(__file__).parent) as tmp:
            base = Path(tmp)
            ref = base / "ref"
            ref.mkdir()
            (ref / "markers.csv").write_text("start_s,state\n0,aa\n0.01,bb\n")
            (ref / "check.csv").write_text("steps,sim_s,stop,hits,event_id,event_s\n1,0.01,1,5,1,0.009\n2,0.02,0,5,1,0.009\n")
            (ref / "events.csv").write_text("steps,id,time\n1,1,0.009\n")
            (base / "digest").write_text("bb\n")
            (base / "inputs.csv").write_text("slot,sent,returned,dispatch\n-1,0,5,8\n0,5000000,5000001,6000000\n")
            (base / "events.csv").write_text("slot,id,time\n1,1,0.009\n")
            (base / "writes.csv").write_text(
                "gen,steps,sim_s,hits,due,start,finish,publish,exchange,published,stop,epoch,old_tick,tick,overwritten,commands\n"
                "1,0,0,0,0,0,0,11,12,13,0,10,1,1,0,1\n"
                "2,0,0,0,16666677,0,0,6000010,6000020,6000030,0,10,1,1,0,2\n"
                "3,1,0.01,5,16666677,17000000,18000000,18000001,18000002,18000003,1,10,1,2,1,2\n"
                "4,2,0.02,5,33333343,39000000,40000000,40000001,40000002,40000003,0,10,2,3,0,2\n")
            (base / "reads.csv").write_text(
                "slot,due,begin,consumed,finish,hit,steps,service,sim_s,hits,last_id\n"
                "0,4166667,4200000,4200001,4200002,1,0,0,0,0,0\n"
                "1,20833334,21000000,21000001,21000002,1,1,900000,0.01,5,1\n"
                "2,37500000,38000000,38000001,38000002,0,1,900000,0.01,5,1\n"
                "3,54166667,55000000,55000001,55000002,1,2,1800000,0.02,5,1\n")
            out = base / "result"
            result = reduce(base, ref, out, "500", "input", 1)
            self.assertEqual([result[k] for k in ("repeats", "command_only", "overwrites", "tail")], [1]*4)
            self.assertEqual(result["queue_p100"], 1000000)
            self.assertEqual(result["ack_p100"], 16000001)
            self.assertEqual(result["event_age_p100"], 3000001)
            self.assertEqual([r["gen"] for r in table(out / "inputs.csv")], [1, 2])
            self.assertEqual([r["ack_gen"] for r in table(out / "inputs.csv")], [1, 3])
            (base / "digest").write_text("aa\n")
            self.assertRaises(ValueError, reduce, base, ref, out, "500", "input", 1)

    def test_deadlines_and_gap(self):
        first = dict(gen=1, steps=0, old_tick=1, tick=1, epoch=10, sim_s=0, hits=0, stop=0,
                     due=0, start=0, finish=0, publish=11, exchange=12, published=13, commands=1)
        late = dict(first, gen=2, steps=1, sim_s=0.010, due=10+offset(1), start=20_000_000,
                    finish=38_000_000, publish=38_000_100, exchange=39_999_990,
                    published=40_000_000, epoch=40_000_000, stop=1)
        command = dict(late, gen=3, due=40_000_000+offset(1), start=0, finish=0, stop=0,
                       publish=42_000_000, exchange=43_000_000, published=43_000_100, commands=2)
        final = dict(command, gen=4, tick=2, steps=2, sim_s=0.010+1/60, start=57_000_000,
                     finish=62_000_000, publish=62_000_000, exchange=62_999_990, published=63_000_000)
        inputs = [dict(sent=0, dispatch=7), dict(sent=41_000_000, dispatch=41_999_990)]
        writes = [first, late, command, final]
        spans = deadlines(writes, inputs, [first, late, final])
        self.assertEqual([w["reset"] for w in writes], ["none", "stop", "none", "none"])
        self.assertEqual(final["shift"], 40_000_000 + offset(2) - 10 - offset(3))
        self.assertAlmostEqual(final["sim_loss"], 6666667, delta=1)
        parts = breakdown(spans, 34_000_000, 65_000_000, 63_000_000)
        self.assertEqual(parts["reader"], 2_000_000)
        self.assertEqual(parts["tick"], 9_000_000)
        self.assertEqual(parts["reset_wait"], offset(1) - 1_000_100)
        self.assertEqual(sum(parts.values()), 31_000_000)
        final["due"] += 1
        self.assertRaises(ValueError, deadlines, writes, inputs, [first, late, final])


if __name__ == "__main__":
    unittest.main()

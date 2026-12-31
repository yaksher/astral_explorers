"""Host gate tests use supplied strings only. No process or timing calls."""
import unittest
from host import screen
from screening import quiet

NORMAL = """Now drawing from 'AC Power'
 powermode            0
Note: No thermal warning level has been recorded
Note: No performance warning level has been recorded
"""
SAMPLES = "10% idle\n85% idle\n91% idle\n90.0% idle\n85.1% idle\n"
FREE = 2 * 1024**3


class HostScreen(unittest.TestCase):
    def test_uses_four_intervals_after_startup(self):
        self.assertEqual(screen(NORMAL + SAMPLES, FREE, []), ([85., 91., 90., 85.1], []))
        for samples in [SAMPLES[:-11], SAMPLES + "92% idle", SAMPLES.replace("91%", "84.99%")]:
            self.assertIn("idle", screen(NORMAL + samples, FREE, [])[1])

    def test_machine_state(self):
        for field, invalid, reason in [("AC Power", "Battery Power", "power"),
                                      ("mode            0", "mode 1", "power"),
                                      ("No thermal", "Elevated", "thermal"),
                                      ("No performance", "Elevated", "thermal")]:
            self.assertIn(reason, screen(NORMAL.replace(field, invalid) + SAMPLES, FREE, [])[1])
        self.assertIn("space", screen(NORMAL + SAMPLES, 1024**3, [])[1])

    def test_competitors(self):
        for rows in [[(0., "rustc")], [(10., "cargo")], [(99., "heavy")],
                     [(8., "mds_stores"), (3., "mdworker_shared")]]:
            self.assertTrue(screen(NORMAL + SAMPLES, FREE, rows)[1])
        self.assertFalse(screen(NORMAL + SAMPLES, FREE, [(0., "cargo"), (2., "mds_stores")])[1])

    def test_interrupted_quiet_period(self):
        events = ["[]", "[]", "['lock']", "[]", "[]", "[]"]
        lines = [f"2026-12-31T20:00:{3*i:02}+00:00 {issue} index_cpu 0.0"
                 for i, issue in enumerate(events)]
        self.assertEqual(quiet(lines), 6)


if __name__ == "__main__":
    unittest.main()

from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from checkpoint_images import CASES, case_settings, compare, recording_ticks


class Checkpoints(unittest.TestCase):
    def test_current_ticks(self):
        self.assertEqual(len(CASES), 14)
        for name in CASES:
            tape, tick, _ = case_settings(name)
            self.assertIn(tick, range(recording_ticks(tape) + 1))
        tape, last, _ = case_settings("lune-end")
        self.assertEqual(last, recording_ticks(tape))
        self.assertEqual(case_settings("lune-before-end")[1], last - 1)
        for event, tick in [("stage1", 9112), ("stage2", 45299), ("stage3", 62519),
                            ("map", 64692), ("descent", 86974), ("end", 126947)]:
            self.assertEqual(case_settings("lune-" + event)[1], tick)

    def test_changed_and_missing_file(self):
        with TemporaryDirectory() as d:
            a, b = Path(d) / "original.kfr", Path(d) / "restored.kfr"
            a.write_bytes(b"abc")
            with self.assertRaisesRegex(ValueError, "test-case: missing output restored.kfr"):
                compare("test-case", a, b)
            b.write_bytes(b"abc")
            compare("test-case", a, b)
            b.write_bytes(b"abd")
            with self.assertRaisesRegex(ValueError, "test-case: original.kfr differs from restored.kfr"):
                compare("test-case", a, b)


if __name__ == "__main__":
    unittest.main()

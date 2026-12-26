"""Exercise the phase and completeness checks on the archived T09 data."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from reload_memory import read


class ReloadTrials(unittest.TestCase):
    def test_release_and_rebuild(self):
        for name in ("unique", "two"):
            with self.subTest(name=name):
                rows = read(Path(__file__).with_name(f"reload-memory-{name}.csv"))
                self.assertIn(("edit", 100), rows)
                self.assertIn(("released", 100), rows)
                self.assertIn(("rebuilt", 0), rows)
                self.assertIn(("idle", 0), rows)

    def test_library_control(self):
        rows = read(Path(__file__).with_name("reload-memory-libraries.csv"))
        self.assertIn(("library", 100), rows)
        self.assertIn(("revisit", 100), rows)

    def test_missing_reordered_and_invalid_samples(self):
        rows = Path(__file__).with_name("reload-memory-unique.csv").read_text().splitlines()
        with TemporaryDirectory() as root:
            path = Path(root) / "trial.csv"
            for damaged in (rows[:-1], rows + rows[-1:], rows[:5] + rows[6:],
                            rows[:5] + rows[5:7][::-1] + rows[7:],
                            [*rows[:-1], rows[-1].rsplit(",", 1)[0] + ",-1"]):
                path.write_text("\n".join(damaged))
                with self.assertRaises(ValueError):
                    read(path)


if __name__ == "__main__":
    unittest.main()

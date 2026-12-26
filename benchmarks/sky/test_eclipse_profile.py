"""Exercise the eclipse collector off the GPU with small fake readbacks."""
import csv
import gzip
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import eclipse_profile as probe


class EclipseProfile(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        self.output = self.folder / "run.csv.gz"
        for case in probe.CASES:
            (self.folder / f"{case}.png").write_text(case)

    @staticmethod
    def draw(cmd, **kwargs):
        binary, _, frame, png = cmd
        case = frame.stem
        png.write_text(case if binary == "new" else case.removesuffix("-clear") + "-clear")
        patches = 3 if binary == "wrong-mesh" else 2
        count = int(kwargs["env"]["ASTRAL_EXPLORERS_PROFILE"])
        data = "frame,in_flight,patches,callback_ms,submit_ms,gpu_ms,end_to_end_ms\n"
        return subprocess.CompletedProcess(cmd, 0, data + "".join(
            f"{i},1,{patches},1,1,1,3\n" for i in range(count)))

    def collect(self, before="old", after="new"):
        with patch.object(probe, "FRAMES", 2), patch("builtins.print"), \
                patch.object(subprocess, "run", self.draw):
            probe.collect(before, after, self.folder, self.output)

    def test_balanced_pairs_and_no_overwrite(self):
        self.collect()
        with gzip.open(self.output, "rt") as src:
            rows = list(csv.DictReader(src))
        self.assertEqual(len(rows), 4 * 30 * 2 * 2)
        for case in probe.CASES:
            first = [int(row["build"]) for row in rows if row["scene"] == case][::4]
            self.assertEqual(sorted(first), [0] * 15 + [1] * 15)
        with self.assertRaises(FileExistsError):
            self.collect()

    def test_no_partial_archive_after_wrong_image_or_mesh(self):
        for before, after in (("old", "old"), ("wrong-mesh", "new")):
            with self.assertRaisesRegex(ValueError, "image differs|patch counts"):
                self.collect(before, after)
            self.assertFalse(self.output.exists())

    def test_a_clear_reference_cannot_stand_in_for_a_shadow(self):
        (self.folder / "solar.png").write_text("solar-clear")
        with self.assertRaisesRegex(ValueError, "missing shadow"):
            self.collect()
        self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()

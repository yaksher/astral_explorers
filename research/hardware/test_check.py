"""Offline checks for the dispatch brief and synthetic packet format."""
import copy
import json
from pathlib import Path
import re
import tempfile
import tomllib
import unittest

import check


class Handoff(unittest.TestCase):
    def setUp(self):
        guide = (check.ROOT / "records.md").read_text()
        self.example = json.loads(guide.split("```json\n")[1].split("```")[0])[0]
        self.csv = guide.split("```csv\n")[1].split("```")[0]

    def test_coverage(self):
        brief = (check.ROOT / "README.md").read_text()
        stock = tomllib.loads((check.ROOT.parents[1] / "content/parts.toml").read_text())["parts"]
        packets = re.split(r"^### R\d$", brief, flags=re.M)[1:]
        self.assertEqual(len(packets), 6)
        for part in stock:
            name = part["name"]
            self.assertEqual(sum(f"`{name}`" in packet for packet in packets), 1, name)

    def test_example_and_bad_records(self):
        check.validate(self.example, "R1")
        for field, value in (("id", "R3-other"), ("dry_kg", -2), ("width_m", True),
                             ("pressure", self.example["pressure"][::-1]),
                             ("height_m", float("inf")), ("evidence", []),
                             ("references", self.example["references"][:1])):
            with self.subTest(field=field), self.assertRaises(ValueError):
                check.validate({**self.example, field: value}, "R1")
        broken = copy.deepcopy(self.example)
        broken["evidence"][0]["refs"] = ["missing"]
        with self.assertRaisesRegex(ValueError, "unresolved"):
            check.validate(broken, "R1")

    def test_review_ring_and_storage(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "checks").mkdir()
            for n in range(1, 7):
                packet = f"R{n}"
                folder = root / packet
                folder.mkdir()
                (folder / "report.md").write_text("Synthetic")
                record = dict(self.example, id=packet + "-sample")
                (folder / "parts.json").write_text(json.dumps([record]))
                if n == 3:
                    (folder / "storage.csv").write_text(
                        self.csv + "x,sample,fuel,liquid,300,100000,1000,unknown,,,,LF,ref,fixture\n")
                self.assertEqual(check.check(packet, False, root), 1)
                with self.assertRaises(FileNotFoundError):
                    check.check(packet, True, root)
                (root / "checks" / f"{packet}-by-R{1+n%6}.md").write_text("Checked")
                self.assertEqual(check.check(packet, True, root), 1)
                (folder / "parts.json").write_text(json.dumps([record, record]))
                with self.assertRaisesRegex(ValueError, "duplicate"):
                    check.check(packet, False, root)


if __name__ == "__main__":
    unittest.main()

from pathlib import Path
from tempfile import TemporaryDirectory
import tomllib
import unittest

from engine_fixture import check_report, main


STACK = "KspArc_2419"
SURFACE = "KspRadialArc_29752"
STACK_ROW = f"{STACK} at 0.5 atm | 275.000 s, 55.000 kN, 20.394 kg/s"
SURFACE_ROW = f"{SURFACE} at 0.5 atm | 275.000 s, 55.000 kN, 20.394 kg/s"
STOCK_ROW = "F1 at 0.5 atm | 284.735 s, 7281.189 kN, 2607.597 kg/s"


class EngineFixture(unittest.TestCase):
    def test_fresh_catalogue_ratings_and_mounts(self):
        with TemporaryDirectory() as temp:
            folder = Path(temp) / "imports"
            main(folder)
            self.assertEqual({path.name for path in folder.iterdir()}, {"parts.toml", "unused.aem"})
            with (folder / "parts.toml").open("rb") as catalogue:
                parts = tomllib.load(catalogue)["parts"]
            self.assertEqual(len(parts), 2)
            self.assertEqual({part["name"] for part in parts}, {STACK, SURFACE})
            self.assertEqual((folder / "unused.aem").read_bytes(), b"")

        for part in parts:
            with self.subTest(name=part["name"]):
                if part["name"] == STACK:
                    self.assertEqual(part["kind"], "Liquid engine / stack")
                    self.assertEqual(part["profile"]["shape"], "engine")
                    self.assertNotIn("mount_depth", part)
                else:
                    self.assertEqual(part["kind"], "Radial engine / surface")
                    self.assertEqual(part["profile"]["shape"], "booster")
                    self.assertEqual(part["mount_depth"], 1)

                self.assertEqual(part["model"], "unused.aem")
                self.assertEqual(part["thrust"], 60_000)
                self.assertEqual(part["isp"], 300)
                curve = part["isp_curve"]
                self.assertEqual(curve, [[0, 300, 0, -20], [1, 240, -60, -40], [3, 20, -10, 0]])
                _, isp_vacuum, _, slope_out = curve[0]
                _, isp_sea_level, slope_in, _ = curve[1]
                # At the midpoint of a one-atmosphere Hermite interval, the
                # value is the mean plus one eighth of the slope difference.
                isp_half_atm = (isp_vacuum + isp_sea_level) / 2 + (slope_out - slope_in) / 8
                self.assertEqual(isp_half_atm, 275)
                self.assertAlmostEqual(part["thrust"] * isp_half_atm / part["isp"], 55_000)

    def test_existing_output_is_preserved(self):
        with TemporaryDirectory() as temp:
            folder = Path(temp) / "imports"
            folder.mkdir()
            existing = {"parts.toml": b"existing catalogue", "unused.aem": b"existing model"}
            for name, content in existing.items():
                (folder / name).write_bytes(content)
            with self.assertRaises(FileExistsError):
                main(folder)
            self.assertEqual({path.name: path.read_bytes() for path in folder.iterdir()}, existing)

    def test_comparison_report_accepts_both_imports_with_stock_output(self):
        check_report(["running 1 test", STOCK_ROW, STACK_ROW, SURFACE_ROW, "test result: ok."])

    def test_comparison_report_rejects_missing_duplicate_or_wrong_imports(self):
        for rows, missing_or_wrong in [
            ([STOCK_ROW], STACK),
            ([STOCK_ROW, STACK_ROW], SURFACE),
            ([STACK_ROW, STACK_ROW, SURFACE_ROW], STACK),
            ([STACK_ROW, SURFACE_ROW.replace("275.000 s", "270.000 s")], SURFACE),
            ([STACK_ROW.replace("55.000 kN", "60.000 kN"), SURFACE_ROW], STACK),
            ([STACK_ROW, SURFACE_ROW.replace("20.394 kg/s", "22.000 kg/s")], SURFACE),
        ]:
            with self.subTest(rows=rows), self.assertRaisesRegex(ValueError, missing_or_wrong):
                check_report(rows)


if __name__ == "__main__":
    unittest.main()

"""Recheck both archives offline. No release binary or timing run needed."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from reduce import metrics, reduce
from run import ARMS, HERE, SMALL, CASES, nonclock, read, schedule


def read_identities(folder):
    return [r.split(",") for r in (folder / "identity.csv").read_text().splitlines()]


class SpinStudy(unittest.TestCase):
    def test_schedule(self):
        for n in (12, 60):
            order = list(schedule(n))
            self.assertEqual(len(order), (n + 1) * 8)
            for case in (*CASES, "small"):
                first = []
                for block in range(n):
                    pair = [a for b, c, a in order if c == case and b == block]
                    self.assertEqual(sorted(pair), sorted(ARMS))
                    first.append(pair[0])
                self.assertEqual(first.count("trial"), n // 2)

    def test_thresholds_and_rank(self):
        result = metrics("ground-clear", [16.67, 33.33, 33.34])
        self.assertEqual((result["worst"], result["over16"], result["over33"]), (2, 2, 1))
        self.assertEqual(result["p95"], result["peak"])
        self.assertEqual(metrics("fly", range(1, 1201))["p99"], 1188)
        with self.assertRaises(ValueError):
            metrics("ground-clear", [float("nan")])

    def test_comparison_ignores_only_clock_and_separately_checked_state(self):
        original = {"step_ns": "44", "time_s": "0.012", "hits": "2", "edits": "3",
                    "trials": "7", "debris": "3", "state": "ab", "limited": "false"}
        expected = nonclock([original])
        for key in original:
            equals = expected == nonclock([dict(original, **{key: "changed"})])
            self.assertEqual(equals, key in ("state", "step_ns"))

    def test_motion_and_terrain_controls(self):
        checks = HERE / "checks"
        with_wall = checks / "bed"
        for folder in (checks, with_wall):
            sums = (folder / "shadow-sums.txt").read_text().splitlines()
            for a, b in zip(sums[::2], sums[1::2], strict=True):
                self.assertEqual(a, b.replace("stock-", "shadow-"))
        self.assertEqual(len((with_wall / "stock-1.walls").read_text().splitlines()), 5)

        def snapshots(folder):
            return {row.split()[1]: row.split()[0]
                    for row in (folder / "states.sha").read_text().splitlines()}

        a, b = snapshots(checks), snapshots(with_wall)
        self.assertEqual(len(a), 147)
        self.assertEqual(a.keys(), b.keys())
        self.assertEqual({p for p in a if a[p] != b[p]},
                         {f"ground-normal-{i:03}.bin" for i in (1, 2, 3)})
        for workers in (1, 4):
            rows = read(checks / f"shadow-{workers}.counts")
            self.assertEqual(sum(int(r["safe"]) for r in rows), 49449)
            self.assertEqual(sum(int(r["empty_ok"]) for r in rows), 49453)
            self.assertTrue(all(r["case"] in ("ground-oblique", "ground-ridge") or
                                r["safe"] == r["empty_ok"] == "0" for r in rows))
        orbit = read(checks / "orbit.csv")
        self.assertEqual(len(orbit), 8)
        for row in orbit:
            visits = 600 if row["case"] == "orbit" else 0
            self.assertEqual(int(row["distant"]), visits)
            self.assertEqual(int(row["level_reads"]), visits if row["source"] == "original" else 0)

    def test_followup(self):
        checks = HERE / "checks"
        identities = read_identities(HERE / "final")
        after = [r.split(",") for r in (checks / "range-identity.csv").read_text().splitlines()]
        for a, b in zip(identities, after, strict=True):
            self.assertEqual(a[:2], b[:2])
            self.assertEqual(a[3], b[3])
            self.assertEqual(a[2] == b[2], a[1] == "base")
        rows = read(checks / "release.csv")
        self.assertEqual(len(rows), 14)
        for terrain in ("stock", "bed"):
            folder = checks if terrain == "stock" else checks / "bed"
            expected = {line.split()[1]: line.split()[0]
                        for line in (folder / "shadow-sums.txt").read_text().splitlines()}
            for variant in ("guarded", "range"):
                group = [r for r in rows if r["terrain"] == terrain and r["arm"] == variant]
                workers = [1, 4] if terrain == "stock" and variant == "guarded" else [1, 2, 4, 5]
                self.assertEqual([int(r["workers"]) for r in group], workers)
                for r in group:
                    key = "stock-1.poses" if r["workers"] == "1" else "stock-4.poses"
                    self.assertEqual(r["pose_sha256"], expected[key])
                    self.assertEqual((int(r["small_rows"]), int(r["restore_rows"])), (71, 147))
                    self.assertEqual((int(r["safe"]), int(r["empty_ok"])), (49449, 49453))
                    self.assertEqual((int(r["poses"]), int(r["walls"])),
                                     (71963, 0) if terrain == "stock" else (71806, 5))
            self.assertEqual(len({r["control_sha256"] for r in rows if r["terrain"] == terrain}), 1)

    def test_checked_results(self):
        with TemporaryDirectory() as tmp:
            for study, n in (("pilot", 12), ("final", 60)):
                cohort = HERE / study
                out = Path(tmp) / study
                reduce(cohort / "raw.zip", n, out)
                with ZipFile(cohort / "raw.zip") as data:
                    self.assertEqual(data.read("identity.csv"), (cohort / "identity.csv").read_bytes())
                hashes = read_identities(cohort)
                self.assertEqual(len(hashes), 4)
                for start in (0, 2):
                    a, b = hashes[start:start + 2]
                    self.assertEqual(a[0], b[0])
                    self.assertNotEqual(a[2], b[2])
                    self.assertEqual(a[3], b[3])
                for p in out.iterdir():
                    saved = cohort / p.name
                    if p.name in ("blocks.csv", "positions.csv"):
                        continue  # Bulky derived tables. Keep the raw per-call series instead.
                    self.assertEqual(saved.read_bytes(), p.read_bytes(), p.name)
                deadlines = read(out / "deadlines.csv")
                pooled = read(out / "pooled.csv")
                ticks = read(out / "positions.csv")
                self.assertEqual(len(pooled), 2 * (len(CASES) + len(SMALL)))
                self.assertEqual(len(ticks), 2 * (181 * 2 + 1200 + 71))
                for row in pooled:
                    group = [r for r in ticks if (r["case"], r["arm"]) == (row["case"], row["arm"])]
                    for key in ("calls", "over16", "over33"):
                        self.assertEqual(int(row[key]), sum(int(r[key]) for r in group))
                        if key != "calls":
                            self.assertEqual(int(row[key]), sum(int(r[key]) for r in deadlines if r in group))


if __name__ == "__main__":
    unittest.main()

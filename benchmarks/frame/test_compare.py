"""Offline checks of the paired frame timing report."""
from contextlib import redirect_stdout
import csv
import gzip
import io
from pathlib import Path
import tempfile
import unittest

from compare import CPU, TIMES, VK_TIMES, report


FIELDS = ["scene", "pair", "first", "build", "frame", *TIMES, "patches"]
VK_FIELDS = ["scene", "pair", "first", "build", "frame", *VK_TIMES, "msaa"]


def pair_rows(pair=0, first=1, scene="flight", frames=2):
    return [
        dict(scene=scene, pair=pair, first=first, build=build, frame=frame,
             callback_ms=10 - build, submit_ms=2, gpu_ms=0,
             end_to_end_ms=20 - 2 * build, patches=frame)
        for build in (first, 1 - first)
        for frame in range(frames)
    ]


def vk_rows():
    return [dict(scene="input.kfr", pair=0, first=1, build=build, frame=frame,
                 replay_submit_ms=1, fence_wait_ms=2, readback_total_ms=4, msaa=4)
            for build in (1, 0) for frame in range(2)]


class ReportTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.series = Path(directory.name) / "frames.csv.gz"

    def write(self, rows=(), fields=FIELDS):
        with gzip.open(self.series, "wt", newline="") as stream:
            if fields:
                writer = csv.DictWriter(stream, fields, extrasaction="ignore")
                writer.writeheader()
                writer.writerows(rows)

    def reject(self, rows, message, fields=FIELDS):
        self.write(rows, fields)
        output = io.StringIO()
        with redirect_stdout(output), self.assertRaisesRegex(ValueError, message):
            report(self.series)
        self.assertEqual(output.getvalue(), "")

    def test_valid_report(self):
        rows = pair_rows(pair=1, first=0) + pair_rows()
        for row in rows:
            row.update(callback_cpu_ms=7, submit_cpu_ms=1)
            if row["frame"] == 0:
                row.update(callback_ms=0, end_to_end_ms=0)
        self.write(rows, FIELDS + CPU)
        output = io.StringIO()
        with redirect_stdout(output):
            report(self.series)
        lines = output.getvalue().splitlines()
        self.assertEqual(lines[0], "flight 2 pairs of 2 frames per build")
        self.assertIn("callback_ms 0 p50/p95/p99/max 0.000 10.000 10.000 10.000", lines)
        self.assertIn("callback_ms 1 p50/p95/p99/max 0.000 9.000 9.000 9.000", lines)
        self.assertIn("  median paired p95 change -10.00%  95% CI [-10.00, -10.00]%", lines)
        self.assertIn("callback_cpu_ms 0 p50/p95/p99/max 7.000 7.000 7.000 7.000", lines)

    def test_invalid_values(self):
        for field, value, message in (
            ("build", -1, "invalid build -1"),
            ("build", 2, "invalid build 2"),
            ("first", -1, "invalid first build -1"),
            ("first", 2, "invalid first build 2"),
            ("first", 0, "first build changed"),
            ("pair", -1, "invalid pair number"),
            ("patches", -1, "negative patch count"),
            ("patches", 1, "patch counts differ"),
            ("callback_ms", "nan", "invalid frame time in callback_ms"),
            ("submit_ms", -1, "invalid frame time in submit_ms"),
            ("gpu_ms", "", "invalid frame time in gpu_ms"),
        ):
            with self.subTest(field=field, value=value):
                rows = pair_rows()
                rows[2][field] = value
                self.reject(rows, f"scene 'flight', pair .* frame 0: {message}")

    def test_invalid_order(self):
        rows = pair_rows()
        self.reject(rows[2:] + rows[:2], "expected build 1 first, got build 0")
        self.reject([rows[0], rows[2], rows[1], rows[3]], "build 1 resumed")
        self.reject(rows + pair_rows(pair=1) + rows, "repeated pair block")

    def test_missing_pair_or_frames(self):
        rows = pair_rows()
        self.reject(rows + pair_rows(pair=2), "scene 'flight': missing pair 1")
        self.reject(rows[:2], "got 0 for build 0 and 2 for build 1")
        self.reject(rows[:-1], "got 1 for build 0 and 2 for build 1")
        self.reject([rows[0], *rows[2:]], "missing matching frame for build 1")
        self.reject(rows[:2] + rows[3:], "expected frame 0 for build 0")
        self.reject(rows + [rows[-1]], "expected frame 2 for build 0")
        late_scene = pair_rows(scene="map")
        self.reject(rows + late_scene[:-1], "scene 'map', pair 0: expected 2 frames per build")

    def test_empty_or_invalid_columns(self):
        self.reject([], "empty frame timing data", fields=[])
        self.reject([], "empty frame timing data")
        self.reject(pair_rows(), "missing frame columns: patches", fields=FIELDS[:-1])
        self.reject(pair_rows(), "duplicate frame columns", fields=FIELDS + ["build"])
        self.reject(pair_rows(), "incomplete thread CPU columns", fields=FIELDS + CPU[:1])

    def test_blank_scene(self):
        for scene in ("", " \t"):
            with self.subTest(scene=scene):
                self.reject(pair_rows() + pair_rows(scene=scene), "blank scene")

    def test_zero_baseline_percentile_in_late_scene(self):
        for field in ("callback_ms", "end_to_end_ms"):
            with self.subTest(field=field):
                late_scene = pair_rows(scene="map", frames=20)
                for row in late_scene:
                    if row["build"] == 0 and row["frame"] < 19:
                        row[field] = 0
                self.reject(pair_rows() + late_scene, f"scene 'map', pair 0: zero baseline {field} p95")

    def test_vulkan_report_and_invalid_archives(self):
        self.write(vk_rows(), VK_FIELDS)
        output = io.StringIO()
        with redirect_stdout(output):
            report(self.series)
        self.assertIn("input.kfr (Vulkan 4×)", output.getvalue())
        self.assertIn("replay_submit_ms 0", output.getvalue())
        for field, value, message in (
            ("msaa", 1, "inconsistent Vulkan MSAA"),
            ("msaa", 2, "invalid or inconsistent Vulkan MSAA"),
            ("readback_total_ms", 2, "intervals exceed total"),
            ("fence_wait_ms", "nan", "invalid frame time"),
        ):
            with self.subTest(field=field, value=value):
                rows = vk_rows()
                rows[2][field] = value
                self.reject(rows, message, VK_FIELDS)
        self.reject(vk_rows(), "missing frame columns", VK_FIELDS[:-1] + ["msaa_wrong"])
        self.reject(vk_rows(), "unexpected Vulkan columns", VK_FIELDS + ["extra"])
        self.reject(vk_rows(), "unexpected Vulkan columns", VK_FIELDS + CPU)


if __name__ == "__main__":
    unittest.main()

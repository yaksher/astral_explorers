import csv
import gzip
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import paired


def rows(cases=paired.EXPECTED, *, samples_per_series=None):
    yield list(paired.HEADER)
    for pair, first in enumerate((0, 1)):
        for build in (first, 1 - first):
            for case, metric in sorted(cases):
                long_series = ("rows", "check", "weld", "joint", "joint_cpu", "motor", "gear", "bus", "coast")
                n = samples_per_series or (401 if metric in long_series else 101)
                samples = " ".join(str(10 * i + build) for i in range(n, 0, -1))
                batch = "1" if metric == "gear" else "4"
                yield [str(pair), str(first), str(build), case, metric, "8", "cafebabef00dfeed", batch, samples]


class TimingSeries(unittest.TestCase):
    def test_identical_binaries_stop_before_capture(self):
        with tempfile.TemporaryDirectory() as temp:
            a, b, out = (Path(temp) / f for f in ("a", "b", "out"))
            a.write_bytes(b"baseline")
            b.write_bytes(a.read_bytes())
            with self.assertRaisesRegex(ValueError, "identical executables"):
                paired.collect(out, [a, b, a, b], 2)
            self.assertFalse(out.exists())

    def test_reversed_pairs_and_nearest_rank(self):
        a, b = paired.read_blocks(rows())
        self.assertEqual(a, b)
        self.assertEqual(a["lander", "pulse"], [[510, 960, 1000], [511, 961, 1001]])
        self.assertEqual(a["yard", "weld"], [[2010, 3810, 3970], [2011, 3811, 3971]])

    def test_cut_recording_has_its_own_complete_set_of_cases(self):
        data = list(rows(paired.CUTS))
        a, b = paired.read_blocks(iter(data))
        self.assertEqual(a, b)
        self.assertEqual(a["private", "craft_cut"], [[510, 960, 1000], [511, 961, 1001]])
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(iter(data[:-1]))
        data[-1][4] = "forecast"
        with self.assertRaisesRegex(ValueError, "invalid workload"):
            paired.read_blocks(iter(data), expected=paired.CUTS)

    def test_joints_require_all_four_valid_401_sample_workloads(self):
        data = list(rows(paired.JOINTS))
        a, b = paired.read_blocks(iter(data), expected=paired.JOINTS)
        self.assertEqual(a, b)
        self.assertEqual(set(a), paired.JOINTS)
        self.assertEqual(len(a), 4)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(iter(data[:-1]), expected=paired.JOINTS)
        with self.assertRaisesRegex(ValueError, "invalid timing series"):
            paired.read_blocks(rows(paired.JOINTS, samples_per_series=101), expected=paired.JOINTS)
        for field, value, error in ((3, "unknown", "invalid workload"),
                                    (4, "weld", "invalid workload"),
                                    (6, "bad", "invalid output hash"),
                                    (7, "0", "invalid timing series")):
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, error):
                broken = data[:-1] + [data[-1].copy()]
                broken[-1][field] = value
                paired.read_blocks(iter(broken), expected=paired.JOINTS)

    def test_motors_require_six_401_sample_workloads(self):
        data = list(rows(paired.MOTORS))
        a, b = paired.read_blocks(iter(data), expected=paired.MOTORS)
        self.assertEqual(a, b)
        self.assertEqual(len(a), 6)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(iter(data[:-1]), expected=paired.MOTORS)
        with self.assertRaisesRegex(ValueError, "invalid timing series"):
            paired.read_blocks(rows(paired.MOTORS, samples_per_series=101), expected=paired.MOTORS)
        with self.assertRaisesRegex(ValueError, "invalid workload"):
            paired.read_blocks(rows(paired.JOINTS), expected=paired.MOTORS)

    def test_gear_requires_five_401_sample_workloads_and_unit_batch(self):
        cases = {(case, "gear") for case in ("extend", "retract", "clear", "long", "wheels")}
        data = list(rows(cases))
        a, b = paired.read_blocks(iter(data), expected=paired.GEAR)
        self.assertEqual(a, b)
        self.assertEqual(set(a), cases)
        self.assertEqual(paired.read_blocks(iter(data)), [a, b])
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(iter(data[:-1]), expected=paired.GEAR)
        with self.assertRaisesRegex(ValueError, "invalid timing series"):
            paired.read_blocks(rows(cases, samples_per_series=101), expected=paired.GEAR)
        for row in data[1:]:
            row[7] = "2"
        with self.assertRaisesRegex(ValueError, "invalid gear batch"):
            paired.read_blocks(iter(data), expected=paired.GEAR)

    def test_joint_scale_requires_all_ten_401_sample_workloads(self):
        data = list(rows(paired.JOINT_SCALE))
        a, b = paired.read_blocks(iter(data), expected=paired.JOINT_SCALE)
        self.assertEqual(a, b)
        self.assertEqual(len(a), 20)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(rows(paired.SCALED), expected=paired.JOINT_SCALE)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(rows(paired.JOINTS), expected=paired.JOINT_SCALE)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(iter(data[:-1]), expected=paired.JOINT_SCALE)
        with self.assertRaisesRegex(ValueError, "invalid timing series"):
            paired.read_blocks(rows(paired.JOINT_SCALE, samples_per_series=101), expected=paired.JOINT_SCALE)
        with self.assertRaisesRegex(ValueError, "invalid workload"):
            paired.read_blocks(iter(data), expected=paired.JOINTS)
        for row in data[1:]:
            if row[3:5] == ["elbow_1", "joint_cpu"]:
                row[6] = "baddcafef00dfeed"
        with self.assertRaisesRegex(ValueError, "two clocks"):
            paired.read_blocks(iter(data), expected=paired.JOINT_SCALE)

    def test_collect_joints_runs_both_programs_with_requested_mode(self):
        for suite, mode, flag in ((paired.JOINTS, "joints", "--joints"),
                                  (paired.JOINT_SCALE, "joint-scale", "--joint-scale")):
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as temp:
                a, b, out = (Path(temp) / name for name in ("a", "b", "out"))
                a.write_bytes(b"baseline")
                b.write_bytes(b"candidate")
                fixture = list(rows(suite))[1:1 + len(suite)]
                stderr = "\n".join(",".join(["timing", *row[3:]]) for row in fixture)
                with patch.object(paired.subprocess, "run", return_value=subprocess.CompletedProcess(
                        args=[], returncode=0, stdout="", stderr=stderr)) as run, patch("builtins.print"):
                    paired.collect(out, [a, b], 2, suite=mode)
                commands = [tuple(call.args[0]) for call in run.call_args_list]
                self.assertEqual(len(commands), 4)
                self.assertEqual(set(commands[:2]), {(a.resolve(), flag), (b.resolve(), flag)})
                self.assertEqual(set(commands[2:]), set(commands[:2]))
                with gzip.open(out, "rt", newline="") as stream:
                    self.assertEqual(len(paired.read_blocks(csv.reader(stream), expected=suite)), 2)

    def test_pressure_archive_accepts_shared_or_pressure_only_first_workload(self):
        self.assertEqual(len(paired.PRESSURE), 36)
        for key in (("isolated", "craft_cut"), ("lander", "forecast"), ("linked", "pressure")):
            with self.subTest(key=key):
                data = list(rows(paired.PRESSURE))
                index = next(i for i, row in enumerate(data) if tuple(row[3:5]) == key)
                data.insert(1, data.pop(index))
                a, b = paired.read_blocks(iter(data))
                self.assertEqual(a, b)
                self.assertEqual(a["restored", "pressure"], [[510, 960, 1000], [511, 961, 1001]])

    def test_pressure_requires_exact_workloads(self):
        remaining = paired.PRESSURE - {("linked", "pressure")}
        extra = {("earth", "coast")}
        for cases in (remaining, paired.PRESSURE | extra, remaining | extra):
            with self.subTest(cases=cases), self.assertRaisesRegex(ValueError, "incomplete"):
                paired.read_blocks(rows(cases))
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(rows(paired.CUTS), expected=paired.PRESSURE)

    def test_offline_report_detects_a_missing_suite_or_final_pair(self):
        # A pressure run reduced to just its cut rows is a valid legacy
        # cut archive. Pin both dimensions when checking published data.
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "run.csv.gz"
            with gzip.open(path, "wt", newline="") as stream:
                csv.writer(stream).writerows(rows(paired.CUTS))
            for suite, pairs, message in [("pressure", "2", "incomplete pair"),
                                          ("exposure", "2", "invalid workload"),
                                          ("water", "2", "invalid workload"),
                                          ("cuts", "3", "expected 3 pairs, found 2")]:
                result = subprocess.run(
                    [sys.executable, "-B", paired.__file__, path, "--suite", suite, "--pairs", pairs],
                    capture_output=True, text=True,
                )
                self.assertEqual(result.returncode, 2)
                self.assertIn(message, result.stderr)
                self.assertEqual(result.stdout, "")

    def test_pressure_samples_and_fingerprints_are_checked(self):
        for field, value, error in ((6, "dabebabef00dfeed", "output or batch mismatch"),
                                    (8, "1 " * 401, "invalid timing series"),
                                    (8, "-1 " + "1 " * 100, "invalid timing series")):
            with self.subTest(field=field, error=error), self.assertRaisesRegex(ValueError, error):
                data = list(rows(paired.PRESSURE))
                pressure = next(row for row in data[1:] if row[:3] == ["1", "1", "0"] and row[4] == "pressure")
                pressure[field] = value
                paired.read_blocks(iter(data))

    def test_pressure_rejects_a_consistent_restore_error_in_both_builds(self):
        data = list(rows(paired.PRESSURE))
        for row in data[1:]:
            if row[3] == "restored":
                row[6] = "dabebabef00dfeed"
        with self.assertRaisesRegex(ValueError, "linked and restored"):
            paired.read_blocks(iter(data))

    def test_collect_runs_one_filtered_process_per_build_and_pair(self):
        for mode, test_filter in (("pressure", "craft::routing::performance::"),
                                  ("motors", "flight_motor_timing"),
                                  ("gear", "gear_drive_timing"),
                                  ("exposure", "flight_exposure_refresh_timing")):
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as temp:
                a, b, out = (Path(temp) / name for name in ("a", "b", "out"))
                a.write_bytes(b"baseline")
                b.write_bytes(b"candidate")
                suite = paired.SUITES[mode]
                fixture = list(rows(suite))[1:1 + len(suite)]
                stderr = "\n".join(",".join(["timing", *row[3:]]) for row in fixture)
                with patch.object(paired.subprocess, "run", return_value=subprocess.CompletedProcess(
                        args=[], returncode=0, stdout="", stderr=stderr)) as run, patch("builtins.print"):
                    paired.collect(out, [a, b], 2, suite=mode)
                commands = [call.args[0] for call in run.call_args_list]
                self.assertEqual(len(commands), 4)
                self.assertEqual({command[0] for command in commands[:2]}, {a.resolve(), b.resolve()})
                self.assertEqual({command[0] for command in commands[2:]}, {a.resolve(), b.resolve()})
                for command in commands:
                    self.assertEqual(command[1:], [test_filter, "--ignored", "--nocapture", "--test-threads=1"])
                with gzip.open(out, "rt", newline="") as stream:
                    self.assertEqual(len(paired.read_blocks(csv.reader(stream), expected=suite)), 2)

    def test_exposure_requires_complete_matching_101_sample_workloads(self):
        data = list(rows(paired.EXPOSURE))
        a, b = paired.read_blocks(iter(data))
        self.assertEqual(len(a), 19)
        self.assertEqual(a, b)
        self.assertEqual(a["columns", "dense"], [[510, 960, 1000], [511, 961, 1001]])
        self.assertEqual(a["arm", "drive"], a["kestrel", "launch"])
        self.assertEqual(len(paired.read_blocks(rows(paired.PRESCRIBED))[0]), 16)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(rows(paired.PRESCRIBED), expected=paired.EXPOSURE)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(iter(data[:-1]), expected=paired.EXPOSURE)
        for field, value, error in ((6, "dabebabef00dfeed", "output or batch mismatch"),
                                    (7, "5", "output or batch mismatch"),
                                    (8, "1 " * 401, "invalid timing series")):
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, error):
                broken = data[:-1] + [data[-1].copy()]
                broken[-1][field] = value
                paired.read_blocks(iter(broken), expected=paired.EXPOSURE)

    def test_output_and_work_must_match_across_blocks(self):
        for field, value in [(5, "7"), (6, "dabebabef00dfeed"), (7, "5")]:
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "mismatch"):
                data = list(rows())
                data[-1][field] = value
                paired.read_blocks(iter(data))

    def test_solar_recording_requires_both_bus_and_flight(self):
        data = list(rows(paired.SOLAR))
        a, b = paired.read_blocks(iter(data))
        self.assertEqual(a, b)
        self.assertEqual(a["earth", "coast"], [[2010, 3810, 3970], [2011, 3811, 3971]])
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(row for row in data if row[4] != "coast")

    def test_water_recording_requires_all_13_workloads_and_401_samples(self):
        data = list(rows(paired.WATER, samples_per_series=401))
        a, b = paired.read_blocks(iter(data))
        self.assertEqual(len(a), 13)
        self.assertEqual(a, b)
        self.assertEqual(a["landing", "mixed"], [[2010, 3810, 3970], [2011, 3811, 3971]])
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(iter(data[:-1]), expected=paired.WATER)
        with self.assertRaisesRegex(ValueError, "invalid timing series"):
            paired.read_blocks(rows(paired.WATER, samples_per_series=101), expected=paired.WATER)

    def test_collect_water_runs_standalone_programs_without_arguments(self):
        with tempfile.TemporaryDirectory() as temp:
            a, b, out = (Path(temp) / name for name in ("a", "b", "out"))
            a.write_bytes(b"baseline")
            b.write_bytes(b"candidate")
            fixture = list(rows(paired.WATER, samples_per_series=401))[1:1 + len(paired.WATER)]
            stderr = "\n".join(",".join(["timing", *row[3:]]) for row in fixture)
            with patch.object(paired.subprocess, "run", return_value=subprocess.CompletedProcess(
                    args=[], returncode=0, stdout="", stderr=stderr)) as run, patch("builtins.print"):
                paired.collect(out, [a, b], 2, suite="water")
            commands = [tuple(call.args[0]) for call in run.call_args_list]
            expected = {(a.resolve(),), (b.resolve(),)}
            self.assertEqual(len(commands), 4)
            self.assertEqual(set(commands[:2]), expected)
            self.assertEqual(set(commands[2:]), expected)
            with gzip.open(out, "rt", newline="") as stream:
                self.assertEqual(len(paired.read_blocks(csv.reader(stream), expected=paired.WATER)), 2)

    def test_missing_duplicate_or_unpaired(self):
        data = list(rows())
        for broken in (data[:1], data[:-1], data + data[-1:], data[:1] + data[2:]):
            with self.assertRaises(ValueError):
                paired.read_blocks(iter(broken))

    def test_bad_times_and_build_order(self):
        for field, value in [(1, "0"), (2, "1"), (8, "2 3"), (8, "-1 " * 401)]:
            with self.subTest(field=field), self.assertRaises(ValueError):
                data = list(rows())
                data[-1][field] = value
                paired.read_blocks(iter(data))


if __name__ == "__main__":
    unittest.main()

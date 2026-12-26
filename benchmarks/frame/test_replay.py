import contextlib
import csv
import gzip
import io
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import compare


class CompareTest(unittest.TestCase):
    def test_ambiguous_workloads_do_not_start_collection(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "a.kfr"
            source.write_bytes(b"record")
            for extra in (["--scene", "flight 45"], ["--replay", str(source)]):
                with self.subTest(extra=extra):
                    series = root / "out.csv.gz"
                    result = subprocess.run(
                        [sys.executable, "-B", "-O", compare.__file__, str(series),
                         "--compare", "before", "after", "--replay", str(source), *extra],
                        capture_output=True, check=False)
                    self.assertEqual(result.returncode, 2, result.stderr)
                    self.assertFalse(series.exists())

    def setup_run(self, root, replay=False):
        work = root / "work"
        work.mkdir()
        path = root / "input.kfr"
        path.write_bytes(b"record")
        args = SimpleNamespace(compare=[Path("before"), Path("after")],
                               scene=None if replay else ["flight 45"],
                               replay=[path] if replay else None,
                               pairs=1, seed=1, frames=2, cpu=True, vulkan_msaa=None,
                               series=root / "series.gz")
        return args, work

    def test_vulkan_collection(self):
        for msaa in (1, 4):
            with self.subTest(msaa=msaa), tempfile.TemporaryDirectory() as directory:
                args, work = self.setup_run(Path(directory), replay=True)
                args.cpu, args.vulkan_msaa = False, msaa
                calls = []

                def run(command, **kwargs):
                    env = kwargs["env"]
                    calls.append((command, dict(env)))
                    Path(command[3]).write_bytes(b"image")
                    count = args.frames + compare.WARMUP
                    log = (f"SDL GPU driver: vulkan\nVulkan MSAA: {msaa}\n"
                           f"{count} identical Vulkan replay frames\n" +
                           "".join(f"replay_ns,{i},1000000,2000000,4000000\n" for i in range(count)))
                    return subprocess.CompletedProcess(command, 0, stdout="", stderr=log)

                with patch.object(compare.subprocess, "run", side_effect=run):
                    with contextlib.redirect_stdout(io.StringIO()):
                        self.assertEqual(compare.collect(args, work), [])
                self.assertEqual(len(calls), 2)
                for command, env in calls:
                    self.assertEqual(command[1:3], ["--replay-frame", args.replay[0]])
                    self.assertEqual(env["ASTRAL_EXPLORERS_VULKAN_MSAA"], str(msaa))
                    self.assertEqual(env["ASTRAL_EXPLORERS_VERIFY_REPLAY"], "32")
                    self.assertEqual(env["ASTRAL_EXPLORERS_REPLAY_TIMINGS"], "1")
                    self.assertEqual(env["SDL_VIDEODRIVER"], "offscreen")
                    self.assertNotIn("ASTRAL_EXPLORERS_RECORD_FRAME", env)
                    self.assertNotIn("ASTRAL_EXPLORERS_PROFILE", env)
                with gzip.open(args.series, "rt") as stream:
                    rows = list(csv.DictReader(stream))
                self.assertEqual(len(rows), 4)
                self.assertEqual([r["frame"] for r in rows], ["0", "1", "0", "1"])
                self.assertEqual(rows[0]["replay_submit_ms"], "1.0")
                self.assertEqual(rows[0]["fence_wait_ms"], "2.0")
                self.assertEqual(rows[0]["readback_total_ms"], "4.0")
                self.assertEqual(rows[0]["msaa"], str(msaa))

    def test_vulkan_artifacts(self):
        for missing in (False, True):
            with self.subTest(missing=missing), tempfile.TemporaryDirectory() as directory:
                args, work = self.setup_run(Path(directory), replay=True)
                args.cpu, args.vulkan_msaa = False, 4

                def run(command, **kwargs):
                    if not missing:
                        Path(command[3]).write_bytes(str(command[0]).encode())
                    count = args.frames + compare.WARMUP
                    log = (f"SDL GPU driver: vulkan\nVulkan MSAA: 4\n"
                           f"{count} identical Vulkan replay frames\n" +
                           "".join(f"replay_ns,{i},1,2,4\n" for i in range(count)))
                    return subprocess.CompletedProcess(command, 0, stdout="", stderr=log)

                (work / "0.png").write_bytes(b"stale")
                with patch.object(compare.subprocess, "run", side_effect=run):
                    with contextlib.redirect_stdout(io.StringIO()):
                        if missing:
                            with self.assertRaisesRegex(ValueError, "missing or empty"):
                                compare.collect(args, work)
                        else:
                            evidence = compare.collect(args, work)
                            self.assertEqual(len(evidence), 1)
                            self.assertTrue((Path(evidence[0]) / "input.kfr").is_file())

    def test_vulkan_cli_rejects_incompatible_options(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "a.kfr"
            source.write_bytes(b"record")
            for options in (["--replay", str(source), "--cpu"], ["--scene", "flight"],
                            ["--replay", str(source), "--frames", "35971"]):
                result = subprocess.run(
                    [sys.executable, "-B", "-O", compare.__file__, str(root / "out.csv.gz"),
                     "--compare", "before", "after", "--vulkan-msaa", "4", *options],
                    capture_output=True, check=False)
                self.assertEqual(result.returncode, 2, result.stderr)
                self.assertFalse((root / "out.csv.gz").exists())

    def runner(self, calls, *, different_png=False, different_record=False,
               missing_png=False, duplicate=False):
        def run(command, **kwargs):
            env = dict(kwargs["env"])
            calls.append((list(command), env))
            build = str(command[0])
            if command[1] == "--capture":
                png = Path(command[2])
                record = Path(env["ASTRAL_EXPLORERS_RECORD_FRAME"])
                record.write_bytes(build.encode() if different_record else b"same record")
            else:
                self.assertEqual(command[1], "--replay-frame")
                self.assertNotIn("ASTRAL_EXPLORERS_RECORD_FRAME", env)
                png = Path(command[3])
            if not missing_png:
                png.write_bytes(build.encode() if different_png else b"same image")
            out = io.StringIO()
            writer = csv.writer(out, lineterminator="\n")
            writer.writerow(["frame", *compare.TIMES, "in_flight", "patches", *compare.CPU])
            for frame in range(2):
                writer.writerow([0 if duplicate else frame, 1, 1, 0, 2, 1, 5, 1, 1])
            return subprocess.CompletedProcess(command, 0, stdout=out.getvalue())
        return run

    def test_capture_and_replay_profiles(self):
        for replay in (False, True):
            with self.subTest(replay=replay), tempfile.TemporaryDirectory() as directory:
                args, work = self.setup_run(Path(directory), replay)
                calls = []
                with patch.object(compare.subprocess, "run", side_effect=self.runner(calls)):
                    with contextlib.redirect_stdout(io.StringIO()):
                        self.assertEqual(compare.collect(args, work), [])
                self.assertEqual(len(calls), 2)
                if replay:
                    for command, _ in calls:
                        self.assertEqual(command[1:3], ["--replay-frame", args.replay[0]])
                else:
                    self.assertTrue(all(command[1] == "--capture" for command, _ in calls))
                with gzip.open(args.series, "rt") as stream:
                    rows = list(csv.DictReader(stream))
                self.assertEqual({r["scene"] for r in rows},
                                 {"input.kfr" if replay else "flight 45"})
                report = io.StringIO()
                with contextlib.redirect_stdout(report):
                    compare.report(args.series)
                self.assertIn("zero baseline", report.getvalue())
                self.assertIn("median paired", report.getvalue())

    def test_mismatch_evidence(self):
        for replay, options in ((False, {"different_png": True}),
                                (True, {"different_png": True})):
            with self.subTest(replay=replay), tempfile.TemporaryDirectory() as directory:
                args, work = self.setup_run(Path(directory), replay)
                with patch.object(compare.subprocess, "run",
                                  side_effect=self.runner([], **options)):
                    with contextlib.redirect_stdout(io.StringIO()):
                        mismatches = compare.collect(args, work)
                self.assertEqual(len(mismatches), 1)
                evidence = Path(mismatches[0])
                self.assertTrue((evidence / "0.png").is_file())
                self.assertTrue((evidence / "1.png").is_file())
                if replay:
                    self.assertEqual((evidence / "input.kfr").read_bytes(), b"record")
                else:
                    self.assertEqual((evidence / "0.kfr").read_bytes(), b"same record")

    def test_capture_rejects_different_records(self):
        with tempfile.TemporaryDirectory() as directory:
            args, work = self.setup_run(Path(directory))
            with patch.object(compare.subprocess, "run",
                              side_effect=self.runner([], different_record=True)):
                with contextlib.redirect_stdout(io.StringIO()), self.assertRaisesRegex(
                        ValueError, "final render records differ"):
                    compare.collect(args, work)


    def timeline_runner(self, calls, fault=None):
        profile = self.runner([])

        def run(command, **kwargs):
            calls.append(list(command))
            result = profile(command, **kwargs)
            self.assertEqual(command[3:5], ["timeline", "benchmarks/mission/impact.kmr"])
            start = int(command[5])
            trace = Path(command[6])
            self.assertIn(command[7:], ([], ["--map"]))
            self.assertFalse(trace.exists())
            if fault == "missing" and len(calls) == 2:
                return result
            with trace.open("w", newline="") as stream:
                writer = csv.writer(stream)
                writer.writerow(("frame,tick,seconds,body,status,stages,thrust,parts,debris,revision,"
                                 "contacts,starts,step_ns,step_cpu_ns").split(","))
                for frame in range(-30, 2):
                    if fault == "row" and len(calls) == 2 and frame == -1:
                        continue
                    tick = max(0, start + frame + 1)
                    seconds, contacts = tick / 60, 0
                    if len(calls) == 2 and frame == 0:
                        seconds += fault == "clock"
                        contacts += fault == "contact"
                    writer.writerow([frame, tick, seconds, "Lune", "Flying", 1, "false",
                                     4, 0, 1, contacts, 0, 100 + len(calls), 80])
            return result
        return run

    def test_timeline_collection(self):
        for start, view in ((0, ""), (17, " --map"), (37, " --map")):
            with self.subTest(start=start), tempfile.TemporaryDirectory() as directory:
                args, work = self.setup_run(Path(directory))
                args.scene = [f"timeline benchmarks/mission/impact.kmr {start}{view}"]
                calls = []
                with patch.object(compare.subprocess, "run", side_effect=self.timeline_runner(calls)):
                    with contextlib.redirect_stdout(io.StringIO()):
                        self.assertEqual(compare.collect(args, work), [])
                self.assertEqual(len(calls), 2)
                self.assertNotEqual(calls[0][6], calls[1][6])
                self.assertTrue(all(c[7:] == view.split() for c in calls))

    def test_timeline_rejects_invalid_evidence(self):
        for fault in ("clock", "contact", "missing", "row"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as directory:
                args, work = self.setup_run(Path(directory))
                args.scene = ["timeline benchmarks/mission/impact.kmr 0"]
                if fault == "missing":
                    for build in (0, 1):
                        (work / f"{build}.csv").write_text("stale")
                with patch.object(compare.subprocess, "run",
                                  side_effect=self.timeline_runner([], fault)):
                    with contextlib.redirect_stdout(io.StringIO()), self.assertRaises(ValueError):
                        compare.collect(args, work)

    def test_timeline_clock_fields(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            trace = root / "trace.csv"
            command = ["before", "--capture", root / "0.png", "timeline",
                       "benchmarks/mission/impact.kmr", "0", trace]
            self.timeline_runner([])(command, env={"ASTRAL_EXPLORERS_RECORD_FRAME": str(root / "0.kfr")})
            with trace.open(newline="") as stream:
                rows = list(csv.reader(stream))
            # The initial held frames legitimately share tick and seconds zero.
            self.assertEqual(len(compare.timeline_clock(trace, 0, 2)), 32)
            invalid = [("seconds", value) for value in ("nan", "inf", "-inf", "-0.1", "0.001", "oops")]
            invalid += [("body", ""), ("status", ""), ("thrust", "yes")]
            invalid += [(field, "oops") for field in
                        ("stages", "parts", "debris", "revision", "contacts", "starts")]
            for field, value in invalid:
                with self.subTest(field=field, value=value):
                    changed = [row.copy() for row in rows]
                    # Frame 1 follows frame 0, whose seconds are 1/60.
                    changed[-1][rows[0].index(field)] = value
                    with trace.open("w", newline="") as stream:
                        csv.writer(stream).writerows(changed)
                    with self.assertRaises(ValueError):
                        compare.timeline_clock(trace, 0, 2)

    def test_reject_stale_png_and_duplicate_frames(self):
        for options in ({"missing_png": True}, {"duplicate": True}):
            with self.subTest(options=options), tempfile.TemporaryDirectory() as directory:
                args, work = self.setup_run(Path(directory))
                for build in (0, 1):
                    (work / f"{build}.png").write_bytes(b"stale image")
                with patch.object(compare.subprocess, "run",
                                  side_effect=self.runner([], **options)):
                    with contextlib.redirect_stdout(io.StringIO()), self.assertRaises(ValueError):
                        compare.collect(args, work)


if __name__ == "__main__":
    unittest.main()

"""Offline checks for the seam capture/replay harness."""
import argparse
from pathlib import Path
import subprocess
import tempfile
import tomllib
import unittest
from unittest.mock import patch

from art_seam import encode_seams
import test_visual_seam_route as seam


class SeamChecks(unittest.TestCase):
    def test_stock_toml_round_trip(self):
        art = Path(__file__).resolve().parents[1] / "content/art"
        files = sorted(art.rglob("seams.toml"))
        self.assertEqual(len(files), 29)
        for path in files:
            with self.subTest(path=path):
                data = path.read_bytes()
                self.assertEqual(encode_seams(tomllib.loads(data.decode())), data)

    def test_small_weights_empty_ends_and_invalid_fields(self):
        run = dict(first=0, count=1, weight=1e-12, normal="keep")
        source = dict(version=1, lower=dict(radius=0.125, runs=[run]),
                      upper=dict(radius=0.25, runs=[]))
        self.assertEqual(tomllib.loads(encode_seams(source).decode()), source)
        for bad in (dict(count=True), dict(weight=float("nan")),
                    dict(normal="invalid"), dict(extra=1)):
            source["lower"]["runs"] = [dict(run, **bad)]
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                encode_seams(source)

    def test_frame_count(self):
        for value in ("2", "5", "36000"):
            self.assertEqual(seam.frame_count(value), int(value))
        for value in ("1", "36001", "-2", "nan", "2.5"):
            with self.subTest(value=value), self.assertRaises(argparse.ArgumentTypeError):
                seam.frame_count(value)

    def test_both_native_replays(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            captures, stock = {}, {}
            for mode in ("off", "on"):
                kfr, png = out / f"{mode}.kfr", out / f"{mode}.png"
                kfr.write_bytes(mode.encode())
                png.write_bytes(b"image-" + mode.encode())
                captures[mode] = kfr, png
                stock[mode] = out / mode
            calls = []

            def run(command, **kwargs):
                calls.append((command, kwargs["env"]))
                source, target = map(Path, command[2:])
                target.write_bytes(b"image-" + source.read_bytes())
                return subprocess.CompletedProcess(command, 0, stdout=b"")

            env = {"ASTRAL_EXPLORERS_RECORD_FRAME": "old", "ASTRAL_EXPLORERS_VERIFY_CAPTURE": "3"}
            with patch.object(subprocess, "run", side_effect=run):
                seam.replay_chains("game", out, captures, stock, env, 17)
            self.assertEqual(len(calls), 2)
            for mode, (command, settings) in zip(("off", "on"), calls):
                self.assertEqual(command[1:3], ["--replay-frame", str(captures[mode][0])])
                self.assertEqual(settings["ASTRAL_STOCK_PARTS"], str(stock[mode]))
                self.assertEqual(settings["ASTRAL_EXPLORERS_VERIFY_REPLAY"], "17")
                self.assertNotIn("ASTRAL_EXPLORERS_RECORD_FRAME", settings)
                self.assertNotIn("ASTRAL_EXPLORERS_VERIFY_CAPTURE", settings)

    def test_replay_mismatch_and_stale_outputs_fail(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            captures, stock = {}, {}
            for mode in ("off", "on"):
                kfr, png = out / f"{mode}.kfr", out / f"{mode}.png"
                kfr.write_bytes(mode.encode())
                png.write_bytes(b"expected")
                captures[mode] = kfr, png
                stock[mode] = out / mode
                (out / f"chain-{mode}-replay.png").write_bytes(b"expected")

            def wrong(command, **kwargs):
                Path(command[3]).write_bytes(b"wrong")
                return subprocess.CompletedProcess(command, 0, stdout=b"")

            with patch.object(subprocess, "run", side_effect=wrong):
                with self.assertRaisesRegex(ValueError, "off native replay differs"):
                    seam.replay_chains("game", out, captures, stock, {}, 5)
            result = subprocess.CompletedProcess([], 0, stdout=b"")
            with patch.object(subprocess, "run", return_value=result):
                with self.assertRaisesRegex(RuntimeError, "missing or empty"):
                    seam.replay_chains("game", out, {"on": captures["on"]}, stock, {}, 5)

    def test_validation_failure_with_zero_exit(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            for message in (b"Validation Error", b"Assertion failure", b"[mvk-error]"):
                result = subprocess.CompletedProcess([], 0, stdout=message)
                with self.subTest(message=message), patch.object(subprocess, "run", return_value=result):
                    with self.assertRaisesRegex(RuntimeError, "native capture failed"):
                        seam.run(["game"], {}, out / "capture.log", [out / "capture.png"])


if __name__ == "__main__":
    unittest.main()

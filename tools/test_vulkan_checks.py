"""Mock Vulkan evidence checks without a GPU or game build."""
from contextlib import redirect_stdout
from functools import lru_cache
import io
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zlib

import test_vulkan as vulkan
from test_vulkan_orientation import reference


@lru_cache(None)
def png(width, height, shade=0):
    def chunk(kind, payload):
        return struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", zlib.crc32(kind + payload))
    raw = (b"\0" + bytes((shade, 0, 0, 255)) * width) * height
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


class Backend:
    def __init__(self, fault=None):
        self.fault = fault

    def __call__(self, argv, env, **kwargs):
        err = "SDL GPU driver: vulkan\n"
        if "ASTRAL_EXPLORERS_VERIFY_REPLAY" in env and self.fault != "repeats":
            err += "2 identical Vulkan replay frames\n"
        raw = b""
        code = 0
        args = list(map(str, argv[1:]))
        if args and args[0] == "--capture":
            out = Path(args[1])
            if self.fault != "missing":
                out.write_bytes(png(1440, 900))
            record = Path(env["ASTRAL_EXPLORERS_RECORD_FRAME"])
            vulkan.fixture(record)
            data = bytearray(record.read_bytes())
            struct.pack_into("<II", data, 4, 1440, 900)
            data[-4:] = struct.pack("<I", zlib.crc32(data[:-4]))
            record.write_bytes(data)
        elif args and args[0] == "--replay-frame":
            source, out = map(Path, args[1:])
            if out.exists():
                code = 1
                if self.fault != "wrong_error":
                    err += "Choose separate paths for the frame record and PNG"
                if self.fault == "hardlink":
                    out.write_bytes(b"corrupt")
            elif source.name == "truncated.kfr":
                code = 1
                err += "Could not read frame"
                if self.fault == "invalid_png":
                    out.write_bytes(png(1, 1))
            elif source.name == "depth.kfr":
                samples = env["ASTRAL_EXPLORERS_VULKAN_MSAA"]
                err += f"Vulkan MSAA: {samples}\n"
                raw = reference()
                out.write_bytes(png(64, 64))
            else:
                shade = int(self.fault == "mismatch")
                out.write_bytes(png(1440, 900, shade))
        else:
            err += "Presented 3 Vulkan smoke frames\n"
            err += "".join(f"window_ns,{i},1440,900,1,100,10,20,30,40\n" for i in range(3))
            if self.fault == "timing":
                err = err.replace("window_ns,1,1440,900", "window_ns,1,0,900")
        return subprocess.CompletedProcess(argv, code, stdout=raw, stderr=err.encode())


class VulkanChecks(unittest.TestCase):
    def test_publish_and_preserve_existing(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(vulkan.subprocess, "run", Backend()), redirect_stdout(io.StringIO()):
            out = Path(tmp) / "out"
            vulkan.publish(Path("fake"), out, window=True)
            self.assertTrue((out / "depth.kfr").samefile(out / "alias.kfr"))
            self.assertTrue((out / "track-replay.png").exists())
            original = (out / "bay.png").read_bytes()
            with patch.object(vulkan.subprocess, "run", Backend("missing")), self.assertRaises(OSError):
                vulkan.publish(Path("fake"), out)
            self.assertEqual((out / "bay.png").read_bytes(), original)
            (out / "bay.png").write_bytes(b"old")
            vulkan.publish(Path("fake"), out)
            self.assertEqual((out / "bay.png").read_bytes(), original)

    def test_bad_evidence_is_never_published(self):
        for fault in ("missing", "mismatch", "hardlink", "invalid_png", "timing", "repeats", "wrong_error"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as tmp, patch.object(
                    vulkan.subprocess, "run", Backend(fault)), redirect_stdout(io.StringIO()):
                out = Path(tmp) / "out"
                with self.assertRaises((OSError, ValueError)):
                    vulkan.publish(Path("fake"), out, window=True)
                self.assertEqual(list(out.iterdir()), [])

    def test_timing_validation(self):
        valid = "window_ns,0,1440,900,1,100,10,20,30,40"
        vulkan.check_window_timings(valid, 1)
        for bad in ("", valid + "\n" + valid, valid.replace(",1440,", ",0,"),
                    valid.replace(",100,", ",99,"), valid.replace(",1,100", ",9,100"),
                    valid.replace(",20,", ",nan,"), valid + ",1"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                vulkan.check_window_timings(bad, 1)

    def test_png_and_record_validation(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "evidence"
            path.write_bytes(png(64, 64))
            vulkan.check_png(path, (64, 64))
            with self.assertRaises(ValueError):
                vulkan.check_png(path, (1, 1))
            path.write_bytes(png(64, 64)[:-1])
            with self.assertRaises(ValueError):
                vulkan.check_png(path, (64, 64))
            vulkan.fixture(path)
            vulkan.check_record(path, (64, 64))
            path.write_bytes(path.read_bytes()[:-1])
            with self.assertRaises(ValueError):
                vulkan.check_record(path, (64, 64))


if __name__ == "__main__":
    unittest.main()

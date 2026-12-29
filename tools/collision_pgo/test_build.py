"""Offline guard tests. No Cargo builds or profiling runs."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import build


class Guards(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def test_exclusive_output(self):
        p = self.root/"job"
        with patch("build.shutil.disk_usage") as disk:
            disk.return_value.free = 0
            with self.assertRaises(ValueError):
                build.reserve(p)
            disk.return_value.free = 4 * 1024**3
            build.reserve(p)
            with self.assertRaises(FileExistsError):
                build.reserve(p)
            link = self.root/"link"
            link.symlink_to(p)
            for bad in [link, self.root/"job%p", self.root/"job\n"]:
                with self.assertRaises(ValueError):
                    build.reserve(bad)

    def test_wrong_toolchain(self):
        rust = "host: aarch64-apple-darwin\nrelease: 1.101.0\nLLVM version: 23.1.8"
        llvm = "LLVM version 23.1.8-rust-1.101.0-stable"
        build.check_versions(rust, [llvm]*3)
        for mismatch in [llvm.replace("23.1.8","21.0.0"),llvm.replace("101","100")]:
            with self.assertRaises(ValueError):
                build.check_versions(rust, [llvm,mismatch,llvm])
        with self.assertRaises(ValueError):
            build.check_versions(rust.replace("aarch64","x86_64"), [llvm]*3)

    def test_stale_counts(self):
        raw = self.root/"raw"
        raw.mkdir()
        (raw/"holdout.profraw").write_bytes(b"preserve")
        with self.assertRaises(ValueError):
            build.train(self.root)
        self.assertEqual((raw/"holdout.profraw").read_bytes(), b"preserve")

    def test_snapshot(self):
        src = self.root/"source"
        src.mkdir()
        probe = src/"part"
        probe.write_bytes(b"content")
        manifest = build.manifest(src)
        tool = self.root/"tool"
        tool.write_bytes(b"trusted")
        hashes = {tool:build.sha(tool)}
        build.check_snapshot(src, manifest, hashes)
        tool.write_bytes(b"changed")
        with self.assertRaises(ValueError):
            build.check_snapshot(src, manifest, hashes)
        probe.write_bytes(b"altered")
        with self.assertRaises(ValueError):
            build.check_snapshot(src, manifest, {})

    def test_wrapper_exact_crate_and_no_overwrite(self):
        for arm in ("train","trial","base"):
            folder = self.root/arm
            folder.mkdir()

            def invoke(name, kind, source):
                return subprocess.run([build.HERE/"rustc.sh","/usr/bin/true","--crate-name",name,
                                       source,"--crate-type",kind], capture_output=True,
                                      env=dict(os.environ, PGO_ARM=arm,PGO_ROOT=str(self.root)))

            for name, kind, source, key in [
                ("astral_explorers","lib","src/lib.rs","game"),
                ("astral_explorers","bin","src/main.rs","desktop"),
                ("saturn_crash","bin","examples/saturn_crash.rs","saturn_crash"),
            ]:
                invoke(name, kind, source).check_returncode()
                args = (folder/f"{key}.args").read_text()
                self.assertEqual("profile-generate" in args, arm=="train" and key!="desktop")
                self.assertEqual("profile-use" in args, arm=="trial" and key=="game")
                self.assertNotEqual(invoke(name,kind,source).returncode,0)
                self.assertEqual((folder/f"{key}.args").read_text(),args)
            self.assertNotEqual(invoke("astral_explorers","lib","src/main.rs").returncode,0)


if __name__ == "__main__":
    unittest.main()

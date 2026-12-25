#!/usr/bin/env python3
"""Extract the exact prior KFR codec and CRC for the isolated paired probe.

Pass actual KFR files as arguments. Set ASTRAL_CPU for Linux affinity;
use --generic-rejected to reproduce the rejected generic chunks path.
"""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

BASE = "e9fcd021eb2079a9f1ab3dcae69f759acb72b1fe"
root = Path(__file__).resolve().parents[2]

def old(path):
    return subprocess.check_output(["git", "show", BASE + ":" + path], cwd=root, text=True)

args = sys.argv[1:]
generic = bool(args and args[0] == "--generic-rejected")
if generic:
    args.pop(0)
assert args, "supply actual KFR files"
args = [str(Path(p).resolve()) for p in args]
source = old("src/render.rs")
crc = old("src/checkpoint.rs")
with tempfile.TemporaryDirectory() as tmp:
    p = Path(tmp)
    (p / "before.rs").write_text(source)
    if generic:
        after = source.replace("""        for _ in 0..count {
            data.push(Self::read(src));
        }""", """        let (bytes, rest) = src.split_at(count * size_of::<Self>());
        *src = rest;
        data.extend(bytes.chunks_exact(size_of::<Self>()).map(|mut block| Self::read(&mut block)));""", 1)
    else:
        after = (root / "src/render.rs").read_text()
    assert source != after
    (p / "after.rs").write_text(after)
    (p / "checkpoint.rs").write_text(crc[crc.index("// Reflected IEEE CRC-32"):crc.index("fn invalid(e: MotionError)")])
    shutil.copy(root / "benchmarks/mission/frame_fixed_probe.rs", p / "main.rs")
    shutil.copy(root / "examples/common/thread_clock.rs", p / "thread_clock.rs")
    subprocess.run(["rustc", "--edition", "2024", "-O", "main.rs", "-o", "probe"], cwd=p, check=True)
    cpu = os.environ.get("ASTRAL_CPU")
    subprocess.run((["taskset", "-c", cpu] if cpu else []) + [str(p / "probe")] + args, check=True)

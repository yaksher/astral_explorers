#!/usr/bin/env python3
"""Build a socket-only probe from the exact pass-nine baseline Link methods.

Run from repo root with the matching Rust toolchain. The candidate is the
array-scratch prototype; actual Host/Guest timings use production code.
Set ASTRAL_CPU=5 to bind execution under Linux, or omit for portability.
"""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

BASE = "7df9707ff307c88e64b5fa919520998fdd39ca2c"
root = Path(__file__).resolve().parents[2]
source = subprocess.check_output(["git", "show", BASE + ":src/lan/wire.rs"], cwd=root, text=True)
body = source[source.index("pub(super) struct Link"):source.index("pub(super) fn take")]
prefix = ("use std::{io::{self,Read,Write},net::TcpStream,time::{Instant,Duration}};\n"
          "const MAX_FRAME:usize=512*1024+64; const CHUNK:usize=64*1024;\n")
with tempfile.TemporaryDirectory() as tmp:
    p = Path(tmp)
    (p / "before.rs").write_text(prefix + body)
    changed = body.replace("now: Instant) -> io::Result<()> {\n        self.incoming.drain",
                           "now: Instant, buf: &mut [u8; CHUNK]) -> io::Result<()> {\n        self.incoming.drain", 1)
    changed = changed.replace("        let mut buf = [0; CHUNK];\n", "", 1)
    changed = changed.replace("self.socket.read(&mut buf)", "self.socket.read(buf)", 1)
    changed = changed.replace("self.incoming.extend_from_slice(&buf[..n]);",
                              "self.incoming.extend_from_slice(&buf[..n]);\n                    buf[..n].fill(0);", 1)
    assert changed != body
    (p / "after.rs").write_text(prefix + changed)
    shutil.copy(root / "benchmarks/mission/lan_receive_raw.rs", p / "main.rs")
    shutil.copy(root / "examples/common/thread_clock.rs", p / "thread_clock.rs")
    subprocess.run(["rustc", "--edition", "2024", "-O", "main.rs", "-o", "probe"], cwd=p, check=True)
    cpu = os.environ.get("ASTRAL_CPU")
    subprocess.run((["taskset", "-c", cpu] if cpu else []) + [str(p / "probe")], check=True)

#!/usr/bin/env python3
"""Compile only the actual local-art opener and bounded byte readers."""
from pathlib import Path
import argparse
import os
import subprocess
import tempfile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--baseline-block-check", action="store_true")
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
source = (root / "src/imported_mesh.rs").read_text()
# Include the original readers, not a duplicate implementation of their logic.
readers = "fn invalid()" + source.split("fn invalid()", 1)[1].split("// Small arrays", 1)[0]
readers += "\nfn read_page(" + source.split("fn read_page(", 1)[1].split("impl Model", 1)[0]
with tempfile.TemporaryDirectory(prefix="astral-neutral-art-io-") as scratch:
    directory = Path(scratch)
    for name in ("imported_mesh_file_tests.rs",):
        (directory / name).write_bytes((root / "src" / name).read_bytes())
    (directory / "readers.rs").write_text(
        "use std::{fs::{self, File}, io::{self, Read}, path::{Path, PathBuf}};\n"
        "const ALBEDO_BYTES: usize = 512 * 512 * 4;\n" + readers
        + '\n#[path = "imported_mesh_file_tests.rs"]\nmod file_tests;\n'
    )
    harness = directory / "main.rs"
    harness.write_text("mod readers;\n")
    binary = directory / "tests"
    subprocess.run(["rustc", "--edition=2024", "--test", str(harness), "-o", str(binary)], check=True)
    # A regression reopening the named pipe with no writer must time out
    # rather than hold this test runner indefinitely.
    subprocess.run([str(binary)], check=True, timeout=15)

    if args.baseline_block_check:
        if not hasattr(os, "mkfifo"):
            raise SystemExit("FIFO baseline check needs Unix")
        baseline = subprocess.check_output(
            ["git", "show", "7fc60da:src/imported_mesh.rs"], cwd=root, text=True
        )
        old_read = "fn invalid()" + baseline.split("fn invalid()", 1)[1].split("// The texture array", 1)[0]
        (directory / "baseline.rs").write_text(
            "use std::{fs::File, io::{self, Read}, path::Path};\n" + old_read
            + r"""
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let _ = read(Path::new(&path), 512 * 512 * 4);
}
"""
        )
        old = directory / "baseline"
        subprocess.run(["rustc", "--edition=2024", str(directory / "baseline.rs"), "-o", str(old)], check=True)
        fifo = directory / "blocked.rgba"
        os.mkfifo(fifo)
        try:
            subprocess.run([str(old), str(fifo)], check=True, timeout=1)
        except subprocess.TimeoutExpired:
            print("Baseline 7fc60da read blocks on a FIFO without a writer (1s timeout, child killed)")
        else:
            raise AssertionError("Baseline unexpectedly returned")

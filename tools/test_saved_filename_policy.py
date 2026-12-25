#!/usr/bin/env python3
"""Compile only the actual saved filename policy and neutral unit tests."""
from pathlib import Path
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
source = (root / "src/editor/files.rs").read_text()
limit = source.split("pub(super) const MAX_NAME_CHARS:", 1)[1].splitlines()[0]
policy = source.split("pub(super) fn validate(", 1)[1].split("#[derive", 1)[0]
with tempfile.TemporaryDirectory(prefix="astral-filename-policy-") as scratch:
    directory = Path(scratch)
    (directory / "files_name_tests.rs").write_bytes(
        (root / "src/editor/files_name_tests.rs").read_bytes()
    )
    harness = directory / "main.rs"
    harness.write_text("mod files;\n")
    (directory / "files.rs").write_text(
        "pub(super) const MAX_NAME_CHARS:" + limit + "\n"
        "pub(super) fn validate(" + policy
        + '\n#[path = "files_name_tests.rs"]\nmod name_tests;\n'
    )
    binary = directory / "tests"
    subprocess.run(["rustc", "--edition=2024", "--test", str(harness), "-o", str(binary)], check=True)
    subprocess.run([str(binary)], check=True)

"""Reject reuse of another worker's project crate or binary."""
import json
import os
import sys
from pathlib import Path

root = Path.cwd()
expected = Path(os.environ["CARGO_TARGET_DIR"]) / "release/astral-explorers"
inputs = {}
for line in Path(sys.argv[1]).read_text().splitlines():
    event = json.loads(line)
    if event["reason"] != "compiler-artifact" or "astral-explorers" not in event["package_id"]:
        continue
    path = Path(event["target"]["src_path"])
    if event["fresh"] or not path.is_relative_to(root):
        raise ValueError(event)
    inputs[path.relative_to(root).as_posix()] = event["executable"]
if inputs != {"build.rs": None, "src/lib.rs": None, "src/main.rs": str(expected)}:
    raise ValueError(inputs)

"""Require this worktree's freshly rebuilt crate and pin before unlock."""
from hashlib import file_digest
import json
import os
from pathlib import Path
import shutil
import sys

arm = Path(os.environ["ARM"])
rows = [json.loads(line) for line in (arm / "log.json").read_text().splitlines()]
artifacts = [r for r in rows if r["reason"] == "compiler-artifact" and
             "astral-explorers" in r["package_id"]]
assert artifacts
for r in artifacts:
    print(r["target"]["src_path"], r["fresh"])
    assert Path(r["target"]["src_path"]).is_relative_to(Path.cwd()) and not r["fresh"]
row, = [r for r in artifacts if r["target"]["name"] == sys.argv[1] and r["executable"]]
source = Path(row["executable"])
assert source.is_relative_to(Path(os.environ["CARGO_TARGET_DIR"]) / ("release" if os.environ["BUILD"] == "release" else "play"))
dest = arm / "pin"
assert not dest.exists()
shutil.copy2(source, dest)


def sha(path):
    with path.open("rb") as f:
        return file_digest(f, "sha256").hexdigest()


assert sha(source) == sha(dest)
(arm / "pin.sha256").write_text(f"{sha(dest)}  pin\n")
print(sha(dest))

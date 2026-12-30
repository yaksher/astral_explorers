"""Regenerate model 455 inputs with the independent parked scene test."""
import json
import os
from pathlib import Path
import subprocess
import sys

here = Path(__file__).resolve().parent
scene = here.parents[1] / "encounters/strike/scene"
out = Path(sys.argv[1]).resolve() / "fixtures"
out.mkdir()
assert os.environ["CARGO_TARGET_DIR"]
for name in ("src/lib.rs", "build.rs"):
    assert Path(name).is_file()
    Path(name).touch()
# Like scene/verify.py, compile only the independent test wrapper outside Cargo.
artifacts = subprocess.check_output(
    ["cargo", "build", "--locked", "--lib", "--message-format=json"], text=True)
libraries = {}
for event in map(json.loads, artifacts.splitlines()):
    if event["reason"] == "compiler-artifact":
        for file in map(Path, event["filenames"]):
            if file.suffix in (".rlib", ".so", ".dylib", ".dll"):
                libraries[event["target"]["name"]] = file
checks = (scene / "checks.rs").read_text()
# Live sessions now randomize cosmetic pilot IDs. The tick-zero snapshot
# comparison must construct two deterministic KMR rosters.
old = "let mut same_input = Session::new("
assert checks.count(old) == 1
checks = checks.replace(old, "let mut same_input = Session::recorded(")
example = Path("examples/saturn_crash.rs").read_text()
trace = Path("examples/common/crash_trace.rs").resolve()
source = out / "compare.rs"
source.write_text(example.replace('"common/crash_trace.rs"', json.dumps(str(trace))) + "\n" + checks)
args = ["rustc", "--edition=2024", "--test", source, "-o", out / "compare"]
for path in sorted({p.parent for p in libraries.values()}):
    args.extend(["-L", f"dependency={path}"])
for name in ("astral_explorers", "bincode"):
    args.extend(["--extern", f"{name}={libraries[name]}"])
subprocess.run(args, check=True)
subprocess.run([out / "compare", "--exact", "compare_parked", "--nocapture"],
               cwd=out, check=True)
for speed in (500, 250):
    tape = f"strike-{speed}.kmr"
    before = (here.parent / "shore-grid" / tape).read_bytes()
    after = (out / tape).read_bytes()
    assert int.from_bytes(after[20:24], "little") == 455
    assert after[:20] == before[:20] and after[24:-4] == before[24:-4]

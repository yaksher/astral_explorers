"""Use the unchanged saturn_crash example's private parked and digest functions."""
import json
import os
from pathlib import Path
import subprocess

here = Path(__file__).resolve().parent
os.chdir(here.parents[3])
target = Path(os.environ["CARGO_TARGET_DIR"]).resolve() / "strike-check"
target.mkdir(parents=True, exist_ok=True)
result = subprocess.run(
    ["cargo", "build", "--frozen", "--lib", "--message-format=json", "-j1"],
    check=True, stdout=subprocess.PIPE, text=True,
)
libs = {}
paths = set()
for event in map(json.loads, result.stdout.splitlines()):
    if event["reason"] != "compiler-artifact":
        continue
    for file in map(Path, event["filenames"]):
        if file.suffix in (".rlib", ".dylib", ".so", ".dll"):
            libs[event["target"]["name"]] = file
            paths.add(file.parent)

# Compile the reference in its own test crate. The benchmark main is never run.
source = target / "compare.rs"
example = Path("examples/saturn_crash.rs").read_text()
trace = Path("examples/common/crash_trace.rs").resolve()
source.write_text(example.replace('"common/crash_trace.rs"', json.dumps(str(trace)))
                  + "\n" + (here / "checks.rs").read_text())
args = ["rustc", "--edition=2024", "--test", str(source), "-o", str(target / "compare")]
for path in sorted(paths):
    args.extend(["-L", f"dependency={path}"])
for name in ["astral_explorers", "bincode"]:
    args.extend(["--extern", f"{name}={libs[name]}"])
subprocess.run(args, check=True)
subprocess.run([target / "compare", "--exact", "compare_parked", "--nocapture"],
               cwd=target, check=True)

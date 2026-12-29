"""Check training IR against the merged profile, diagnostics and consumed ThinLTO input."""
from pathlib import Path
import re
import sys

if not __debug__:
    raise RuntimeError("Run with assertions enabled")
root = Path(sys.argv[1])
module = r"(?:astral_explorers\..*?cgu\.0_)?"
ir = (root / "train/params.txt").read_text()
training = {name: int(cfg) % (1 << 64) for name, cfg in re.findall(
    r"^@__profd_" + module + r"(\S+) = .*?\} \{ i64 -?\d+, i64 (-?\d+),", ir, re.M)}
assert len(training) == ir.count("\n@__profd_") > 0
report = (root / "counts.txt").read_text()
records = re.findall(r"^  (\S+):\n    Hash: (0x\w+)\n    Counters: \d+\n    Block counts: \[([\d, ]+)\]",
                     report, re.M)
assert len(records) == int(re.search(r"Total functions: (\d+)", report)[1])
names = set(re.findall(r"^@__profd_(\S+) =", ir, re.M))
matched = {}
for full, cfg, blocks in records:
    name = full.split(";")[-1]
    if full.replace("-cgu.0;", "_cgu.0_") in names:
        assert name in training and name not in matched
        assert int(cfg, 16) == training[name], full
        matched[name] = (cfg, max(map(int, blocks.split(","))))
log = (root / "trial/build.log").read_text()
assert not re.search(r"hash mismatch|profile data may be out of date|control flow change", log, re.I)
missing = re.findall(r"no profile data available for function (\S+) Hash = (\d+) up to 0 count discarded", log)
assert len(missing) == log.count("no profile data") == log.count("count discarded")
assert all(training[name] == int(cfg) for name, cfg in missing)
assert set(training) - set(matched) == {name for name, _ in missing}
for line in log.splitlines():
    if line.startswith("warning: ") and "no profile data available" not in line:
        assert "fetch_update" in line or "generated " in line, line
print("training counters,matched,missing,merged", len(training), len(matched), len(missing), len(records))
print("outside library (training driver)", len(records) - len(matched))
for arm in ("base", "trial"):
    text = (root / arm / "functions.txt").read_text()
    vals = dict(re.findall(r'^!(\d+) = !\{!"function_entry_count", i64 (\d+)', text, re.M))
    used = {name: int(vals[k]) for name, k in re.findall(r"^define .*?@(\w+)\(.*? !prof !(\d+)", text, re.M)
            if k in vals}
    print(arm, "entry annotations", len(used), "nonzero", sum(v > 0 for v in used.values()))
    if arm == "base":
        assert not used
        continue
    for suffix in ("6Debris10step_piece", "5Sweep7measure", "4Hull10solve_from"):
        name, = [name for name in used if name.endswith(suffix)]
        cfg, high = matched[name]
        assert high > 0 and used[name] > 0
        print(name, cfg, "max counter", high, "entry count", used[name])

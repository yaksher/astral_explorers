"""Generate a deterministic local civilian catalogue using existing synthetic art."""
import argparse
from pathlib import Path
import subprocess
import sys

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("output", type=Path)
p.add_argument("--parts", type=int, default=2048)
a = p.parse_args()
if not 1 <= a.parts <= 60000:
    p.error("choose 1 to 60000 fixture parts")
root = Path(__file__).resolve().parents[2]
subprocess.run([sys.executable, str(root / "tools/preview_fixture.py"), str(a.output)], check=True)
# All entries reference the generated, unprotected parcel model. The labels
# are representative multiword catalogue names, interleaved in original file
# order to exercise substring matching and deep filtered scrolling.
names = ("Survey Cell", "Cargo Container", "Utility Frame", "Service Housing")
entries = []
for i in range(a.parts):
    label = f"{names[i % len(names)]} {i:05d}"
    entries.append(f'''[[parts]]
name = "FilterParcel{i:05d}"
code = {1000 + i}
profile = {{ shape = "tank" }}
height = 2.0
width = 1.3
dry = 200.0
fuel = 100.0
impact = 10000.0
label = "{label}"
title = "Civilian Orbital Equipment {label} Modular Variant"
kind = "Synthetic filtering benchmark"
model = "models/parcel.aem"
''')
(a.output / "parts.toml").write_text("\n".join(entries), encoding="utf-8")

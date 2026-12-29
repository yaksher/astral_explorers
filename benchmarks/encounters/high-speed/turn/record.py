"""Run the isolated untimed observer. Keep all rows and physical hashes."""
import os
from pathlib import Path
import subprocess
import sys

CASES = {
    "normal": "ground normal 4", "oblique": "ground oblique 4", "ridge": "ground ridge 4",
    "500": "parked 500 181", "250": "parked 250 181", "fly": "fly 120 1200",
}
FIELDS = "tick,kind,owner,start,end,request,limit,omega,turn,near,retry,mids,a,b,ground,one"


if __name__ == "__main__":
    root = Path(sys.argv[1]).resolve()
    for case in sys.argv[2:] or CASES:
        print(case, flush=True)
        with (root / (case + ".trace")).open("x") as trace, (root / (case + ".log")).open("x") as log:
            subprocess.run([root / "saturn_crash", "--trace", *CASES[case].split()],
                           stdout=trace, stderr=log, timeout=90, check=True,
                           env=dict(os.environ, ASTRAL_PHYSICS_THREADS="1"))

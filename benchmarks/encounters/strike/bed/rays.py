"""Query paired beds on deposited poses and actual support witnesses."""
from pathlib import Path
import os
import sys
import subprocess

folder=Path(sys.argv[1]).resolve()
for arg in sys.argv[2:]:
    p=Path(arg).resolve()
    print(p,flush=True)
    subprocess.run([folder / "flight-tests", "flight::ground::fast_ground::bed_rays", "--exact",
                    "--nocapture", "--test-threads=1"], check=True,
                   env=dict(os.environ, BED_RAYS=str(p)), cwd=folder / "source")
    assert (p/"rays.csv").is_file()

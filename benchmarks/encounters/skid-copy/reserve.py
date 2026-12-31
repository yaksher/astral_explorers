"""Acquire only via reserve.sh. Refuse clocked launches without separate GO."""
from datetime import datetime, timezone, timedelta
from hashlib import sha256
import re
import select
import shutil
import subprocess
import sys
from series import ROOT, HERE, ARMS, identities

FOLDER = ROOT / "series"
ARTIFACTS = {
    "pages.patch": "67967b81f5d484d53c88394da8f2482246f1c40ea20e0b02e2eaf0018b138701",
    "order.csv": "378108b7d8cbe5eb68423bbc1518956f9adb374f8dd2b9fd3a3ca669a1584dd8",
}
EXAMPLE = "b0704d7aa2f4f1df4e6f1e9ba1af399cc2a03ad942eb2d7820bd3de70a71fe16"


def verify_host(stage):
    identities()
    for name, digest in ARTIFACTS.items():
        assert sha256((HERE / name).read_bytes()).hexdigest() == digest
    for arm in ARMS:
        assert sha256((ROOT / arm / "source/examples/skid_time.rs").read_bytes()).hexdigest() == EXAMPLE
        subprocess.run(["/usr/bin/codesign", "--verify", "--strict", ROOT / arm / "pin"], check=True)
    assert shutil.disk_usage(ROOT).free > 1200 * 1024**2
    output = subprocess.check_output(["/bin/bash", HERE / "host.sh"], text=True, timeout=15)
    (FOLDER / (stage + ".log")).write_text(output)
    print(output)
    assert "AC Power" in output and re.search(r"powermode\s+0", output)
    assert "No thermal warning" in output and "No performance warning" in output
    idle = list(map(float, re.findall(r"([\d.]+)% idle", output)))[1:]
    assert len(idle) == 4 and min(idle) >= 85, idle
    assert not re.search(r"^\s*[\d.]+\s+(rustc|skid_time|saturn_crash|astral-explorers|ld|clang)\s*$", output, re.M)
    assert not re.search(r"^\s*(?:[1-9]\d*\.\d+)\s+cargo\s*$", output, re.M)


if __name__ == "__main__":
    start = datetime.now(timezone.utc)
    print("Acquired", start, "GO deadline", start + timedelta(seconds=120))
    FOLDER.mkdir()
    identities()
    assert all((ROOT / arm / "check" / n / "common-fly" / "reads.csv").is_file()
               for n in ("1", "4") for arm in ARMS)
    print("Await explicit GO")
    if select.select([sys.stdin], [], [], 119)[0] and sys.stdin.readline().strip() == "GO":
        assert datetime.now(timezone.utc) - start < timedelta(seconds=120)
        verify_host("preflight")
        print("Preflight passed", datetime.now(timezone.utc))
        try:
            cmd = [sys.executable, "-Bu", HERE / "series.py", "reserved", "--seconds", "180"]
            with (FOLDER / "run.log").open("x") as out:
                subprocess.run(cmd, stdout=out, stderr=subprocess.STDOUT, timeout=180, check=True)
        finally:
            print("Clocks stopped", datetime.now(timezone.utc))
            verify_host("postflight")
        print("Complete", datetime.now(timezone.utc))
    else:
        print("Released before timing", datetime.now(timezone.utc))

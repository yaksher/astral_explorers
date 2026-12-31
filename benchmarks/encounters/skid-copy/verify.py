"""Recheck the original, clock-disabled releases without launching the game."""
import csv
import hashlib
from pathlib import Path
import sys
from compare import read, sha, STATE
from series import ARMS, CASES, ROOT, identities, verify


def check(out):
    identities()
    with out.open("x") as h:
        writer = csv.writer(h, lineterminator="\n")
        writer.writerow(["case", "calls", "state_and_work_sha256", "snapshot_file_sha256"])
        for case in (*CASES, "common-fly"):
            expected = None
            for arm in ARMS:
                for workers in ("1", "4"):
                    p = ROOT / arm / "check" / workers / case
                    verify(p, case, False)
                    rows = read(p / "calls.csv")
                    snap = hashlib.sha256((p / "reads.csv").read_bytes()).hexdigest()
                    data = (case, len(rows), sha(rows, STATE), snap)
                    if expected is None:
                        expected = data
                    assert expected == data
            writer.writerow(expected)


if __name__ == "__main__":
    check(Path(sys.argv[1]))

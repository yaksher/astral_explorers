"""Recheck the dry contact budgets, replay determinism and Saturn V outcomes."""
import csv
import hashlib
import math
from pathlib import Path
import sys


def cases(path):
    log = path.read_text()
    assert "test result: ok." in log
    rows = {}
    for line in log.splitlines():
        words = line.split()
        if "Y" not in words:
            continue
        i = words.index("Y")
        key = tuple(words[i+1:i+7])
        values = list(map(float, words[i+7:]))
        assert key not in rows and len(values) == 12 and all(map(math.isfinite, values))
        t, loss, fold_a, tail_a, spin_a, fold_b, tail_b, spin_b, gap, dp, dl, de = values
        assert min(loss, fold_a, tail_a, fold_b, tail_b) >= 0
        assert max(abs(gap), abs(dp), abs(dl), abs(de)) < 1e-6
        assert abs(loss + spin_a + spin_b - fold_a - fold_b - tail_a - tail_b) < 1e-6
        if key[3] == "50" and key[0] == "true":
            assert abs(t - 0.0008) < 1e-9
        rows[key] = values
    assert len(rows) == 32
    return rows


def compare(root):
    stock = cases(root / "stock.log")
    trial = cases(root / "trial.log")
    assert trial == cases(root / "mixed.log")
    fins = [line.split("FIN ")[-1].split() for line in (root / "mixed.log").read_text().splitlines()
            if "FIN " in line]
    assert len(fins) == 12
    assert [r[1:] for r in fins if r[0] == "true"] == [r[1:] for r in fins if r[0] == "false"]
    for row in fins:
        offer, spent = map(float, row[4:6])
        assert abs(min(offer, 425000.) - spent) < 1e-6
    print("12 mixed fin controls matched both body orders")
    for key, before in stock.items():
        after = trial[key]
        assert before[0] == after[0] and before[5] == 0
        if key[3] == "1":
            assert before == after
        else:
            assert min(after[2], after[3], after[5]) > 0 and after[6] < 1e-6
            assert abs(sum(before[i] - after[i] for i in (1, 4, 7))) < 1e-6
    print("32 matched dry strikes including 8 gentle controls")
    for name in ("stock", "trial"):
        rows = stock if name == "stock" else trial
        print(name, "max abs [work, momentum, angular momentum, energy]",
              [max(abs(v[j]) for v in rows.values()) for j in range(8,12)])
    for case in ("parked-500-181", "parked-250-181", "fly-120-1200"):
        runs = []
        traces = []
        for arm in ("stock", "trial"):
            trace = (root / f"{arm}-4-{case}.csv").read_bytes()
            assert trace == (root / f"{arm}-1-{case}.csv").read_bytes()
            traces.append(trace.splitlines()[1:])
            with (root / f"{arm}-scene-{case}.csv").open() as file:
                rows = list(csv.DictReader(file))
            runs.append(rows)
            assert len(rows) == len(traces[-1]) == int(case.split("-")[-1])
            assert all(float(y["time_s"]) > float(x["time_s"]) for x,y in zip(rows, rows[1:]))
            end = rows[-1]
            print(case, arm, hashlib.sha256(trace).hexdigest(),
                  "trials", sum(int(r["trials"]) for r in rows),
                  "casts", sum(int(r["casts"]) for r in rows),
                  "peak trials", max(int(r["trials"]) for r in rows),
                  "final", *[end[k] for k in ("time_s", "hits", "debris", "parts_lost",
                                               "edits", "surface_m_s", "status")])
        for label, arms in (("state", traces), ("scene", runs)):
            print(case, label, "first differing tick",
                  next((i for i,(a,b) in enumerate(zip(*arms)) if a != b), None))


if __name__ == "__main__":
    compare(Path(sys.argv[1]))

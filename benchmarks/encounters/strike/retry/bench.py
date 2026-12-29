"""Compare independent uninstrumented releases. Time only in a reserved slot."""
import csv
from datetime import datetime, timezone
from hashlib import sha256
import json
import os
from pathlib import Path
import random
import subprocess
import sys
import time

if not __debug__:
    raise RuntimeError("Run these checks without Python optimization")

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "high-speed" / "work"))
from paired import CASES
from secondary import CASES as SMALL

EXTRA = [*SMALL, "ground-ridge", "tank-glance", "ground-earth", "pair-mirror", "ground-landing", "tank-opposed", "pair-bulk"]
SUITES = [*CASES, "small"]


def identity(folder, arm, claim=False):
    root = folder / arm
    subprocess.run(["shasum", "-a", "256", "-c", "source.sha256", "binaries.sha256"],
                   check=True, cwd=root, stdout=subprocess.PIPE)
    built = set()
    for line in (root / "artifacts.jsonl").read_text().splitlines():
        row = json.loads(line)
        if row["reason"] == "compiler-artifact" and row["target"]["name"] in (
            "saturn_crash", "fast_work", "astral_explorers"
        ):
            built.add(row["target"]["name"])
            assert row["profile"]["opt_level"] == "3" and not row["fresh"] and not row["features"]
    assert built == {"saturn_crash","fast_work","astral_explorers"}
    for name in ["saturn_crash", "fast_work"]:
        exe = root / "bin" / name
        data = exe.read_bytes()
        text = subprocess.check_output(["otool","-l",exe],text=True)
        section = text.split("sectname __text\n",1)[1].split("align",1)[0]
        offset = int(section.split("offset ")[1].split()[0])
        addr = int(section.split("addr ")[1].split()[0],16)
        symbols = [r.split() for r in subprocess.check_output(["nm","-n",exe],text=True).splitlines()
                   if len(r.split()) == 3 and r.split()[1] in ("t","T")]
        def selected(symbol):
            if claim:
                return (symbol.startswith("__RNCINv") and "6debris8parallel7advance" in symbol
                        and ("11probe_floor0E0" in symbol or "16probe_floor_from0E0" in symbol))
            return symbol.endswith("6Debris10step_piece")
        [(a,b)] = [(int(i,16)+offset-addr,int(j,16)+offset-addr)
                   for (i,_,s),(j,_,_) in zip(symbols,symbols[1:]) if selected(s)]
        assert 0 < a < b < len(data)
        yield [arm,name,sha256(data).hexdigest(),b-a,sha256(data[a:b]).hexdigest()]


def run(path, binaries, case, n, mode):
    if case == "small":
        args = ["fast_work", "time" if mode == "time" else "trace", "1", *EXTRA]
    else:
        args = ["saturn_crash", *(["--trace"] if mode == "trace" else []), *CASES[case]]
    timeout = 18
    if mode == "time" and (deadline := os.environ.get("RETRY_DEADLINE")):
        timeout = min(timeout, float(deadline) - time.time())
        assert timeout > 0, "reservation expired"
    rows = subprocess.check_output([binaries / args[0], *args[1:]], timeout=timeout,
                                   stderr=subprocess.PIPE, env=dict(os.environ, ASTRAL_PHYSICS_THREADS=str(n)))
    data = list(csv.DictReader(rows.decode().splitlines()))
    if case == "small":
        assert all(r["limited"] == "false" for r in data)
        assert len(data) == sum(3 if c=="ground-clear" else 4 if c.startswith("ground-") else 5 for c in EXTRA)
    else:
        assert [int(r["tick"]) for r in data] == list(range(int(CASES[case][-1])))
    for r in data:
        r.pop("step_ns" if case == "small" else "step_ms",None)
    if mode == "work":
        with path.open("x") as f:
            w = csv.DictWriter(f,list(data[0]),lineterminator="\n")
            w.writeheader()
            w.writerows(data)
    else:
        path.write_bytes(rows)
    return data


def main(mode, folder, series, *arms):
    series = folder/series
    if mode == "check":
        series.mkdir()
        with (series/"identity.csv").open("x") as f:
            w = csv.writer(f,lineterminator="\n")
            w.writerow("arm,name,binary_sha256,step_bytes,step_sha256".split(","))
            seen = set()
            for arm in arms:
                for row in identity(folder,arm):
                    assert row[-1] not in seen
                    seen.add(row[-1])
                    w.writerow(row)
        ref = {}
        for n in map(int,os.environ.get("RETRY_THREADS","1,4").split(",")):
            for m in ("trace", "work"):
                for case in SUITES:
                    if m == "work" and case == "small":
                        continue
                    for arm in arms:
                        key = f"{m}-{arm}-{n}-{case}"
                        print(key,flush=True)
                        data = run(series/(key+".csv"),folder/arm/"bin",case,n,m)
                        assert ref.setdefault((case,m),data) == data,key
        return
    assert mode == "time" and len(arms)==2
    timing = series/"time"
    timing.mkdir()
    ref = {}
    rng = random.Random(745014)
    pairs = int(os.environ.get("PAIRS",12))
    assert pairs>0 and pairs%2==0
    orders = {k:[arms,arms[::-1]]*(pairs//2) for k in SUITES}
    for value in orders.values():
        rng.shuffle(value)
    with (series/"order.log").open("x") as log:
        for i in range(pairs+1):
            for case in rng.sample(SUITES,len(SUITES)):
                for arm in (orders[case][i-1] if i else arms):
                    key = f"{i:02}-{arm}-{case}"
                    print(datetime.now(timezone.utc).isoformat(),key,file=log,flush=True)
                    data = run(timing/(key+".csv"),folder/arm/"bin",case,4,"time")
                    if case=="small":
                        for r in data:
                            r.pop("state")
                    assert ref.setdefault(case,data)==data,key


if __name__=="__main__":
    main(sys.argv[1],Path(sys.argv[2]),*sys.argv[3:])

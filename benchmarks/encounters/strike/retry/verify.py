"""Verify historic rows and every decomposition used by the offline probe."""
from pathlib import Path
import csv
import sys

from bench import CASES, HERE, identity


def read(file):
    return list(csv.DictReader(file.open()))


def validate(root):
    prior = read(HERE.parents[1] / "high-speed/work/ticks.csv")
    report = root / "series"
    arms = list(dict.fromkeys(r["arm"] for r in read(report / "identity.csv")))
    assert len(arms)==2
    expected = {"debris.rs", "intercraft.rs"}
    if arms[1] == "claim":
        expected.add("debris_parallel.rs")
    inputs = ("src","examples","native","content")
    for folder in inputs:
        a,b = (root / arm / folder for arm in arms)
        files = lambda p: {x.relative_to(p) for x in p.rglob("*") if x.is_file()}
        assert files(a)==files(b)
        changed = {str(x) for x in files(a) if (a/x).read_bytes()!=(b/x).read_bytes()}
        assert changed == (expected if folder=="src" else set())
    assert [list(map(str,row)) for a in arms for row in identity(root,a)] == [
        list(row.values()) for row in read(report/"identity.csv")]
    small = None
    for workers in (1,2,4,5):
        data = report if (report / f"trace-{arms[0]}-{workers}-500.csv").exists() else root/"extra"
        for arm in arms:
            current = read(data / f"trace-{arm}-{workers}-small.csv")
            if small is None:
                small = current
            assert small==current
            for case in CASES:
                ticks = [r for r in prior if r["case"]==case]
                state = read(data / f"trace-{arm}-{workers}-{case}.csv")
                work = read(data / f"work-{arm}-{workers}-{case}.csv")
                assert state == [dict(tick=t["tick"],state=t["state"]) for t in ticks]
                assert work == [{k:v for k,v in t.items() if k not in ("case","state")} for t in ticks]
                if workers in (1,4) and arms[1]=="prefix2":
                    speed = "120" if case=="fly" else case
                    assert state == read(root / f"shadow-{workers}-{speed}.csv")
                    if case!="fly":
                        cut = 34 if case=="500" else 103
                        assert state[:cut] == read(root / ("proof" if (root / "proof").exists() else "audit") / f"proof-{workers}-{speed}.csv")
    print("All source identities, private binaries, reference and worker rows match.")


if __name__=="__main__":
    validate(Path(sys.argv[1]))

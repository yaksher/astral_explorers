"""Auditable projection of f84d44cf desktop controls, without any service samples."""
import csv
import hashlib
import io
import sys
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parent
# Calls, stop requests, first-retained root IDs, short tick (zero based).
EXPECTED = {"500": (181, 52, 581, 20), "250": (181, 34, 612, 40),
            "fly": (1200, 78, 817, 632)}


class Call(NamedTuple):
    step: int
    stop: bool
    end: str
    state: str
    feedback: str
    latest: int
    new: tuple[int, ...]


def require(ok, what):
    if not ok:
        raise ValueError(what)


def project(source):
    pins = dict(line.split()[::-1] for line in (ROOT / "control.sha256").read_text().splitlines())

    def rows(name):
        data = (source / name).read_bytes()
        require(hashlib.sha256(data).hexdigest() == pins[name], name)
        return list(csv.DictReader(io.StringIO(data.decode())))

    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(("case", *Call._fields))
    for case in EXPECTED:
        check, markers, events = [rows(f"{case}-4/{k}.csv") for k in ("check", "markers", "events")]
        first = [[] for _ in check]
        for e in events:
            i = int(e["steps"]) - 1
            m = markers[i]
            require(float(m["start_s"]) <= float(e["time"]) <= float(m["end_s"]), e)
            first[i].append(e["id"])
        before = 0.0 if case == "fly" else 1 / 60
        for i, (c, m) in enumerate(zip(check, markers, strict=True)):
            require(int(c["steps"]) == i + 1 and int(m["tick"]) == i, c)
            require(float(m["start_s"]) == before and m["end_s"] == c["sim_s"], m)
            require(m["limited"] == "false" and c["stop"] in ("0", "1"), m)
            before = float(m["end_s"])
            writer.writerow((case, i + 1, c["stop"], m["end_s"], m["state"], m["events_hash"],
                             c["event_id"], " ".join(first[i])))
    return out.getvalue()


def load(path=ROOT / "controls.csv"):
    require(hashlib.sha256(path.read_bytes()).hexdigest() ==
            "bc32a3e489b55877ad67b8339632519f42867fc6737c176929f23cd0004cde2d", path)
    result = {case: [] for case in EXPECTED}
    with path.open() as src:
        for v in csv.DictReader(src):
            result[v["case"]].append(Call(int(v["step"]), bool(int(v["stop"])), v["end"], v["state"],
                                          v["feedback"], int(v["latest"]), tuple(map(int, v["new"].split()))))
    for case, calls in result.items():
        n, stops, count, short = EXPECTED[case]
        ids = [j for c in calls for j in c.new]
        require(len(calls) == n and sum(c.stop for c in calls) == stops, case)
        require(len(ids) == count and ids == sorted(set(ids)), case)
        prev = 0.0 if case == "fly" else 1 / 60
        latest = 0
        for i, c in enumerate(calls):
            # Only the simulation interval check uses f64. All host deadlines use integer ns.
            dt = float(c.end) - prev
            require(c.step == i + 1 and 0 < dt <= 1 / 60 + 1e-12, c)
            require((dt < 1 / 60 - 1e-12) == (i == short), c)
            if c.new:
                latest = c.new[-1]
            require(latest == c.latest, c)
            prev = float(c.end)
    return result


if __name__ == "__main__":
    require(project(Path(sys.argv[1])) == (ROOT / "controls.csv").read_text(), "projection mismatch")
    print(sum(map(len, load().values())), "calls verified")

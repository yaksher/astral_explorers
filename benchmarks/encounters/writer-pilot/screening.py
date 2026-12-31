"""Reproduce the failed availability checks and control horizons from retained data."""
from datetime import datetime
from hashlib import sha256
from pathlib import Path
import re
import sys

from host import screen

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "writer-drift"))
from reduce import offset
from verify import read, require, verify


def quiet(lines):
    clean = None
    longest = 0
    for line in lines:
        stamp, detail = line.split(" ", 1)
        now = datetime.fromisoformat(stamp)
        clean = (clean or now) if detail.startswith("[] index_cpu ") else None
        if clean is not None:
            longest = max(longest, (now - clean).total_seconds())
    return longest


def availability(folder):
    def log(name):
        path = folder / name
        print(sha256(path.read_bytes()).hexdigest(), folder.name + "/" + name)
        return path.read_text()

    lines = log("queue.log").splitlines()
    duration = quiet(lines)
    print(lines[0].split()[0], "to", lines[-1].split()[0],
          "samples", len(lines), "longest quiet (s)", duration)
    if duration < 30:
        require(not (folder / "screen.log").exists(), "unexpected endpoint screen")
        print("deferred before endpoint check")
        return
    text = log("screen.log")
    rows = [(float(cpu), name) for cpu, name in re.findall(r"(?m)^([0-9.]+) (.+)$", text)]
    free = int(re.search(r"available_bytes ([0-9]+)", text).group(1))
    idle, issues = screen(text, free, rows)
    require(issues == ["idle"] and len(idle) == 4 and max(idle) < 85,
            "different host outcome")
    print("available bytes", free, "idle (%)", *idle, "rejected", *issues)


def controls(root, case):
    canonical = root / (case + "-4")
    for arm in ("4", "trace", "input", "1"):
        path = root / (case + "-" + arm)
        print(path.name, end=" ")
        verify(path, case)
        for name in ("markers.csv", "events.csv", "check.csv"):
            require((path / name).read_bytes() == (canonical / name).read_bytes(),
                    f"{case} {arm} differs in {name}")
    markers = read(canonical / "markers.csv")
    start = float(markers[0]["start_s"])
    end = float(markers[-1]["end_s"])
    actual = round((end - start) * 1_000_000_000)
    nominal = offset(len(markers))
    short = [r for r in markers if float(r["start_s"]) + 1/60 > float(r["end_s"])]
    require(len(short) == 1, "expected one shortened step")
    print(case, "nominal_ns", nominal, "advanced_ns", actual, "loss_ns", nominal - actual,
          "short_tick", markers.index(short[0]))


if __name__ == "__main__":
    pilot, control = map(Path, sys.argv[1:])
    print("Availability on the project Mac in UTC")
    for key in ("200342", "200849", "201135"):
        availability(pilot / ("availability-" + key))
    print("Untimed simulation controls")
    for case in ("500", "250", "fly"):
        controls(control, case)

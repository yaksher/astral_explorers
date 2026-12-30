"""Verify ordinary traces, the two witnesses and one controlled omission."""
from collections import Counter, defaultdict
import csv
from hashlib import sha256
from math import isclose
from pathlib import Path
import sys

root = Path(sys.argv[1])
here = Path(__file__).parent
assert sha256((here / "candidate.patch").read_bytes()).hexdigest() == (
    "6c256740d4561934e1cafa1c33aa3e34af50f53d66c69d8fd7fc1ddd89db9c3c"
)
previous = (here / "results.txt").read_text()
test = "parked-250-181"


def read(mode, workers, key, suffix=".csv"):
    return (root / f"{mode}-{workers}-{key}{suffix}").read_bytes()


def first(a, b):
    assert len(a) == len(b)
    return next((i for i, pair in enumerate(zip(a, b)) if pair[0] != pair[1]), None)


def events(mode, key):
    log = read(mode, 1, key, ".log")
    assert log == read(mode, 4, key, ".log")
    groups = {}
    for line in log.decode().splitlines():
        if line.startswith("tick "):
            tick = int(line.split()[1])
            assert tick == len(groups)
            groups[tick] = []
        else:
            groups[tick].append(line)
    assert len(groups) == int(key.split("-")[-1])
    return groups


for key in [test, "parked-500-181", "fly-120-1200"]:
    for base, mode in [("stock", "events"), ("trial", "observed")]:
        trace = read(base, 1, key)
        assert f"{key} {base} {sha256(trace).hexdigest()}" in previous
        work = read(base, "scene", key)
        for workers in [1, 4]:
            assert trace == read(base, workers, key) == read(mode, workers, key)
            assert work == read(mode, workers, key, "-work.csv")
    if key != test:
        assert read("stock", "scene", key) == read("trial", "scene", key)
        assert read("stock", 1, key) == read("trial", 1, key)
        assert events("events", key) == events("observed", key)
        assert b"offer " not in read("observed", 1, key, ".log")
    print(key, "ordinary and observed traces and work match at 1 and 4 workers")

stock = read("stock", 1, test).splitlines()[1:]
for mode, tick in [("observed", 100), ("omit", 114)]:
    for workers in [1, 4]:
        assert first(stock, read(mode, workers, test).splitlines()[1:]) == tick
assert read("omit", 1, test) == read("omit", 4, test)
assert read("stock", "scene", test) == read("omit", 1, test, "-work.csv")
assert read("stock", "scene", test) == read("omit", 4, test, "-work.csv")

logs = {mode: events(mode, test) for mode in ["events", "observed", "omit"]}
increments = {}
for mode, groups in logs.items():
    rows = list(csv.DictReader(read(mode, 1, test, "-work.csv").decode().splitlines()))
    assert len(rows) == len(groups)
    totals = defaultdict(Counter)
    revision = int(rows[99]["edits"])
    assert revision == 163
    for tick in range(100, len(rows)):
        lines = groups[tick]
        for line in lines:
            if line.startswith("mark "):
                _, body, kind, start, end = line.split()
                assert revision == int(start)
                assert kind == "trough"
                totals[tick][int(body)] += int(end) - revision
                revision = int(end)
        assert revision == int(rows[tick]["edits"])
    increments[mode] = sum(totals.values(), Counter())
    print(mode, "final", revision, "trough records from tick 100", sorted(increments[mode].items()))
    for tick in (100, 101):
        lines = groups[tick]
        accepted = [line for line in lines if line.startswith("accepted ")]
        retries = sum(line.startswith("retry ") for line in lines)
        assert retries == int(rows[tick]["refinements"])
        assert retries + len(accepted) == int(rows[tick]["trials"])
        print(mode, tick, "accepted", len(accepted), "with 22/23",
              sum("[22, 23]" in line for line in accepted), "retries", retries,
              "casts", rows[tick]["casts"], "new records", sorted(totals[tick].items()))

delta = increments["observed"].copy()
delta.subtract(increments["events"])
assert {i: n for i, n in delta.items() if n} == {5: 3, 15: -1, 16: -33, 19: 7, 23: 57, 25: 27}
assert increments["omit"] == increments["events"]
assert logs["observed"][61] == logs["omit"][61]
for mode, expected in [("observed", [61, 100]), ("omit", [61, 100, 114])]:
    groups = logs[mode]
    assert [t for t, lines in groups.items() for line in lines if line.startswith("offer ")] == expected
    for tick in expected:
        lines = groups[tick]
        i = next(i for i, line in enumerate(lines) if line.startswith("offer "))
        offer = lines[i].split()
        skipped = mode == "omit" and tick == 100
        assert (offer[-1] == "true") == skipped
        if tick == 100:
            assert lines[i-2].startswith("trial 13 ")
            assert lines[i-1] == f"accepted {offer[2]} false 36 2 [[22, 23]]"
            assert float(offer[2]) < float(lines[i-2].split()[-1])
            assert "[(15, Part(28))]" in lines[i+1] and "(13, Part(31))" in lines[i+3]
            assert lines[i+2].split()[7:14] == ["5.8", "2.5", "2.5", "14.5", "2.0116801", "0", "0"]
            before, after = [line.split() for line in lines if line.startswith("face Part(28) ")]
            assert before[3] == "100" and before[5:7] == ["0", "1"]
            assert lines[i+4].split()[3] == "100" and "after 0 []" in lines
            if skipped:
                assert before == after
            else:
                assert isclose(float(after[12]) * float(after[15]), float(offer[-2]), abs_tol=1e-7)
                assert after[13:15] == ["0.3", "0.5972176"]
            donor = next(line.split() for line in lines if line.startswith("settled 0 23 "))
            assert abs(float(donor[3]) + (0 if skipped else float(offer[-2])) - float(offer[8])) < 1e-7
        paid = next(line.split() for line in lines if line.startswith("settled 0 22 "))
        returned = float(paid[5])
        charge = float(paid[3]) - returned
        if skipped:
            assert charge == 0 and not any(line.startswith("fold ") for line in lines)
        else:
            budget, spin, terminal = map(float, next(line.split()[2:5] for line in lines
                                                   if line.startswith("fold 22 ")))
            assert float(paid[3]) == float(offer[-2])
            if tick == 61:
                assert terminal > budget and charge == 0
            else:
                assert max(spin, terminal) <= budget and abs(charge - budget) < 1e-7
        print(mode, tick, "offered", offer[-2], "charged", charge, "returned", returned)

# Whole-body pending work includes simultaneous rows. Compare its change
# between the two runs, keeping the first contact state identical.
def donor_pulses(mode):
    return [float(line.split()[4]) for line in logs[mode][100] if line.startswith("body 23 ")]


before, after = donor_pulses("observed")
control_before, control_after = donor_pulses("omit")
assert before == control_before and abs(control_after - after - 21942458.144545726) < 1e-7
assert all(logs["events"][i] == [line for line in logs["omit"][i]
           if line.split()[0] in {"trial", "retry", "accepted", "mark"}] for i in (100, 101))

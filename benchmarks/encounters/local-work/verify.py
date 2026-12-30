"""Check two isolated dry-flight logs and print a compact CSV of the work budgets."""
import csv
import math
from pathlib import Path
import sys


def read(path):
    text = Path(path).read_text()
    assert "test result: ok. 1 passed" in text
    cases = {}
    for line in text.splitlines():
        if "SPEC " in line:
            spec = list(map(float, line.split("SPEC ")[-1].split()))
        fields = line.split()
        if not fields:
            continue
        tag, *v = fields
        if tag == "CASE":
            assert tuple(v) not in cases
            case = cases[tuple(v)] = dict(ROW=[], UNIT=[], SIDE=[], WORK=[])
        elif tag in ("ROW", "UNIT", "SIDE", "WORK"):
            values = list(map(float, v))
            assert all(math.isfinite(x) for x in values)
            case[tag].append(values)
        elif tag in ("HIT", "MISS"):
            case[tag] = v
    return spec, cases


def near(a, b, tol=1e-5):
    assert abs(a - b) < tol, (a, b)


def normal_work(load):
    _, _, _, closing, signed, loss, _, _ = load
    if closing <= 2:
        return 0
    return min(loss, max(signed, 0) * (closing * closing - 4) / (closing * closing))


def allocation(spec, case, side, count, portion):
    # Integrate a unit push's share of each row independently, then account
    # for the finite pressure impulse that reaches the backing structure.
    impact, length, height, dry, thickness = spec
    _, mass, axial, fold, _, _, _, visible, _, _ = case["SIDE"][side]
    budget = 0
    for motion, row in zip(case["UNIT"], case["ROW"], strict=True):
        k0, k1, *direction = motion
        if direction[side] < .75:
            continue
        fraction = portion if portion is not None else motion[side] / (k0 + k1)
        budget += normal_work(row) * fraction * min(1, direction[side]) ** 2
    maximum = 3 * impact + impact * (min(2.5, .75 * height / length) - 1)
    pressure_impulse = 3 * impact / length / 960
    fraction = min(.25, dry * thickness / mass, (pressure_impulse / max(axial, 1e-9)) ** 2)
    expected = min(count * maximum, budget * (1 - fraction))
    near(fold, expected)
    # Only the first wall can advance in this instant. Use the observed
    # axial impulse and the offered work to infer its approach speed.
    speed = min(26, max(2, 2 * budget / max(axial, 1e-9)))
    front = min(length * expected / (3 * impact), .1 * length, speed / 960)
    near(visible, math.floor(128 * front / length) * length / 128, 1e-7)
    return budget


def check(one, two):
    spec, stock = read(one)
    trial_spec, trial = read(two)
    assert spec == trial_spec and stock.keys() == trial.keys() and len(trial) == 36
    # Swapping IDs with fixed witnesses preserves the physical inputs.
    # New casts may choose different points, so only compare counterpart
    # representations within each order for the swept contact.
    for cases in (stock, trial):
        for label in ("point", "sweep"):
            paid = []
            for reverse in ("false", "true"):
                a, b = [c for k, c in cases.items() if k[0] == label and k[2] == reverse]
                assert a == b
                paid.append(a["SIDE"][int(reverse == "false")][3])
            if label == "point":
                near(*paid)
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow((
        "case reverse released time_s gross_j normal_j offer_j baseline_frame_fold_j "
        "trial_frame_fold_j trial_single_fold_j frame_pending_j single_pending_j "
        "spin_j trial_net_j paid_m visible_m"
    ).split())
    for key, new in trial.items():
        label, count, reverse, debris, speed, _, _ = key
        old = stock[key]
        i = int(reverse == "false")  # singleton
        for c in [old, new]:
            if label in ("back", "wide"):
                assert "MISS" in c and not c["ROW"] and not c["WORK"]
                continue
            if label == "gentle":
                # The game stops at first touch before the compliant solve.
                assert "HIT" in c and not c["WORK"]
                near(float(c["HIT"][1]), .04 / float(speed), 1e-7)
                near(float(c["HIT"][3]), 0)
                continue
            assert c["HIT"][0] == "1" and len(c["WORK"]) == 1 and len(c["SIDE"]) == 2, key
            assert len(c["ROW"]) == (1 if label == "point" else 4)
            assert all(r[7] == 0 for r in c["ROW"])
            (time, gross, normal, signed, loss, spin, actual, shortfall, dp, dl), = c["WORK"]
            near(time, 0 if label == "point" else .04 / float(speed), 1e-7)
            near(time, float(c["HIT"][1]))
            near(float(speed), float(c["HIT"][2]))
            near(loss, float(c["HIT"][3]))
            near(signed, gross)
            near(actual, loss)
            near(gross, loss + spin)
            near(normal, sum(map(normal_work, c["ROW"])))
            near(shortfall, 0)
            near(dp, 0, 1e-6)
            near(dl, 0)
            for side, (_, _, _, fold, pending, cost, _, _, force_error, moment_error) in enumerate(c["SIDE"]):
                assert c["SIDE"][side][0] == side
                assert fold >= 0 and pending >= -1e-8 and cost <= fold + 1e-5
                near(force_error, 0, 1e-6)
                near(moment_error, 0, 1e-6)
            assert sum(row[3] for row in c["SIDE"]) <= normal + 1e-5
        if label in ("back", "wide", "gentle"):
            assert old == new
            continue
        assert new["ROW"] == old["ROW"] and new["UNIT"] == old["UNIT"], key
        before = old["SIDE"][i]
        single, frame = new["SIDE"][i], new["SIDE"][1 - i]
        if label != "fallback":
            near(before[3], 0)
        if label in ("top", "skim", "rigid", "fallback"):
            assert old == new, key
        parts = int(count)
        single_share = .5 if label == "fallback" else 0. if label == "rigid" else None
        frame_share = None if single_share is None else 1 - single_share
        offer = allocation(spec, new, i, 1, single_share)
        allocation(spec, new, 1 - i, parts, frame_share)
        allocation(spec, old, 1 - i, parts, .5 if parts == 12 else 1.)
        allocation(spec, old, i, 1, .5 if parts == 12 else 0.)
        if label != "fallback":
            near(single[4], 0.)
            near(gross - frame[3] - single[3], frame[4])
        if label in ("sweep", "point"):
            assert single[7] > 0 and single[6] > single[7]
        if label in ("full", "fastedge"):
            near(single[3], 1_350_000)
            assert offer > single[3] and frame[4] >= offer - single[3] - 1e-5
        writer.writerow([label, reverse, debris, time, gross, normal, offer,
                         old["SIDE"][1 - i][3], frame[3], single[3], frame[4],
                         single[4], spin, loss, single[6], single[7]])


if __name__ == "__main__":
    if not __debug__:
        sys.exit("Run without -O to enable assertion checks")
    check(*sys.argv[1:])

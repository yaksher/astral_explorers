"""Reduce independent accepted poses and verify observations did not change flight."""
from collections import Counter
from csv import DictReader, writer
from hashlib import sha256
from itertools import groupby
from math import dist, fsum, hypot
from pathlib import Path
import sys

from run import CASES


def records(path):
    with path.open() as stream:
        for row in DictReader(stream):
            assert None not in row and None not in row.values()
            yield row


def groups(rows):
    for i, (sample, entries) in enumerate(groupby(rows, lambda r: int(r["sample"]))):
        assert sample == i
        yield list(entries)


def metrics(bodies):
    m = fsum(float(b["mass"]) for b in bodies)
    p = [fsum(float(b["mass"])*float(b["v"+x]) for b in bodies) for x in "xyz"]
    com = [px / m for px in p]
    energy = .5 * fsum(
        float(b["mass"]) * dist([float(b["v"+x]) for x in "xyz"], com)**2
        + sum(float(b["o"+x]) * float(b["l"+x]) for x in "xyz") for b in bodies)
    return (m, *p, energy, max(hypot(*[float(b["o"+x]) for x in "xyz"]) for b in bodies))


def study(root, plain, repeat, dest):
    dest.mkdir(parents=True, exist_ok=True)
    files = []

    def table(name, header):
        stream = (dest / name).open("w")
        files.append(stream)
        out = writer(stream, lineterminator="\n")
        out.writerow(header.split())
        return out.writerow

    summary = table("cases.csv", "case calls first_s closing_mps pre_gap_m peak_m sample when_s stage pair publication_m final_m bodies starts trials casts refinements private coupled status last_s")
    recovery = table("recovery.csv", "case stage n120 target_s actual_s depth_m sample")
    identities = table("digests.csv", "case file sha256")
    conservation = table("energy.csv", "case sample stage time_s bodies kg px py pz relative_kinetic_j peak_spin_rad_s")
    ledgers = table("ledger.csv", "case source_parts dry_initial dry_final fuel_initial fuel_final impulse_dp_ns impulse_kinetic_loss_j impulse_booked_j axial_first_release_s axial_slip_m pre_cut_m post_cut_m")
    for case in CASES:
        src = root / case
        data = (src / "steps.csv").read_bytes()
        assert data == (plain / case / "steps.csv").read_bytes()
        assert data == (repeat / case / "steps.csv").read_bytes()
        for file in ["steps.csv", "events.csv", "bodies.csv", "path.csv"]:
            identities([case, file, sha256((src / file).read_bytes()).hexdigest()])
        steps = list(records(src / "steps.csv"))
        events = list(records(src / "events.csv"))
        push = next((e for e in events if e["stage"] == "push"), None)
        onset = float(push["time_s"]) if push else None
        if case.endswith("clear"):
            assert not push and not int(steps[-1]["total"])
        else:
            assert push
        peak = None
        before = None
        published = 0.
        snapshots = []
        initial = None
        previous = 0.
        impulse = {}
        release = []
        parent = None
        fuel = []

        phases = Counter()
        body_groups = groups(records(src / "bodies.csv"))
        for rows, bodies in zip(groups(records(src / "path.csv")), body_groups, strict=True):
            first = rows[0]
            t, stage, idx = float(first["end_s"]), first["stage"], int(first["sample"])
            assert previous <= t == float(bodies[0]["time_s"])
            previous = t
            phases[stage] += 1
            slots = {(r["owner"], r["slot"]): r for r in rows}
            keys = [r["source_id"] for r in slots.values()]
            if initial is None:
                initial = set(keys)
                assert len(initial) == len(slots)
            assert set(keys) == initial, (case, idx, set(keys) ^ initial)
            inventory = [fsum(float(r[k]) for r in slots.values()) for k in ("dry","fuel")]
            fuel.append(inventory)
            if case.startswith("pair-") and case.split("-")[1] in ("opposed","head","bulk","preset","warp") and not release:
                # Coaxial projection of the last pod station and adjacent tank.
                cap = next(r for r in rows if r["source_id"]=="0-0-0" and r["index"]=="6")
                tank = next(r for r in rows if r["source_id"]=="0-1-0")
                span = .5*(float(cap["length"])+float(tank["length"]))
                at = span - (float(cap["x"]) - float(tank["x"]))
                if cap["owner"] == tank["owner"]:
                    parent = (t,at)
                else:
                    assert parent[0] == t, (case, idx, t, parent)
                    release = [t, at-parent[1], parent[1], at]
            assert len(bodies) == len(set(r["owner"] for r in rows))
            state = metrics(bodies)
            assert abs(state[0]-fsum(float(r["mass"]) for r in slots.values())) < 1e-4, (case, idx)
            if push and abs(idx-int(push["sample"])) <= 1:
                impulse[stage] = state
            if stage == "initial" or stage=="tick" and (onset is None or t>=onset) or push and abs(idx-int(push["sample"])) <= 1:
                conservation([case, idx, stage, t, len(bodies), *state])
            worst = min(rows, key=lambda r: float(r["gap_m"]))
            depth = float(worst["depth_m"])
            snapshots.append((t, stage, idx, depth))
            if push and idx == int(push["sample"])-1:
                assert stage == "arrival"
                before = float(worst["gap_m"])
            if stage == "tick":
                published = max(published, depth)
            if peak is None or depth > peak[0]:
                other = next(r for r in rows if r['owner'] == worst['other'] and r['index'] == worst['other_index'])
                pair = worst['source_id'] + '/' + other['source_id']
                peak = (depth, idx, t, stage, pair)
        work = [""]*3
        if push:
            a,b = impulse["arrival"], impulse["response"]
            loss = fsum(float(p["loss_j"]) for p in events if p["stage"]=="push" and p["sample"]==push["sample"])
            work = [dist(a[1:4],b[1:4]), a[4]-b[4], loss]
        ledgers([case,len(initial),fuel[0][0],fuel[-1][0],fuel[0][1],fuel[-1][1],*work,*(release or [""]*4)])
        assert phases["tick"] == len(steps)
        assert all(r["limited"] == "false" and float(r["end_s"]) > float(r["start_s"]) for r in steps)
        counts = [sum(int(s[k]) for s in steps) for k in ("trials","casts","refinements")]
        last = steps[-1]
        summary([case, len(steps), onset, push["closing_mps"] if push else "", before,
                 *peak, published, snapshots[-1][3],last["bodies"],last["total"],*counts,
                 phases["private"],sum(int(s["coupled"]) for s in steps),last["status"],previous])
        if push:
            for k in range(1,5):
                target = onset + k/120
                for kind in ["boundary", "tick"]:
                    # First natural epoch on/after the requested target, without interpolation.
                    sample = next((s for s in snapshots if s[0] >= target and (kind=="boundary" or s[1]=="tick")), None)
                    if sample is None:
                        recovery([case,kind,k,target,"","",""])
                    else:
                        recovery([case,kind,k,target,sample[0],sample[3],sample[2]])
    for file in files:
        file.close()


if __name__ == "__main__":
    study(*map(Path, sys.argv[1:]))

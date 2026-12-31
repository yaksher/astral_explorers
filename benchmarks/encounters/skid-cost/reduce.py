"""Check each capture against both observers, then sum actual pulled work only."""
import argparse
import csv
import gzip
import hashlib
import io
import itertools
import math
import struct
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "crash-records"))
import records

KEYS = "tick call start request end trials refinements casts batches candidates starts edits state".split()
COPY = "handles journal prior substrate sub_prior edit_requested cut_bytes id_bytes bounds_bytes".split()
DETAIL = "visits dense_visits avoid grouped_ids groups blocks rejected fallback slope_ids bend_ids".split()
LANES = ("serial", "workers", "last")


def rows(path):
    with path.open(newline="") as f:
        return list(csv.DictReader(f, strict=True))


def verify_query(row):
    r = {k: int(v) for k, v in row.items() if k not in ("tick", "call", "lane")}
    assert min(r.values()) >= 0
    assert r["visits"] == sum(r[k + "_ids"] for k in ("point", "tile", "slope", "bend", "flood"))
    assert r["avoid"] == sum(r[k + "_skip"] for k in ("point", "tile", "slope", "bend"))
    assert r["avoid"] <= r["grouped_skids"] <= r["grouped_ids"] <= r["dense_visits"] <= r["visits"]
    assert r["avoid"] <= r["rejected"] - r["cached_rejected"] <= r["skids"]
    assert r["overflow"] <= r["fallback"] <= r["levels"] - r["level_hits"]
    assert r["passed"] <= r["blocks"] and r["visits"] <= r["passed"] * 8 + r["tail"]
    assert r["groups"] <= r["grouped_ids"] <= 64 * r["groups"]
    return Counter(r)


def group_counts(ter):
    """Rebuild bucket occupancies for every record prefix, independent of the game."""
    data = ter.read_bytes()
    assert data[:4] == b"TER\x07"
    n, = struct.unpack_from("<I", data, 4)
    offset = 8
    sizes = Counter()
    groups = [0]
    for _ in range(n):
        body, x, y, z, radius, depth, kind = struct.unpack_from("<B5dB", data, offset)
        offset += 42
        assert kind in (1, 2) and depth > 0
        center = x, y, z
        extent = 1.5 * radius
        if kind == 2:
            end = struct.unpack_from("<3d", data, offset)
            offset += 24
            # Extended strokes are capped at 24 m. The reserved radius
            # therefore stays the same when a mutable endpoint changes.
            length = math.sqrt(sum((a - b)**2 for a, b in zip(center, end)))
            extent = radius + max(24., length)
        grid = 64.
        while grid < radius:
            grid *= 2.
        axes = [range(math.floor((a-extent)/grid), math.floor((a+extent)/grid)+1) for a in center]
        current = groups[-1]
        for cell in itertools.product(*axes):
            key = body, grid, cell
            sizes[key] += 1
            current += sizes[key] >= 80 and (sizes[key]-16) % 64 == 0
        groups.append(current)
    assert offset == len(data)
    return groups


def load(folder, name, controls, reference, copies, stock):
    src = folder / name
    if controls:
        data = records.load(folder, name)
        assert not records.differences(stock[name], data)
        for row in data:
            row["call"] = "0"
    else:
        for filename in ("windows.csv", "starts.txt", "first.ter", "last.ter"):
            assert (src / filename).read_bytes() == (reference / name / filename).read_bytes()
        data = rows(src / "windows.csv")
        assert len(data) >= 1800 and int(data[-1]["tick"]) == 1799
        copy = rows(copies / (name + ".csv"))
        assert len(data) == len(copy)
        groups = group_counts(src / "last.ter")
        previous = 0
        assert len(groups) == int(data[-1]["edits"]) + 1
    qs = rows(src / "queries.csv")
    assert len(qs) == 3 * len(data)
    result = []
    for i, row in enumerate(data):
        lane = {}
        for key, q in zip(LANES, qs[i*3:i*3+3], strict=True):
            assert (q["lane"], q["tick"], q["call"]) == (key, row["tick"], row["call"])
            lane[key] = verify_query(q)
        assert lane["last"] <= lane["workers"]
        assert lane["serial"]["claims"] == lane["workers"]["scopes"] == 0
        assert (lane["last"]["claims"] >= lane["serial"]["scopes"])
        if folder.name == "1":
            assert lane["serial"]["scopes"] == lane["workers"]["claims"] == 0
        all_work = lane["serial"].copy()
        all_work.update(lane["workers"])
        lane["all"] = all_work
        if not controls:
            other = copy[i]
            assert all(row[k] == other[k] for k in KEYS)
            assert row["bytes"] == other["ter"] and row["limited"] == "false"
            assert all(all_work[k] == int(other[k]) for k in ("pushes", "extensions"))
            after = int(row["edits"])
            assert after == previous + all_work["pushes"]
            assert int(row["bowls"]) < 80  # substrate has no complete groups
            assert groups[after] - groups[previous] == all_work["seal64"]
            cl = Counter({k: int(other[k]) for k in COPY})
            cl["mask_copy_floor"] = cl["journal"] * groups[previous] * 768
            cl["mask_copy_ceiling"] = cl["journal"] * groups[after] * 768
            cl["mask_bytes_built"] = all_work["seal64"] * 768
            lane["copy"] = cl
            previous = after
        result.append((row, lane))
    return result


def write(path, data):
    with path.open("x", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=list(data[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(data)


def verify_reference(reference):
    base = reference.parent.parent
    manifest = base / "SHA256SUMS"
    assert hashlib.sha256(manifest.read_bytes()).hexdigest() == (
        "9c7b11df1ff8b4d21f2df02f6ce3651936895a65c5dc363173aee8505a496ec0")
    digests = {line.split("  ", 1)[1]: line[:64] for line in manifest.read_text().splitlines()}
    for clock, case, name in itertools.product(("natural", "common"), records.SATURN,
                                                 ("windows.csv", "first.ter", "last.ter", "starts.txt")):
        path = reference / (clock + "-" + case) / name
        assert hashlib.sha256(path.read_bytes()).hexdigest() == digests[str(path.relative_to(base))]


def summarize(root, reference, copies, out, workers):
    verify_reference(reference)
    out.mkdir()
    totals, controls, peaks, allocation, per_call, checks = [], [], [], [], [], []
    stock = records.stock()
    for n in workers:
        folder = root / str(n)
        assert "test result: ok." in (folder / "terrain.log").read_text()
        for case in records.PAIRS | records.GROUND:
            data = load(folder, case, True, None, None, stock)
            totals_row = Counter()
            for _, lanes in data:
                totals_row.update(lanes["all"])
            controls.append(dict(workers=n, case=case, calls=len(data), **totals_row))
        for grid in ("natural", "common"):
            for case, short in records.SATURN.items():
                name = grid + "-" + case
                owner = copies / (str(n) if n in (1, 4) else "4")
                data = load(folder, name, False, reference, owner, stock)
                if n > 1 and case != "fly":
                    assert sum(lanes["workers"]["claims"] for _, lanes in data) > 0
                key = dict(workers=n, grid=grid, case=case)
                files = [folder / name / f for f in
                         ("queries.csv", "windows.csv", "starts.txt", "first.ter", "last.ter")]
                files.append(owner / (name + ".csv"))
                checks.append(dict(**key, calls=len(data),
                                   **{p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in files[:5]},
                                   owner_sha256=hashlib.sha256(files[-1].read_bytes()).hexdigest()))
                for row, lane in data:
                    if n == 4:
                        per_call.append(dict(grid=grid, case=case, **{k: row[k] for k in KEYS},
                                             **{k: lane["all"][k] for k in DETAIL},
                                             **{s+"_"+k: lane[s][k] for s in ("serial", "last")
                                                for k in ("visits", "dense_visits", "avoid", "groups")}))
                for limit in (short, 1800):
                    part = [(r, l) for r, l in data if int(r["tick"]) < limit]
                    meta = dict(**key, targets=limit, calls=len(part), edits=part[-1][0]["edits"])
                    for s in ("all", "serial", "workers", "last", "copy"):
                        tally = Counter()
                        for _, lane in part:
                            tally.update(lane[s])
                        if s == "copy":
                            if n in (1, 4):
                                first = next((r["tick"] for r, l in part if l["all"]["seal64"]), "")
                                allocation.append(dict(**meta, first_group_tick=first, **tally))
                        else:
                            totals.append(dict(**meta, lane=s, **tally))
                    if n == 4:
                        for metric in ("trials", "casts", "visits", "avoid"):
                            r, lane = max(part, key=lambda x: int(x[0][metric]) if metric in x[0]
                                          else x[1]["all"][metric])
                            peaks.append(dict(**key, targets=limit, metric=metric, **{k: r[k] for k in KEYS},
                                              **{k: lane["all"][k] for k in DETAIL},
                                              **{s+"_"+k: lane[s][k] for s in ("serial", "last")
                                                 for k in ("visits", "dense_visits", "avoid", "groups")}))
                print(n, name, len(data), "matched", flush=True)
    for name, data in (("work", totals), ("controls", controls), ("peaks", peaks),
                       ("copies", allocation), ("checks", checks)):
        write(out / (name + ".csv"), data)
    if per_call:
        f = io.StringIO()
        writer = csv.DictWriter(f, fieldnames=list(per_call[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(per_call)
        (out / "calls.csv.gz").write_bytes(gzip.compress(f.getvalue().encode(), mtime=0))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("root", "windows", "copies", "out"):
        parser.add_argument(arg, type=Path)
    parser.add_argument("workers", type=int, nargs="+")
    args = parser.parse_args()
    summarize(args.root, args.windows, args.copies, args.out, args.workers)

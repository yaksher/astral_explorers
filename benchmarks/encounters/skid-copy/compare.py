"""Compare joined requests before permitting any unobserved binary measurement."""
import argparse
import csv
from hashlib import sha256
from pathlib import Path

ROOT = Path("dist/23-skid-copy")
CASES = ("500", "250", "fly")
MODES = ("natural", "common", "hold")
STATE = "tick call start request end trials refinements casts batches candidates starts edits state".split()
VARIABLE = {"step_requested", "step_alloc", "step_grow", "grow_moved"}
COUNTERS = "handles empty retry_handles commits marks pushes extensions shared unique weak_only shared_with_weak owners earth_clones other_clones journal prior substrate sub_prior seeded".split()


def read(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def sha(records, keys):
    return sha256("".join(",".join(r[k] for k in keys)+"\n" for r in records).encode()).hexdigest()


def equal(a, b, keys):
    assert len(a) == len(b)
    for i, (x, y) in enumerate(zip(a, b)):
        for k in keys:
            assert x[k] == y[k], (i, k, x[k], y[k])


def controls():
    snapshots = None
    for tests, count in [("stock-tests", 82), ("paged1-tests", 84)]:
        for workers in ("1", "4"):
            root = ROOT / tests / workers
            for name, number in (("unit", count), ("edges", 11), ("ground", 1)):
                assert f"ok. {number} passed; 0 failed;" in (root / f"{name}.log").read_text()
            paths = sorted(f for f in root.glob("*/*") if f.suffix in (".csv", ".bin"))
            pairs = [p for p in paths if p.name == "steps.csv"]
            ground = [p for p in paths if p.name == "ticks.csv"]
            assert len(pairs) == 14 and len(ground) == 8 and len(paths) == 169
            assert sum(len(read(p)) for p in pairs) == 620
            assert sum(len(read(p)) for p in ground) == 147
            assert all(r["wall_ns"] == "" for p in pairs for r in read(p))
            check = {str(p.relative_to(root)): sha256(p.read_bytes()).hexdigest() for p in paths}
            if snapshots is None:
                snapshots = check
            assert snapshots == check
    return snapshots


def compare(out, reference):
    snapshots = controls()
    out.mkdir()
    (out / "controls.sha256").write_text("".join(f"{v}  {k}\n" for k, v in snapshots.items()))
    with (out / "totals.csv").open("x") as handle, (out / "equality.csv").open("x") as proof:
        totals = csv.writer(handle, lineterminator="\n")
        matches = csv.writer(proof, lineterminator="\n")
        matches.writerow(["schedule", "case", "calls", "state_and_work_sha256", "ter_sha256"])
        first = True
        for case in CASES:
            for mode in MODES:
                name = f"{mode}-{case}"
                peer = f"{'natural' if mode == 'hold' else mode}-{case}"
                common = read(ROOT / "base1/4" / f"{peer}.csv")
                save = (ROOT / "base1/4" / f"{peer}.ter").read_bytes()
                assert len(common) >= 1800 and common[-1]["tick"] == "1799"
                if reference:
                    equal(common, read(reference / peer / "windows.csv"), STATE)
                    assert save == (reference / peer / "last.ter").read_bytes()
                matches.writerow([mode, case, len(common), sha(common, STATE), sha256(save).hexdigest()])
                for arm in ("base1", "paged1"):
                    four = read(ROOT / arm / "4" / f"{name}.csv")
                    for workers in ("4", "1"):
                        folder = ROOT / arm / workers
                        rows = read(folder / f"{name}.csv")
                        assert save == (folder / f"{name}.ter").read_bytes()
                        equal(common, rows, STATE + ["ter"] + [k for k in COUNTERS if mode != "hold" or k != "owners"])
                        equal(four, rows, set(four[0]) - VARIABLE)
                        if mode == "hold":
                            direct = read(folder / f"natural-{case}.csv")
                            equal(direct, rows, set(four[0]) - VARIABLE - {"owners", "publish_handles"})
                        for r in rows:
                            assert int(r["encodes"]) == int(r["publish_deep"]) == 0
                            assert int(r["journal"]) == int(r["earth_clones"]) + int(r["other_clones"])
                            if arm == "base1":
                                assert int(r["cut_bytes"]) == 80 * (int(r["prior"]) + int(r["sub_prior"]))
                        keys = list(rows[0])[14:]
                        if first:
                            totals.writerow(["arm", "workers", "schedule", "case", "targets", "calls",
                                             "last_edits", "growing_prior", *keys, "vector_bytes"])
                            first = False
                        for ticks in ([600, 1200, 1800] if case == "fly" else [181, 1800]):
                            part = [r for r in rows if int(r["tick"]) < ticks]
                            total = {k: sum(int(r[k]) for r in part) for k in keys}
                            growth = sum(int(x["edits"]) for x, y in zip(part, part[1:])
                                         if int(y["edits"]) > int(x["edits"]))
                            vectors = sum(total[k] for k in ("cut_bytes", "id_bytes", "bounds_bytes"))
                            totals.writerow([arm, workers, mode, case, ticks, len(part),
                                             part[-1]["edits"], growth, *total.values(), vectors])
                print(name, len(common), "matched", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--reference", type=Path)
    args = parser.parse_args()
    compare(args.out, args.reference)

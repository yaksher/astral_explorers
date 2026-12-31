"""Verify the private observer against the clock-free controls and write the ledgers."""
import argparse
import csv
import gzip
from pathlib import Path


def tagged(log, name):
    for line in log.read_text().splitlines():
        if line.startswith("test "):
            line = line.partition(" ... ")[2]
        if line.startswith(name + ","):
            yield line.split(",")[1:]


def write(path, header, rows):
    data = "\n".join([header, *(",".join(row) for row in rows)]) + "\n"
    if path.suffix == ".gz":
        path.write_bytes(gzip.compress(data.encode(), mtime=0))
    else:
        path.write_text(data)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("evidence", type=Path)
    p.add_argument("saturn_stock", type=Path, help="folder containing saturn-1 and saturn-4")
    p.add_argument("ladder_stock", type=Path, help="folder with both recorded Spear hops")
    p.add_argument("out", type=Path)
    args = p.parse_args()
    d, out = args.evidence, args.out
    obs = d / "ledger"
    out.mkdir(exist_ok=True, parents=True)
    masses, splits, doses = [], [], []
    for arm, source in [("stock", args.saturn_stock), ("candidate", d / "primary")]:
        # Saturn has ordinary four-copy arrays. Turning off the overload
        # alone reproduces stock here, with mirrors still corrected.
        log = obs / ("mirror.log" if arm == "stock" else "candidate.log")
        rows = list(tagged(log, "mass"))
        assert [int(row[0]) for row in rows] == list(range(752, 1200))
        dry = [float(row[4]) for row in rows]
        assert max(dry) - min(dry) < 2e-9
        assert all(float(b[2]) <= float(a[2]) + 1e-9 and float(b[3]) <= float(a[3])
                   for a, b in zip(rows, rows[1:]))
        masses.extend([[arm, *row] for row in rows])
        for n in (1, 4):
            run = source / f"saturn-{n}"
            with (run / "fly-trace.csv").open() as f:
                assert list(csv.reader(f))[1:] == list(tagged(log, "mark"))
            for case in ("500", "250"):
                for key in ("work", "trace", "markers"):
                    path = f"{case}-{key}.csv"
                    assert (run / path).read_bytes() == (args.saturn_stock / "saturn-4" / path).read_bytes()
        for row in tagged(log, "split"):
            assert arm == "candidate"
            assert float(row[-3]) < 1e-5 and float(row[-2]) < 1e-4 and float(row[-1]) < 1e-3
            splits.append(row)
    assert splits
    for arm, source in [("stock", args.ladder_stock), ("mirror", d / "mirror" / "final-cases"),
                        ("candidate", d / "candidate" / "ladder")]:
        log = obs / f"{arm}-dose.log"
        for case in ("heavy-mild", "heavy-uncorrected"):
            file = f"{case}.kmr"
            assert (source / file).read_bytes() == (obs / arm / file).read_bytes()
            series = [row for row in tagged(log, "dose") if row[0] == case]
            assert series[-1][1] == "1800" and float(series[-1][3]) == 0
            doses.extend([[arm, *row] for row in series])
    write(out / "fuel.csv.gz", "arm,tick,time_s,total_kg,propellant_kg,dry_kg,parts,bodies_excluding_root,root_kg,root_propellant_kg", masses)
    write(out / "split.csv", "kg,members,impulse_ns,moment_nms,post_fracture_j,shared_j,impulse_error_ns,moment_error_nms,work_error_j", splits)
    write(out / "crew.csv", "arm,case,tick,time_s,strain,cumulative_dose,time_above_limit_s,strain_area_s,peak_strain,peak_g", doses)
    print(f"Checked {len(masses)} mass records, {len(splits)} transfers and {len(doses)} crew samples.")


if __name__ == "__main__":
    main()

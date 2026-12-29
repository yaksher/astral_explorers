"""Paired ID permutation checks and material errors against continuous loading."""
import csv
from pathlib import Path
import sys

from audit import records, require
from material import fracture, permanent_set


def permutations(base):
    for left,right in (("offset","offset-flipped"),("simultaneous","simultaneous-centre-first")):
        for steps in (16,32,64):
            tables = []
            for name in (left,right):
                folder = base/f"{name}-elastic-{steps}"
                tables.append({(r["tick"],r["craft"]):r for r in records(folder,"nodes")})
            a,b = tables
            require(a.keys()==b.keys(), "order changed membership")
            delta = max(abs(a[key][k]-b[key][k]) for key in a for k in ("x","y","z","vx","vy","vz"))
            print(left,steps,"max absolute component change after undoing ID permutation",delta)
            require(delta <= 1e-5, "order-dependent motion")


def materials(base):
    exact = {"compress": permanent_set(), "tension": fracture("tension"),
             "recontact": fracture("recontact")}
    print("case,steps,field,measured,continuous,relative_error_percent")
    with (base/"summary.csv").open() as f:
        for row in csv.DictReader(f):
            name = row["scene"]
            if row["mode"]=="elastic" or name not in exact:
                continue
            for k, target in exact[name].items():
                if k in row:
                    value = float(row[k])
                    print(name,row["steps"],k,value,target,round(100*(value/target-1),5),sep=",")


if __name__ == "__main__":
    directory = Path(sys.argv[1])
    permutations(directory)
    materials(directory)

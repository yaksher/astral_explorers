"""Prepare and verify the two-arm timing groups without changing the kernel."""
import csv
from hashlib import sha256
from math import sin, asin
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from reference import CASES, Case, endpoint

HASHES = {
    "axial.metal": "f0eb116ecb81005b22eeacafc6f669ae1976ab3d7ea9fa4b15bad744eb0999b6",
    "layout.h": "adcfa1a44cceb265423696725c237b7f51d8b6dbd20fa80dab8c28681982bfc3",
    "metal.csv": "221760329ae95be8d6a7038e77afc628a01da53136d0b005c4314a1f9dc16cba",
}


def matrix():
    for width in (1, 1024):
        for n in (64, 16):
            for name in ("tension", "compress", "elastic"):
                for method in ("BE", "split"):
                    yield name, method, n, width, CASES[name]
            for method in ("split", "BE"):
                for name, scale in (("below", .998), ("above", 1.002)):
                    # omega*T = 1 rad. Both histories are monotone, with
                    # only the higher split input crossing before T.
                    mass = 2*125000/60**2
                    p = Case(-scale*6/sin(1.), ma=mass, mb=mass, damping=0, ticks=1)
                    yield name, method, n, width, p


def label(name, method, n):
    return f"{name}-{method}-{n}"


def verify(path):
    with (HERE.parent/"metal.csv").open() as stream:
        original = {label(r["case"],r["method"],r["n"]): r for r in csv.DictReader(stream)}
    with open(path) as stream:
        rows = list(csv.DictReader(stream))
    seen = {}
    for row, (name, method, n, width, p) in zip(rows, matrix(), strict=True):
        key = label(name, method, n)
        assert row.pop("arm") == key and int(row.pop("width")) == width
        assert seen.setdefault(key, row) == row and int(row["status"]) == 0
        if key in original:
            assert all(original[key][k] == v for k,v in row.items()), key
        elif method == "BE":
            for k, value in endpoint(p, n).items():
                assert abs(value-float(row[k])) < 1e-4*max(1,abs(value)), (key,k)
        else:
            crossing = name == "above"
            t = asin(6/abs(p.speed))/60 if crossing else -1
            assert abs(float(row["break_s"])-t) < 1e-6
            assert float(row["fracture"]) == (625 if crossing else 0)
            assert int(row["segments"]) == n+int(crossing)
            if crossing:
                assert (n-1)/(60*n) < t < 1/60
    print("24 archived outputs and 16 threshold controls verified at both widths")


if __name__ == "__main__":
    for file, digest in HASHES.items():
        if sha256((HERE.parent/file).read_bytes()).hexdigest() != digest:
            sys.exit(f"Changed frozen input {file}")
    if len(sys.argv) == 2:
        verify(sys.argv[1])
    else:
        for name, method, n, width, p in matrix():
            print(label(name, method, n), width, p.ma, p.mb, p.k, p.damping, p.onset, p.cap,
                  p.failure, p.diameter, p.speed, p.mode, p.ticks, n, int(method=="split"), 0, 8)

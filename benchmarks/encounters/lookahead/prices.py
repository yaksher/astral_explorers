"""Extract only elapsed ns from old, verified clocks. No desktop writer data."""
import csv
from hashlib import sha256
from io import StringIO
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent
CASES = {"500": 181, "250": 181, "fly": 1200}
BLOCKS = range(1, 7)


def check(valid, what):
    if not valid:
        raise ValueError(what)


def extract(root):
    manifest = (root / "SHA256SUMS").read_bytes()
    check(sha256(manifest).hexdigest() ==
          "60bedcc97b98830698130487bf1e3edaac19be4189fbfa025e86eb0b9ff48921", "slice pins")
    pins = dict(row.split("  ", 1)[::-1] for row in manifest.decode().splitlines())

    def read(name):
        data = (root / name).read_bytes()
        check(sha256(data).hexdigest() == pins[name], name)
        return list(csv.DictReader(StringIO(data.decode())))

    out = StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(["case", "tick", *[f"{arm}{b}" for b in BLOCKS for arm in ("stock", "sliced")]])
    for case, n in CASES.items():
        a, b = [read(f"proof/4-{arm}-{case}.csv") for arm in ("stock", "proof")]
        check(len(a) == len(b) == n, case)
        check(all(all(u[k] == v[k] for k in ("tick", "state", "epoch", "events"))
                  for u, v in zip(a, b)), case)
        epochs = [0 if case == "fly" else 1/60] + [float(t["epoch"]) for t in a]
        check(all(x < y for x, y in zip(epochs, epochs[1:])), "non advancing")
        prices = [[case, i] for i in range(n)]
        for block in BLOCKS:
            for arm in ("stock", "sliced"):
                i, parts = 0, []
                for r in read(f"clock/{block}/{arm}-{case}.csv"):
                    check(int(r["tick"]) == i and int(r["slice"]) == len(parts), r)
                    check(r["committed"] in ("true", "false"), r)
                    final = r["committed"] == "true"
                    check(float(r["epoch_s"]) == epochs[i + final], r)
                    check(int(r["elapsed_ns"]) > 0 and (arm == "sliced" or final), r)
                    parts.append(r["elapsed_ns"])
                    if final:
                        prices[i].append(" ".join(parts))
                        i, parts = i + 1, []
                check(i == n and not parts, (case, block, arm))
        writer.writerows(prices)
    return out.getvalue().encode()


def prices():
    data = (ROOT / "costs.csv").read_bytes()
    check(sha256(data).hexdigest() == "8a6f8697f5b29b4bd2c335ebeeb0e88468191766b9f1f4ed901450bb0dbf0fb5", "cost input")
    rows = list(csv.DictReader(StringIO(data.decode())))
    check(len(rows) == sum(CASES.values()), "calls")
    for case, n in CASES.items():
        ticks = [r for r in rows if r["case"] == case]
        check([int(t["tick"]) for t in ticks] == list(range(n)), case)
        for block in BLOCKS:
            stock = [[int(t[f"stock{block}"])] for t in ticks]
            sliced = [list(map(int, t[f"sliced{block}"].split())) for t in ticks]
            yield case, block, stock, sliced


if __name__ == "__main__":
    check(extract(Path(sys.argv[1])) == (ROOT / "costs.csv").read_bytes(), "projection differs")
    print("36 streams matched")

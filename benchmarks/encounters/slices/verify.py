"""Compare state, exact clocks, event batches and work at every publication."""
import csv
import hashlib
import sys
from pathlib import Path

if not __debug__:
    raise RuntimeError("run the evidence checks with assertions enabled")

CASES = {"500": 181, "250": 181, "fly": 1200}
AUDIT = ("units", "yields", "retries", "loaded", "same_epoch", "bytes")


def rows(path, count):
    with path.open() as stream:
        data = list(csv.DictReader(stream))
    assert len(data) == count, path
    assert [int(x["tick"]) for x in data] == list(range(count)), path
    return data


def check(root, reference=None):
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(("case", "threads", "mode", "ticks", "final_epoch", "trace_sha256",
                  *AUDIT, "max_grants", "max_tick", "trials", "refinements", "casts", "batches"))
    for case, n in CASES.items():
        base = rows(root / f"4-stock-{case}.csv", n)
        shared = set(base[0]) - set(AUDIT)
        assert shared == set(("tick time_s trials refinements casts coupled_steps batches debris "
                              "edits hits parts_lost altitude_m surface_m_s status state events epoch").split())
        times = [1 / 60 if case != "fly" else 0] + [float(r["epoch"]) for r in base]
        assert all(a < b for a, b in zip(times, times[1:])), case
        trace = "tick,state\n" + "".join(f"{r['tick']},{r['state']}\n" for r in base)
        for workers in (1, 4):
            if reference:
                ref = reference / f"saturn-{workers}"
                assert trace == (ref / f"{case}-trace.csv").read_text(), (workers, case)
                for marker, source in zip(rows(ref / f"{case}-markers.csv", n), base):
                    assert float(marker["end_s"]) == float(source["epoch"])
                    assert marker["state"] == source["state"] and marker["limited"] == "false"
                for refrow, source in zip(rows(ref / f"{case}-work.csv", n), base):
                    del refrow["step_ms"]
                    assert refrow == {k: source[k] for k in refrow}, (workers, case, refrow)
            for mode in ("stock", "proof", "fine"):
                tested = rows(root / f"{workers}-{mode}-{case}.csv", n)
                assert tested[0].keys() == base[0].keys()
                for stock, result in zip(base, tested):
                    mismatch = [k for k in shared if result[k] != stock[k]]
                    assert not mismatch, (case, workers, mode, stock["tick"], mismatch)
                    units, yields, retries, loaded, same, size = (int(result[k]) for k in AUDIT)
                    if mode == "stock":
                        assert not any((units, yields, retries, loaded, same, size))
                    else:
                        assert yields == max(0, units - 1) // (1 if mode == "fine" else 32)
                        assert max(retries, loaded, same) <= yields
                        assert 0 < size < 65536
                sums = [sum(int(r[k]) for r in tested) for k in AUDIT[:-1]]
                if mode == "fine" and case != "fly":
                    assert all(x > 0 for x in sums), sums
                peak = max(tested, key=lambda r: int(r["yields"]))
                sizes = {r["bytes"] for r in tested}
                assert len(sizes) == 1
                counters = [sum(int(r[k]) for r in tested)
                            for k in ("trials", "refinements", "casts", "batches")]
                out.writerow((case, workers, mode, n, times[-1],
                              hashlib.sha256(trace.encode()).hexdigest(), *sums, sizes.pop(),
                              1 + int(peak["yields"]), peak["tick"], *counters))


if __name__ == "__main__":
    check(*map(Path, sys.argv[1:]))

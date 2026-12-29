"""Recheck material cuts, the timed series and telemetry against retained CSVs."""
import argparse
from pathlib import Path
import tempfile

from run import digest, rows, summarize, table


def verify(root):
    samples = rows(root, "samples")
    processes = rows(root, "process")
    assert len(samples) == 336 and len(processes) == 72
    assert all(int(r["seq"]) == i and r["exit"] == "0" for i, r in enumerate(processes))
    output = []
    for scene in sorted({p["scene"] for p in processes}):
        for engine in ("cpu", "metal"):
            selected = [p for p in processes if p["scene"] == scene and p["backend"] == engine]
            names = ("nodes", "bonds", "stats")
            hashes = set()
            for copies in ("1", "8"):
                runs = [p for p in selected if p["copies"] == copies]
                assert len(runs) == 6 and sum(int(p["first"]) for p in runs) == 3
                for p in runs:
                    folder = root / f"{p['repetition']}-{scene}-{copies}-{engine}"
                    hashes.add(tuple(digest(folder / (name + ".csv")) for name in names))
                    state = rows(folder, "stats")
                    wall = rows(folder, "wall")
                    sub = [s for s in samples if s["seq"] == p["seq"]]
                    assert len(wall) == len(sub) == len(state)-1
                    for sample, measured, actual in zip(sub, wall, state[1:]):
                        assert all(sample[k] == measured[k] for k in measured)
                        assert all(sample[k] == actual[k] for k in sample.keys() & actual.keys())
            assert len(hashes) == 1, (scene, engine, hashes)
            output.append(dict(scene=scene, backend=engine, copies_checked=len(selected),
                               **dict(zip(names, hashes.pop()))))
    with tempfile.TemporaryDirectory() as tmp:
        for name in ("samples", "process"):
            table(Path(tmp) / f"{name}.csv", rows(root, name))
        summarize(Path(tmp))
        assert rows(root, "cost") == rows(Path(tmp), "cost")
    return output


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("clocks", type=Path)
    cli.add_argument("hashes", type=Path)
    args = cli.parse_args()
    table(args.hashes, verify(args.clocks))

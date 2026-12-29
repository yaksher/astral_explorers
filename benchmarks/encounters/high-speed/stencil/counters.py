"""Decode trial diagnostics, independent of the clock comparison."""
from ast import literal_eval
from pathlib import Path
import sys
import zipfile

from analyze import CASES, WORK, read, require, save

PROFILE = "setup torque burn predict motion frame commit wear contact arcs".split()
ESTIMATE = "misses warm visits possible overflow empty".split()
ACTUAL = "misses direct warm rebuild_grids rebuild_ids fallback fallback_visits kept empty".split()


def series(path, tag):
    for line in path.read_text().splitlines():
        name, _, data = line.partition(",")
        if name == tag:
            yield literal_eval(data)


def main(root, out):
    out.mkdir(exist_ok=True, parents=True)
    baseline = read(WORK / "ticks.csv")
    little = read(WORK / "small.csv")
    phases, work = [], []
    for case in [*CASES, "small"]:
        labels = [(r["case"], r["tick"]) for r in
                  (little if case == "small" else baseline) if case == "small" or r["case"] == case]
        if case != "small":
            phase = root / "cached-profile" / (case + ".log")
            shadow = root / "grid-post" / (case + ".log")
            for (name, tick), cpu, grid in zip(labels, series(phase, "pieces"), series(shadow, "grid"),
                                                strict=True):
                phases.append(dict(case=name, tick=tick, **dict(zip(PROFILE, cpu, strict=True)),
                                   **dict(zip(ESTIMATE, grid, strict=True))))
        for n in (1, 4):
            p = root / "observation" / f"obs-{n}-{case}.csv"
            require(read(p) == read(root / "cold" / f"stock-{n}-{case}.csv"), p)
            log = root / "observation" / f"obs-{n}-{case}.log"
            for (name, tick), values in zip(labels, series(log, "tiles"), strict=True):
                row = dict(zip(ACTUAL, values, strict=True))
                work.append(dict(case=name, tick=tick, workers=n, **row,
                                 avoided=row["direct"] - row["fallback_visits"] - row["kept"]))
    save(out, "profile.csv", phases)
    save(out, "lists.csv", work)


if __name__ == "__main__":
    source = Path(sys.argv[1])
    main(zipfile.Path(source) if source.is_file() else source, Path(sys.argv[2]))

"""Balanced process comparisons. Run only in an approved idle window."""
from datetime import datetime, timezone
from itertools import permutations
from pathlib import Path
import random
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "work"))
from four import launch
from paired import CASES

SEED = 0x23FA57
PILOT = ("stock", "both", "stencil")
BLOCKS = {3: 12, 2: 60}


def schedule(arms):
    rng = random.Random(SEED)
    n = BLOCKS[len(arms)]
    orders = list(permutations(arms))
    cases = [*CASES, "small"]
    by_case = {}
    for case in cases:
        order = orders * (n // len(orders))
        rng.shuffle(order)
        by_case[case] = [tuple(arms), *order]
    for b in range(n + 1):
        rng.shuffle(cases)
        for case in cases:
            for arm in by_case[case][b]:
                yield b, case, arm


def main(out, root, *arms):
    if tuple(arms) not in (PILOT, ("stock", "both"), ("stock", "stencil")):
        raise ValueError(arms)
    out.mkdir(parents=True)
    ref = {}
    for block, case, arm in schedule(arms):
        stem = f"{block:02}-{case}-{arm}"
        print(datetime.now(timezone.utc).isoformat(), stem, flush=True)
        rows = launch(root / arm, out / (stem + ".csv"), case)
        if ref.setdefault(case, rows) != rows:
            raise ValueError(f"work or payload mismatch in {stem}")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]), *sys.argv[3:])

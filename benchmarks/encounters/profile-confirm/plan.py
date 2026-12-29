"""Frozen confirmation schedule and reducer. Never dispatch a compilation here."""
from pathlib import Path
import sys

here = Path(__file__).resolve().parent
sys.path.insert(0, str(here.parent / 'strike/spin'))
import run
import reduce

BLOCKS = 60
reduce.FIXED["fly"] = (633, 760)


def order():
    return "".join(f"{b:02}-{case}-{arm}\n" for b, case, arm in run.schedule(BLOCKS))


if __name__ == "__main__":
    action, *args = sys.argv[1:]
    if action == "order":
        print(order(), end="")
        sys.exit()
    assert order() == (here / "order.txt").read_text()
    if action == "clock":
        root = Path(args[0]).resolve()
        run.clock(root, root / 'series/clock', BLOCKS)
    elif action == "pack":
        reduce.pack(Path(args[0]), "series", BLOCKS)
    elif action == "read":
        reduce.reduce(Path(args[0]), BLOCKS, Path(args[1]))
    else:
        raise SystemExit("order | clock ROOT | pack ROOT | read ZIP OUT")

"""Expose the same physics-only test fixtures in an isolated release export."""
import sys
from pathlib import Path

root, pair, ground = map(Path, sys.argv[1:])
if (root / ".git").exists():
    raise SystemExit("Use an archive, not a live checkout")


def setup(source, name):
    text = source.read_text()
    start = text.index("fn " + name + "(")
    return "pub " + text[start:text.index("\n}", start) + 2] + "\n"


with (root / "src/flight.rs").open("a") as f:
    print(setup(pair, "scene"), setup(ground, "fixture"), sep="\n", file=f)
stock = (root / "examples/saturn_crash.rs").read_text()
digest = stock[stock.index("fn digest("):stock.index("#[test]")]
template = Path(__file__).with_name("small.rs").read_text()
(root / "examples/fast_work.rs").write_text(template.replace("// DIGEST", digest))
intercraft = root / "src/intercraft.rs"
text = intercraft.read_text()
gate = "    #[cfg(test)]\n    pub(super) fn reach("
if text.count(gate) != 1:
    raise ValueError("check the fixture extent helper")
intercraft.write_text(text.replace(gate, "    pub(super) fn reach("))

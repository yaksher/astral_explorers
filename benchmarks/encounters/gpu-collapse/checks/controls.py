"""Small local SI fixtures for the independent solver audit. No solver imports."""
from dataclasses import dataclass
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCENES = HERE / "scenes"


@dataclass(frozen=True)
class Case:
    name: str
    mode: str = "elastic"
    ticks: int = 1
    steps: tuple = (16, 32, 64)


CASES = [
    Case("simultaneous"), Case("simultaneous-centre-first"),
    Case("panel-hole"), Case("panel-bead"),
    Case("fast"), Case("offset"), Case("offset-flipped"), Case("unequal"),
    Case("self"), Case("tangent"), Case("near-miss"), Case("shallow"),
    Case("different-times", ticks=60, steps=(16,)),
    Case("separating"), Case("floor"), Case("return", ticks=16),
    Case("rest", ticks=60, steps=(16, 64)),
    Case("free-bond", ticks=12), Case("oscillator", ticks=6),
    Case("compress", "elastic", 4), Case("compress", "crush", 4),
    Case("tension", "crush", 2), Case("recontact", "brittle", 2),
]


def node(x, vx, *, y=0, vy=0, z=0, vz=0, m=1, r=0.5, craft=0, part=0):
    return craft, part, x, y, z, vx, vy, vz, m, r


def write(name, nodes, *, floor=False, gravity=0, bond=None):
    lines = [f"scene 1 {int(floor)} {gravity}"]
    for i, values in enumerate(nodes):
        lines.append(f"node {i} " + " ".join(map(str, values)))
    if bond:
        lines.append("bond 0 0 1 " + " ".join(map(str, bond)))
    (SCENES / f"{name}.scene").write_text("\n".join(lines) + "\n", encoding="ascii")


def generate():
    SCENES.mkdir(exist_ok=True)
    triple = [node(-2,100), node(0,0,craft=1), node(2,-100,craft=2)]
    write("simultaneous",triple)
    write("simultaneous-centre-first",[triple[1],triple[2],triple[0]])
    # Equilateral triangle in the yz plane. Only the nodes have collision radii.
    for name, aim in [("panel-hole", 0), ("panel-bead", .4)]:
        write(name, [node(-2.5, 500, y=aim, r=.04, m=.1),
                     node(0, 0, y=.4, r=.25, craft=1),
                     node(0, 0, y=-.2, z=.2 * 3**.5, r=.25, craft=1),
                     node(0, 0, y=-.2, z=-.2 * 3**.5, r=.25, craft=1)])
        with (SCENES / f"{name}.scene").open("a") as panel:
            for i, (a, b) in enumerate(((1, 2), (2, 3), (1, 3))):
                panel.write(f"bond {i} {a} {b} 125000 0.25 0.02 0.35 0.1\n")
    for name, delta in [("fast", 0), ("offset", 0.6), ("tangent", 1),
                        ("shallow", 0.999), ("near-miss", 1.001)]:
        pair = [node(-10, 10000), node(10, -10000, y=delta, craft=1)]
        write(name, pair)
        if name == "offset":
            write("offset-flipped", pair[::-1])
    write("unequal", [node(-2, 300, m=3), node(2, -100, craft=1)])
    write("self", [node(-2, 300, m=3), node(2, -100, part=1)])
    write("different-times", [node(-2.5, 10, r=.05), node(0, 0, y=-7.5, vy=10, r=.05, craft=1)])
    write("separating", [node(-.5, -3), node(.5, 5, craft=1)])
    write("floor", [node(0, 3, y=5, vy=-500, m=2, r=.125)], floor=True)
    write("return", [node(0, 0, y=.25, vy=1, r=.25)], floor=True, gravity=10)
    write("rest", [node(0, 0, y=.25, r=.25)], floor=True, gravity=10)
    write("free-bond", [node(0, 0, y=2, vy=2), node(1, 0, y=2, vy=2, m=3, part=1)],
          gravity=10, bond=(5000, .25, .02, .35, .1))
    for name, velocity, stiffness, damping in [
        ("oscillator", .5, 5000, 0), ("compress", 9, 125000, .1),
        ("tension", -60, 125000, 0), ("recontact", 100, 125000, 0),
    ]:
        write(name, [node(-.5, velocity, r=.125), node(.5, -velocity, r=.125, part=1)],
              bond=(stiffness, damping, .02, .35, .1))


if __name__ == "__main__":
    generate()

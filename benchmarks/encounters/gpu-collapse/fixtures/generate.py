"""Build bounded Metal v1 test inputs. All coordinates, rates and masses in SI."""
import argparse
from dataclasses import dataclass, replace
import csv
import math
from pathlib import Path

HERE = Path(__file__).resolve().parent


@dataclass(frozen=True)
class Node:
    craft: int
    part: int
    xyz: tuple
    v: tuple
    mass: float
    radius: float


@dataclass(frozen=True)
class Bond:
    a: int
    b: int
    k: float
    damping: float
    onset: float
    crush: float
    failure: float


class Scene:
    def __init__(self, floor=False, gravity=0.):
        self.floor = floor
        self.gravity = gravity
        self.nodes = []
        self.bonds = []

    def node(self, *args):
        self.nodes.append(Node(*args))
        return len(self.nodes) - 1

    def connect(self, a, b, omega=800., damping=.25, onset=.02, crush=.35, failure=.1):
        reduced = 1 / (1/self.nodes[a].mass + 1/self.nodes[b].mass)
        self.bonds.append(Bond(a, b, reduced*omega**2, damping, onset, crush, failure))

    def render(self):
        def line(*row):
            return " ".join(f"{s:.12g}" if isinstance(s, float) else str(s) for s in row)
        rows = [line("scene", 1, int(self.floor), self.gravity)]
        for i, n in enumerate(self.nodes):
            rows.append(line("node", i, n.craft, n.part, *n.xyz, *n.v, n.mass, n.radius))
        for i, b in enumerate(self.bonds):
            rows.append(line("bond", i, b.a, b.b, b.k, b.damping, b.onset, b.crush, b.failure))
        return "\n".join(rows) + "\n"


def controls():
    pair = Scene()
    pair.node(0, 0, (-1.25, 0., 0.), (250., 0., 0.), 1., .25)
    pair.node(1, 0, (0., 0., 0.), (0., 0., 0.), 3., .25)
    yield "pair", pair

    drop = Scene(True)
    drop.node(0, 0, (0., 1.25, 0.), (0., -250., 0.), 1., .25)
    yield "drop", drop

    for name, speed in [("bar", 4.), ("bar-crush", 80.), ("bar-snap", -200.)]:
        bar = Scene()
        bar.node(0, 0, (0., 0., 0.), (.75*speed, 0., 0.), 1., .1)
        bar.node(0, 1, (1., 0., 0.), (-.25*speed, 0., 0.), 3., .1)
        bar.connect(0, 1, omega=1000., damping=0.)
        yield name, bar

    ring = Scene(True)
    for y in (.25, 1.25):
        for i in range(6):
            t = i*math.tau/6
            ring.node(0, 0, (math.cos(t), y, math.sin(t)), (0., -80., 0.), 10., .2)
    for i in range(6):
        j = (i+1) % 6
        for a, b in [(i, j), (i+6, j+6), (i, i+6), (i, j+6)]:
            ring.connect(a, b)
    yield "ring", ring
    closed = Scene(True)
    closed.nodes = ring.nodes.copy()
    closed.bonds = ring.bonds.copy()
    for i in range(6):
        closed.connect((i+1)%6, i+6)
    for start in [0, 6]:
        for j in [2, 3, 4]:
            closed.connect(start, start+j)
    yield "ring-braced", closed

    # After tensile release the outer pair must become collision candidates.
    for bonded in [False, True]:
        falling = Scene(True)
        falling.node(0, 0, (0., 1.6, 0.), (0., -400., 0.), 1., .2)
        falling.node(0, 1, (0., 2.6, 0.), (0., -200., 0.), 1., .2)
        if bonded:
            falling.connect(0, 1, omega=1000., damping=0.)
        yield "release-return" if bonded else "open-return", falling

    # A centred normal ray and its shift to a triangular interstice.
    for centre in (False, True):
        panel = Scene()
        for x, y in [(0., 0.), (1., 0.), (.5, math.sqrt(3)/2)]:
            panel.node(0, 0, (x, y, 0.), STILL, 10., .30)
        for a, b in [(0, 1), (1, 2), (2, 0)]:
            panel.connect(a, b)
        aim = (.5, math.sqrt(3)/6) if centre else (0., 0.)
        panel.node(1, 0, (*aim, 2.), (0., 0., -500.), 1., .2)
        yield "panel-gap" if centre else "panel-node", panel


def write(folder, cases):
    folder.mkdir(parents=True, exist_ok=True)
    for name, scene in cases:
        path = folder / f"{name}.scene"
        data = scene.render().encode("ascii")
        if not path.exists() or path.read_bytes() != data:
            path.write_bytes(data)


def inventory():
    with (HERE / "saturn.csv").open() as source:
        return [{k: v if k == "name" else float(v) for k, v in row.items()}
                for row in csv.DictReader(source)]


PARTS = inventory()
LEVELS = {"coarse": (4, (2, 3, 5), 4), "fine": (6, (4, 5, 8), 6)}
TANKS = (8, 12, 15)
STILL = (0., 0., 0.)


def saturn(level, *, lock_cores=True):
    """One pad-relative network. The fairing surrounds slots 0–5."""
    sides, layers, fairing_steps = LEVELS[level]
    body = Scene()
    links = []
    core_braces = []
    rings = {}

    def join(a, b):
        # The endpoints are ordered only for uniqueness and reproducible output.
        links.append(tuple(sorted((a, b))))

    def hoop(slot, y, reach, mass, phase=0., core=0.):
        ids = []
        for i in range(sides):
            angle = (i+phase)*math.tau/sides
            xyz = (reach*math.cos(angle), y, reach*math.sin(angle))
            ids.append(body.node(0, slot, xyz, STILL, (mass-core)/sides,
                                 reach*(.24/.76) if core else reach*.37))
        for i in range(sides):
            join(ids[i], ids[(i+1)%sides])
        if core:
            hub = body.node(0, slot, (0., y, 0.), STILL, core, reach*.45)
            for j in ids:
                join(hub, j)
        else:
            for i in range(sides//2):
                join(ids[i], ids[i+sides//2])
        return ids

    def brace(a, b):
        for i in range(sides):
            for shift in (-1, 0, 1):
                join(a[i], b[(i+shift)%sides])

    stations_by_slot = {}
    for slot, p in enumerate(PARTS[:17]):
        radius = (p["top"] + p["bottom"])/4
        liquids = p["fuel"]+p["oxidizer"]+p["local"]
        wet = p["dry"]+liquids
        if slot in TANKS:
            count = layers[TANKS.index(slot)]
            # Exact second moments of a cylindrical wall plus uniform liquid.
            reach = radius*.76
            outer = (p["dry"]+.5*liquids)/.76**2
            assert p["dry"] < outer < wet
            pitch = p["height"]/math.sqrt(count*count-1)
            stations = []
            for j in range(count):
                y = p["y"] + (.5*(count-1)-j)*pitch
                stations.append(hoop(slot, y, reach, wet/count, .5*(j%2), (wet-outer)/count))
                if j:
                    brace(stations[j-1], stations[j])
                    # Each hub immediately follows its hoop. Radial spokes
                    # alone allow the whole center column to slide axially
                    # at first order. Brace both directions symmetrically.
                    above, below = stations[j-1], stations[j]
                    top, bottom = above[-1]+1, below[-1]+1
                    join(top, bottom)
                    if lock_cores:
                        core_braces.extend((top, i) for i in below)
                        core_braces.extend((i, bottom) for i in above)
            rings[slot] = stations[0], stations[-1]
            stations_by_slot[slot] = stations
        else:
            ring = hoop(slot, p["y"], radius/math.sqrt(2), wet-p["shell"])
            rings[slot] = ring, ring
    for i in range(16):
        brace(rings[i][1], rings[i+1][0])

    # Attach a separate shoulder, barrel, taper and pole to the permanent ring.
    shell = PARTS[6]
    base = shell["y"] + shell["height"]/2
    barrel, nose = shell["barrel"], shell["nose"]
    def skin(z):
        blend = min(.5*barrel, max(.25, 3.5*(shell["radius"]-shell["top"]/2)))
        f = min(1., z/blend)
        r = shell["top"]/2+(shell["radius"]-shell["top"]/2)*f*f*(3-2*f)
        return r*(1.-max(0., (z-barrel)/nose)**2)

    # Distribute shell mass by conical strip area, not by node count.
    bands = [j*barrel/(fairing_steps-1) for j in range(fairing_steps)]
    bands += [barrel+.65*nose, barrel+nose]
    areas = [math.pi*(skin(a)+skin(b))*math.hypot(b-a, skin(b)-skin(a))
             for a, b in zip(bands, bands[1:])]
    last = rings[6][0]
    for j, area in enumerate(areas):
        m = shell["shell"]*area/sum(areas)
        if j == len(areas)-1:
            pole = body.node(0, 6, (0., base+barrel+nose-.75, 0.), STILL, m, .75)
            for k in last:
                join(k, pole)
        else:
            z = .5*(bands[j]+bands[j+1])
            new = hoop(6, base+z, .85*skin(z), m, .5*(j%2))
            brace(last, new)
            last = new

    # Four distinct fin slots, each rooted at two successive S-IC stations.
    for slot in range(17, 21):
        p = PARTS[slot]
        loc = (p["x"], p["y"], p["z"])
        tip = body.node(0, slot, loc, STILL, p["dry"], .55)
        for station in stations_by_slot[15][-2:]:
            for root in sorted(station, key=lambda i: math.dist(loc, body.nodes[i].xyz))[:2]:
                join(tip, root)

    # Leave clearance between every pair, including bonded neighbors.
    for i, n in enumerate(body.nodes):
        nearest = min(math.dist(n.xyz, other.xyz) for j, other in enumerate(body.nodes) if j != i)
        body.nodes[i] = replace(n, radius=min(n.radius, .42*nearest))

    # Apportion each installed impact-work rating over incident half links.
    # Limit frequencies for an explicit solver; this is a proxy calibration.
    # Keep the original single-ship face edge IDs in both versions.
    links = sorted(links) + core_braces
    assert len(set(links)) == len(links)
    counts = [0]*len(PARTS)
    for pair in links:
        for i in pair:
            counts[body.nodes[i].part] += 1
    for a, b in links:
        na, nb = body.nodes[a], body.nodes[b]
        p, q = PARTS[na.part], PARTS[nb.part]
        length = math.dist(na.xyz, nb.xyz)
        reduced = 1/(1/na.mass + 1/nb.mass)
        seam = na.part != nb.part
        failure = .07*max(p["mount"], q["mount"]) if seam else .16
        work = p["impact"]/counts[na.part] + q["impact"]/counts[nb.part]
        omega = math.sqrt(2*work/reduced)/(failure*length)
        travel = p["crush"]/p["height"] if p["crush"] else .3
        crush = .10 if seam else max(.10, min(.45, travel))
        body.connect(a, b, min(950., max(500., omega)), .25, .02, crush, failure)
    return body


def vehicle(body, level, speed, offset):
    scene = Scene(True, 9.81)
    floor = min(n.xyz[1]-n.radius for n in body.nodes)
    crown = max(n.xyz[1]+n.radius for n in body.nodes)
    for craft in (0, 1):
        start = len(scene.nodes)
        angle = math.pi/LEVELS[level][0] if offset and craft else 0.
        c, s = math.cos(angle), math.sin(angle)
        for n in body.nodes:
            x, y, z = n.xyz
            if craft:
                xyz = (x*c-z*s+offset, 2*crown-floor+1-y, -x*s-z*c)
                v = (0., -speed, 0.)
            else:
                xyz = (x, y-floor, z)
                v = STILL
            scene.nodes.append(replace(n, craft=craft, xyz=xyz, v=v))
        for edge in body.bonds:
            scene.bonds.append(replace(edge, a=start+edge.a, b=start+edge.b))
    return scene


def vehicles(*, lock_cores=True):
    for level in LEVELS:
        body = saturn(level, lock_cores=lock_cores)
        for label, offset in [("head", 0.), ("offset", 1.1)]:
            for speed in (250, 500):
                yield f"saturn-{level}-{label}-{speed}", vehicle(body, level, speed, offset)


def probes(*, lock_cores=True):
    # Hold the ray fixed in S-IC coordinates while changing resolution only.
    for level in LEVELS:
        body = saturn(level, lock_cores=lock_cores)
        body.node(1, 0, (8., PARTS[15]["y"]+2.25, 0.), (-500., 0., 0.), 5., .25)
        yield f"saturn-{level}-probe", body


def separation():
    body = saturn("coarse")
    upper = [PARTS[n.part]["stage"] < 3 for n in body.nodes]
    body.bonds = [b for b in body.bonds if upper[b.a] == upper[b.b]]
    for i, n in enumerate(body.nodes):
        x, y, z = n.xyz
        if upper[i]:
            body.nodes[i] = replace(n, xyz=(x, y+1., z), v=(0., 2., 0.))
    return body


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--legacy-dir", type=Path, help="Recreate only the early unbraced ship runs here")
    args = parser.parse_args()
    if args.legacy_dir is not None:
        if args.legacy_dir.resolve() == (HERE/"generated").resolve():
            parser.error("Use a separate folder for legacy inputs")
        write(args.legacy_dir, vehicles(lock_cores=False))
        write(args.legacy_dir, probes(lock_cores=False))
    else:
        write(HERE/"generated", controls())
        write(HERE/"generated", [("separation", separation())])
        write(HERE/"generated", vehicles())
        write(HERE/"generated", probes())

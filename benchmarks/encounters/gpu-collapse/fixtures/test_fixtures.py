"""Run with python3 -B test_fixtures.py. No solver or graphics stack needed."""
from collections import Counter
from itertools import combinations
from math import dist, fsum, hypot, isfinite, isinf, pi, sqrt
import csv
import unittest

from generate import (HERE, LEVELS, PARTS, TANKS, Bond, Node, Scene, controls,
                      probes, saturn, separation, vehicles)
from measure import coverage, first_hit, intersections, inventory, moments


def load(name):
    lines = (HERE / "generated" / (name+".scene")).read_text(encoding="ascii").splitlines()
    magic, version, floor, gravity = lines[0].split()
    assert (magic, version) == ("scene", "1") and floor in ("0", "1")
    scene = Scene(bool(int(floor)), float(gravity))
    for row in lines[1:]:
        kind, index, a, b, *args = row.split()
        values = list(map(float, args))
        assert all(map(isfinite, values))
        if kind == "node":
            assert not scene.bonds and int(index) == len(scene.nodes) and len(values) == 8
            scene.nodes.append(Node(int(a), int(b), tuple(values[:3]), tuple(values[3:6]), *values[6:]))
        else:
            assert kind == "bond" and int(index) == len(scene.bonds) and len(values) == 5
            scene.bonds.append(Bond(int(a), int(b), *values))
    return scene


def components(scene):
    links = [set() for n in scene.nodes]
    for e in scene.bonds:
        links[e.a].add(e.b)
        links[e.b].add(e.a)
    todo = set(range(len(links)))
    groups = []
    while todo:
        stack = [todo.pop()]
        group = set()
        while stack:
            i = stack.pop()
            group.add(i)
            new = links[i] & todo
            stack.extend(new)
            todo -= new
        groups.append(group)
    return groups


def rank(scene):
    # Sparse elimination on gradients of half squared bond lengths.
    # At these metre scales, discard pivots below 1e-8 m.
    basis = {}
    for b in scene.bonds:
        row = {}
        for j in range(3):
            d = scene.nodes[b.a].xyz[j] - scene.nodes[b.b].xyz[j]
            row[3*b.a+j], row[3*b.b+j] = d, -d
        for i, vector in basis.items():
            scale = row.get(i, 0.)
            if abs(scale) > 1e-10:
                for j, x in vector.items():
                    row[j] = row.get(j, 0.) - scale*x
        pivot = max(row, key=lambda i: abs(row[i]))
        if abs(row[pivot]) > 1e-8:
            basis[pivot] = {j: x/row[pivot] for j, x in row.items() if abs(x) > 1e-10}
    return len(basis)


class Fixtures(unittest.TestCase):
    def test_scene_contract(self):
        cases = dict([*controls(), *vehicles(), *probes(), ("separation", separation())])
        self.assertEqual(set(cases), {p.stem for p in (HERE/"generated").glob("*.scene")})
        for name, expected in cases.items():
            with self.subTest(name=name):
                s = load(name)
                self.assertEqual(expected.render(), s.render())
                self.assertLessEqual(len(s.nodes), 512)
                self.assertLessEqual(len(s.bonds), 4096)
                degree = Counter()
                pairs = set()
                for n in s.nodes:
                    self.assertGreater(min(n.mass, n.radius), 0.)
                    self.assertGreaterEqual(min(n.craft, n.part), 0)
                    if s.floor:
                        self.assertGreaterEqual(n.xyz[1]+1e-9, n.radius)
                for a, b in combinations(s.nodes, 2):
                    self.assertGreater(dist(a.xyz, b.xyz), a.radius+b.radius)
                for e in s.bonds:
                    pair = tuple(sorted([e.a, e.b]))
                    self.assertNotIn(pair, pairs)
                    self.assertTrue(0 <= pair[0] < pair[1] < len(s.nodes))
                    pairs.add(pair)
                    degree.update(pair)
                    a, b = s.nodes[e.a], s.nodes[e.b]
                    self.assertEqual(a.craft, b.craft)
                    self.assertTrue(0 < e.onset < e.failure < 1)
                    self.assertTrue(0 < e.crush < 1 and 0 <= e.damping < 1)
                    self.assertTrue(499.99 < sqrt(e.k*(1/a.mass+1/b.mass)) < 2000.)
                self.assertLessEqual(max(degree.values(), default=0), 48)

    def test_inventory(self):
        self.assertEqual(len(PARTS), 21)
        self.assertEqual([PARTS[i]["name"] for i in TANKS], ["SIVB", "SII", "SIC"])
        with (HERE/"allocation.csv").open() as f:
            saved = list(csv.DictReader(f))
        for level in LEVELS:
            body = saturn(level)
            rows = list(inventory(level, body.nodes))
            actual = [r for r in saved if r["level"] == level]
            self.assertEqual(len(actual), len(rows))
            for original, row in zip(actual, rows):
                for k, v in row.items():
                    if k.endswith("_kg"):
                        self.assertAlmostEqual(float(original[k]), v, places=8)
                    else:
                        self.assertEqual(original[k], str(v))
            self.assertAlmostEqual(fsum(n.mass for n in body.nodes), 2724443.7593767643, places=6)
            for row in rows:
                self.assertAlmostEqual(row["wet_kg"], sum(row[k+"_kg"] for k in
                                        ("dry", "fuel", "oxidizer", "local")), places=8)
            for slot, p in enumerate(PARTS):
                nodes = [r for r in rows if r["part"] == slot]
                for k in ("dry", "fuel", "oxidizer", "local"):
                    self.assertAlmostEqual(sum(r[k+"_kg"] for r in nodes), p[k], places=7)

    def test_tank_inertia(self):
        for level in LEVELS:
            body = saturn(level)
            for slot in TANKS:
                p = PARTS[slot]
                mo = moments([n for n in body.nodes if n.part == slot])
                wet = p["dry"]+p["fuel"]+p["oxidizer"]
                polar = (p["dry"]+.5*(wet-p["dry"]))*(p["top"]/2)**2
                transverse = polar/2 + wet*p["height"]**2/12
                self.assertAlmostEqual(mo["cy"], p["y"], places=10)
                for key, reference in [("Ixx", transverse), ("Iyy", polar), ("Izz", transverse)]:
                    self.assertAlmostEqual(mo[key]/reference, 1., places=11)
                for key in ("Ixy", "Ixz", "Iyz"):
                    self.assertLess(abs(mo[key]), 1e-7)

    def test_rigidity(self):
        for level in LEVELS:
            body = saturn(level)
            original = saturn(level, lock_cores=False)
            self.assertEqual(body.nodes, original.nodes)
            self.assertEqual(body.bonds[:len(original.bonds)], original.bonds)
            self.assertEqual(rank(original), 3*len(body.nodes)-9)
            self.assertEqual(rank(body), 3*len(body.nodes)-6)

    def test_vehicle(self):
        for name, _ in vehicles():
            s = load(name)
            groups = components(s)
            self.assertEqual(len(groups), 2)
            for group in groups:
                self.assertEqual({s.nodes[i].part for i in group}, set(range(21)))
                self.assertEqual(len({s.nodes[i].craft for i in group}), 1)
                self.assertAlmostEqual(fsum(s.nodes[i].mass for i in group), 2724443.7593767643, delta=.001)
            # No shortcuts around any part or any of the four radial roots.
            seams = {tuple(sorted([s.nodes[b.a].part, s.nodes[b.b].part]))
                     for b in s.bonds if s.nodes[b.a].part != s.nodes[b.b].part}
            self.assertEqual(seams, {(i, i+1) for i in range(16)} | {(15, i) for i in range(17, 21)})
            speed = int(name.split("-")[-1])
            t, i, j = intersections(s)
            self.assertEqual([s.nodes[i].part, s.nodes[j].part], [6, 6])
            offset = 1.1 if "offset" in name else 0.
            self.assertAlmostEqual(t, (2.5-sqrt(1.5**2-offset**2))/speed, places=9)

    def test_separation(self):
        s = load("separation")
        groups = [{s.nodes[i].part for i in group} for group in components(s)]
        self.assertCountEqual(groups, [set(range(14)), set(range(14, 21))])
        self.assertEqual({n.v[1] for n in s.nodes if n.part < 14}, {2.})
        self.assertEqual({n.v[1] for n in s.nodes if n.part >= 14}, {0.})

    def test_analytic(self):
        self.assertAlmostEqual(first_hit(*load("pair").nodes), .003)
        n, = load("drop").nodes
        self.assertAlmostEqual((n.xyz[1]-n.radius)/-n.v[1], .004)
        for name, amplitude in [("bar", .004), ("bar-crush", .08), ("bar-snap", .2)]:
            s = load(name)
            a, b = s.nodes
            e, = s.bonds
            omega = sqrt(e.k*(1/a.mass+1/b.mass))
            self.assertEqual(omega, 1000.)
            self.assertAlmostEqual(abs(a.v[0]-b.v[0])/omega, amplitude)
            self.assertAlmostEqual(a.mass*a.v[0]+b.mass*b.v[0], 0.)
        self.assertEqual(rank(load("ring-braced")), 3*12-6)
        self.assertLess(rank(load("ring")), 3*12-6)
        falling, released = load("release-return"), load("open-return")
        self.assertEqual(falling.nodes, released.nodes)
        self.assertTrue(falling.bonds and not released.bonds)
        # Undamped extension hits .1 m at pi/6 radians, before ground.
        self.assertLess(pi/6000, (1.6-.2)/400)

    def test_coverage(self):
        self.assertAlmostEqual(intersections(load("panel-node"))[0], .003)
        self.assertTrue(isinf(intersections(load("panel-gap"))[0]))
        coarse = load("saturn-coarse-probe")
        self.assertTrue(isinf(intersections(coarse)[0]))
        p = coarse.nodes[-1]
        clearance = min(hypot(p.xyz[1]-n.xyz[1], p.xyz[2]-n.xyz[2])-n.radius-p.radius
                        for n in coarse.nodes[:-1])
        self.assertAlmostEqual(clearance, .39467936)
        fine = load("saturn-fine-probe")
        t, i, j = intersections(fine)
        self.assertAlmostEqual(t, .0122905511231, places=10)
        self.assertEqual((i, j, fine.nodes[i].part), (168, 244, 15))

    def test_panel_face(self):
        s = load("saturn-coarse-probe")
        p = s.nodes[127]
        self.assertEqual(p.v, (-500., 0., 0.))
        for ids, edges in [((87, 85, 82), (387, 371, 373)),
                           ((89, 83, 84), (380, 376, 384))]:
            for j, index in enumerate(edges):
                e = s.bonds[index]
                self.assertEqual({e.a, e.b}, {ids[j], ids[(j+1)%3]})
            a, b, c = (s.nodes[i].xyz for i in ids)
            # Outward normal in the shot plane. The upper edge spans z=0.
            nx = (b[1]-a[1])*(c[2]-b[2])
            ny = (a[0]-b[0])*(c[2]-b[2])
            self.assertGreater(nx*a[0], 0.)
            self.assertGreater(ny, 0.)
            if nx > 0:
                # First face touch against the uninflated triangle. Verify
                # the foot lies inside it instead of on a vertex or edge.
                length = hypot(nx, ny)
                t = ((p.xyz[0]-a[0])*nx + (p.xyz[1]-a[1])*ny - p.radius*length)/(-p.v[0]*nx)
                self.assertAlmostEqual(t, .00852681164, places=10)
                y = p.xyz[1] - p.radius*ny/length
                self.assertTrue(a[1] < y < b[1] and b[2] < 0 < c[2])

    def test_saved_gaps(self):
        with (HERE/"gaps.csv").open() as f:
            saved = {(r["level"], int(r["slot"])): r for r in csv.DictReader(f)}
        self.assertEqual(len(saved), 8)
        for level in LEVELS:
            nodes = saturn(level).nodes
            for part in (6, *TANKS):
                row = saved[level, part]
                actual = coverage(level, nodes, part)
                for k in ("diameters", "gap250mm", "gap750mm"):
                    self.assertEqual(int(row[k]), actual[k])
                for k in ("max_pass_radius_m", "max_surface_gap_m"):
                    self.assertAlmostEqual(float(row[k]), actual[k], places=9)


if __name__ == "__main__":
    unittest.main()

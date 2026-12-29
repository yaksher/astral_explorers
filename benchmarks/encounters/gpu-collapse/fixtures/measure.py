"""Static geometry and budget checks only. No integration or contact response."""
from collections import Counter
import csv
from itertools import combinations
from math import cos, dist, fsum, hypot, pi, sin, sqrt

from generate import HERE, LEVELS, PARTS, TANKS, saturn


def write(name, rows):
    with (HERE / name).open("w") as stream:
        out = csv.DictWriter(stream, fieldnames=rows[0], lineterminator="\n")
        out.writeheader()
        out.writerows(rows)


def inventory(level, nodes):
    # Dry tank walls live on the outer nodes. Liquid fills all the hubs and
    # the remainder of each hoop. No independent liquid degrees of freedom.
    def wall(n):
        return n.part in TANKS and hypot(n.xyz[0], n.xyz[2]) > 0.
    counts = Counter(n.part for n in nodes if wall(n))
    for i, n in enumerate(nodes):
        p = PARTS[n.part]
        species = ("fuel", "oxidizer", "local")
        fill = sum(p[k] for k in species)
        if n.part in TANKS:
            dry = p["dry"]/counts[n.part] if wall(n) else 0.
        else:
            dry = n.mass*p["dry"]/(p["dry"]+fill)
        fraction = (n.mass-dry)/fill if fill else 0.
        yield dict(level=level, node=i, part=n.part, name=p["name"], dry_kg=dry,
                   **{k+"_kg": fraction*p[k] for k in species}, wet_kg=n.mass)


def moments(nodes):
    m = fsum(n.mass for n in nodes)
    center = [fsum(n.mass*n.xyz[j] for n in nodes)/m for j in range(3)]
    def product(i, j):
        return fsum(n.mass*(n.xyz[i]-center[i])*(n.xyz[j]-center[j]) for n in nodes)
    x, y, z = [product(i, i) for i in range(3)]
    return dict(kg=m, cx=center[0], cy=center[1], cz=center[2],
                Ixx=y+z, Iyy=x+z, Izz=x+y, Ixy=-product(0, 1),
                Ixz=-product(0, 2), Iyz=-product(1, 2))


def first_hit(a, b):
    # Straight-line relative sweep against a sphere. Initial overlap is
    # checked separately. Discriminant test remains valid for oblique aim.
    x = [u-v for u, v in zip(a.xyz, b.xyz)]
    v = [u-w for u, w in zip(a.v, b.v)]
    speed2 = fsum(u*u for u in v)
    approach = -fsum(u*w for u, w in zip(x, v))
    outside = fsum(u*u for u in x)-(a.radius+b.radius)**2
    disc = approach*approach-speed2*outside
    return outside/(approach+sqrt(disc)) if approach > 0. and disc >= 0. else float("inf")


def intersections(scene):
    return min((first_hit(a, b), i, j) for i, a in enumerate(scene.nodes)
               for j, b in enumerate(scene.nodes) if a.craft < b.craft)


def profile(slot, fraction):
    p = PARTS[slot]
    if slot in TANKS:
        return p["y"] + p["height"]*(fraction-.5), p["top"]*.5
    # Stock fairing's shoulder, barrel, and quadratic nose, measured
    # relative to the ring socket, following src/craft/fairing.rs.
    z = (p["barrel"]+p["nose"])*fraction
    blend = min(.5*p["barrel"], max(.25, 3.5*(p["radius"]-p["top"]/2)))
    t = min(1., z/blend)
    r = p["top"]/2+(p["radius"]-p["top"]/2)*t*t*(3-2*t)
    return p["y"]+p["height"]/2+z, r*(1.-max(0., (z-p["barrel"])/p["nose"])**2)


def coverage(level, nodes, slot):
    # 96 axial bins and 72 diameters, 144 surface points per height.
    # For each height, process all near spheres, stopping only once their
    # axial distance alone exceeds the current clearance upper bound.
    gaps, surface = [], []
    for j in range(96):
        y, r = profile(slot, (j+.5)/96)
        ordered = sorted(nodes, key=lambda n: abs(y-n.xyz[1])-n.radius)
        for k in range(72):
            angle = pi*k/72
            c, s = cos(angle), sin(angle)
            left = right = ray = float("inf")
            for n in ordered:
                x, ny, z = n.xyz
                if abs(y-ny)-n.radius > max(left, right, ray):
                    break
                # Distance to the entire diameter line, including both skins.
                ray = min(ray, hypot(y-ny, s*x-c*z)-n.radius)
                left = min(left, dist(n.xyz, (c*r, y, s*r))-n.radius)
                right = min(right, dist(n.xyz, (-c*r, y, -s*r))-n.radius)
            gaps.append((ray, y, k*2.5))
            surface.extend((left, right))
    radius, y, angle = max(gaps)
    return dict(level=level, slot=slot, name=PARTS[slot]["name"], diameters=len(gaps),
                gap250mm=sum(d > .25 for d, _, _ in gaps),
                gap750mm=sum(d > .75 for d, _, _ in gaps),
                max_pass_radius_m=radius, y_m=y, azimuth_deg=angle,
                max_surface_gap_m=max(surface))


def main():
    mass_rows, audit, gaps = [], [], []
    for level in LEVELS:
        s = saturn(level)
        mass_rows.extend(inventory(level, s.nodes))
        degree = Counter(i for b in s.bonds for i in [b.a, b.b])
        frequencies = [sqrt(b.k*(1/s.nodes[b.a].mass+1/s.nodes[b.b].mass)) for b in s.bonds]
        nearest = min(dist(a.xyz, b.xyz)-a.radius-b.radius for a, b in combinations(s.nodes, 2))
        audit.append(dict(level=level, nodes=len(s.nodes), bonds=len(s.bonds),
                          max_degree=max(degree.values()), min_clearance_m=nearest,
                          min_omega=min(frequencies), max_omega=max(frequencies),
                          min_clamped=sum(w < 500.000001 for w in frequencies),
                          **moments(s.nodes)))
        gaps.extend(coverage(level, s.nodes, slot) for slot in (6, *TANKS))
    write("allocation.csv", mass_rows)
    write("geometry.csv", audit)
    write("gaps.csv", gaps)


if __name__ == "__main__":
    main()

"""Independent SI controls. Exact linear flight, impulse response and axial mode."""
from dataclasses import dataclass
from math import dist, fsum, hypot, sqrt


def plus(a, b):
    return tuple(x + y for x, y in zip(a, b, strict=True))


def minus(a, b):
    return tuple(x - y for x, y in zip(a, b, strict=True))


def times(s, a):
    return tuple(s * x for x in a)


def dot(a, b):
    return fsum(x * y for x, y in zip(a, b, strict=True))


def cross(a, b):
    x, y, z = a
    u, v, w = b
    return y*w - z*v, z*u - x*w, x*v - y*u


def total(vectors):
    return tuple(map(fsum, zip(*vectors, strict=True)))


@dataclass(frozen=True)
class Node:
    craft: int
    part: int
    pos: tuple
    vel: tuple
    mass: float
    radius: float

    def coast(self, t):
        return plus(self.pos, times(t, self.vel))


@dataclass(frozen=True)
class Bond:
    a: int
    b: int
    k: float
    damping: float
    onset: float
    crush: float
    failure: float


@dataclass(frozen=True)
class Scene:
    floor: bool
    gravity: float
    nodes: list
    bonds: list


def load_scene(path):
    nodes, bonds = [], []
    for line in path.read_text().splitlines():
        fields = line.split('#')[0].split()
        if not fields:
            continue
        kind, index, *data = fields
        if kind == 'scene' and index == '1':
            floor, gravity = bool(int(data[0])), float(data[1])
        elif kind == 'node' and int(index) == len(nodes):
            values = list(map(float, data[2:]))
            nodes.append(Node(int(data[0]), int(data[1]), tuple(values[:3]),
                              tuple(values[3:6]), *values[6:]))
        elif kind == 'bond' and int(index) == len(bonds):
            bonds.append(Bond(int(data[0]), int(data[1]), *map(float, data[2:])))
        else:
            raise ValueError(line)
    return Scene(floor, gravity, nodes, bonds)


@dataclass(frozen=True)
class Hit:
    time: float
    normal: tuple
    vn: float
    impulse: float


def first_contact(a, b, limit):
    """First positive-impulse hit on a straight free segment, excluding tangency."""
    if b is None:
        if a.vel[1] >= 0:
            return None
        t = (a.radius - a.pos[1]) / a.vel[1]
        if 0 <= t <= limit:
            return Hit(t, (0, 1, 0), a.vel[1], -a.mass*a.vel[1])
        return None

    delta = minus(a.pos, b.pos)
    velocity = minus(a.vel, b.vel)
    speed = hypot(*velocity)
    if not speed:
        return None
    direction = times(1/speed, velocity)
    closest = -dot(delta, direction)
    impact_parameter = hypot(*cross(delta, direction))
    radius = a.radius + b.radius
    if closest <= 0 or impact_parameter >= radius:
        return None
    chord = sqrt((radius-impact_parameter)*(radius+impact_parameter))
    t = (closest-chord)/speed
    if not 0 <= t <= limit:
        return None
    normal = times(1/radius, plus(delta, times(t, velocity)))
    vn = dot(velocity, normal)
    return Hit(t, normal, vn, -vn/(1/a.mass + 1/b.mass))


def oscillator(scene, t, h):
    """Complex normal-mode solution of the undamped two-node backward Euler step."""
    a, b = scene.nodes
    frequency = sqrt(scene.bonds[0].k*(1/a.mass + 1/b.mass))
    rate = b.vel[0] - a.vel[0]
    z = rate * (1 - 1j*h*frequency)**(-round(t/h))
    return dist(a.pos, b.pos) + z.imag/frequency, z.real


def dynamics(nodes, gravity):
    p = [times(n.mass, n.vel) for n in nodes]
    linear = total(p)
    angular = total(cross(n.pos, m) for n, m in zip(nodes, p))
    kinetic = fsum(.5 * dot(n.vel, m) for n, m in zip(nodes, p))
    potential = gravity * fsum(n.mass * n.pos[1] for n in nodes)
    return linear, angular, kinetic, potential


def compression_reference(scene, mode, h, count):
    """1-D reduction for a free damped pair. Eliminate COM and solve one scalar
    endpoint force balance. Account separately for viscous loss, backward Euler
    numerical damping and work of the permanent set at the fixed endpoint.
    """
    a, b = scene.nodes
    bond, = scene.bonds
    mass = 1/(1/a.mass + 1/b.mass)
    viscous = 2*bond.damping*sqrt(bond.k*mass)
    length = rest = original = dist(a.pos,b.pos)
    rate = b.vel[0] - a.vel[0]
    plastic = physical = numerical = 0.
    for _ in range(count):
        extension = length - rest
        new_rate = (mass*rate - h*bond.k*extension)/(mass + h*viscous + h*h*bond.k)
        length += h*new_rate
        physical += viscous*h*new_rate**2
        numerical += .5*(mass*(new_rate-rate)**2 + bond.k*(h*new_rate)**2)
        rate = new_rate
        if mode == "crush":
            flow = min(rest - original*(1-bond.crush), max(0.,rest-length-original*bond.onset))
            plastic += bond.k*flow*(rest-length-.5*flow)
            rest -= flow
        yield length, rate, rest, plastic, physical, numerical

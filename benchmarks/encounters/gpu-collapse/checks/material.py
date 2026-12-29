"""Continuous axial references, independent of substeps and output files."""
from math import asin, dist, atan2, cos, exp, log1p, sin, sqrt
from controls import SCENES
from reference import load_scene


def parameters(name):
    scene = load_scene(SCENES / (name+".scene"))
    a, b = scene.nodes
    link, = scene.bonds
    mass = 1/(1/a.mass + 1/b.mass)
    length = dist(a.pos,b.pos)
    return link, length, abs(b.vel[0]-a.vel[0]), sqrt(link.k/mass), a.radius+b.radius


def permanent_set():
    link, length, speed, omega, _ = parameters("compress")
    onset = link.onset*length
    alpha = link.damping*omega
    wd = sqrt(omega**2-alpha**2)

    def compression(t):
        return speed*exp(-alpha*t)*sin(wd*t)/wd

    # The free elastic branch is monotone up to its first displacement peak.
    lo, hi = 0., atan2(wd,alpha)/wd
    assert compression(hi) > onset
    for _ in range(64):
        mid = (lo+hi)/2
        if compression(mid) < onset:
            lo = mid
        else:
            hi = mid
    vy = speed*exp(-alpha*hi)*cos(wd*hi)-alpha*onset
    # On the plateau v' + 2 alpha v = -omega² onset until v reaches zero.
    terminal = omega**2*onset/(2*alpha)
    duration = log1p(vy/terminal)/(2*alpha)
    shortening = vy/(2*alpha)-terminal*duration
    assert 0 < shortening < link.crush*length
    assert link.onset < link.failure
    return dict(onset_s=hi, peak_s=hi+duration, shortening_m=shortening,
                plastic_j=link.k*onset*shortening)


def fracture(name):
    link, length, speed, omega, diameter = parameters(name)
    assert link.damping == 0.
    extension = length*link.failure
    when = asin(omega*extension/speed)/omega
    result = dict(first_break_s=when, fracture_j=.5*link.k*extension**2)
    if name == "recontact":
        result["first_s"] = when + (length-extension-diameter)/(speed*cos(omega*when))
    return result


if __name__ == "__main__":
    print("compress",permanent_set())
    for label in ("recontact", "tension"):
        print(label,fracture(label))

"""Cross-check two low climbs on the unedited spaceport island (281eab45)."""
from math import floor, hypot, radians, sqrt, tan


def smooth(a, b, x):
    t = min(1, max(0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


def noise(point, scale, seed):
    # src/terrain.rs, full resolution. The lattice hash wraps at 32 bits.
    mask = 0xffffffff

    def lattice(x, y, z):
        n = (x * 0x8da6b343 ^ y * 0xd8163841 ^ z * 0xcb1ab31f ^ seed) & mask
        n = ((n ^ (n >> 16)) * 0x7feb352d) & mask
        n = ((n ^ (n >> 15)) * 0x846ca68b) & mask
        return n ^ (n >> 16)

    def axis(x):
        i = floor(x / scale)
        f = smooth(0, 1, x / scale - i)
        return [(i, 1 - f), (i + 1, f)]

    xs, ys, zs = map(axis, point)
    return sum(lattice(x, y, z) * u * v * w
               for x, u in xs for y, v in ys for z, w in zs) * 2 / mask - 1


def island(x, z):
    # Near the runway the survey blend and beach easing in src/terrain/vale.rs
    # are exactly zero. Use projected coordinates on the reference sphere.
    radius = 6371008.4
    p = x, sqrt(radius**2 - x**2 - z**2), z
    distance = hypot(x, p[1] - radius, z)
    assert distance < 30000

    def band(scale, seed):
        return noise(p, scale, seed)

    a, b, c = (band(radius * k / 600, seed) for k, seed in [(215, 42), (87, 38), (35, 91)])
    coast = max(a + 0.48*b + 0.24*c - 0.14, 0.42 - distance/68000)
    hills = 0
    for scale, amp, seed in [(15000, 320, 75), (5200, 169, 17), (1750, 87, 11),
                             (540, 27, 64), (160, 6, 81), (41, 0.95, 47)]:
        n = band(scale, seed)
        coast += n * scale / 120000
        hills += amp * (0.44 - abs(n))
    assert coast > 0
    relief = max(55, 440 + hills*2.1 + 1470*(1 - abs(band(39000, 16)))**4)
    plateau = smooth(300, 10200 - 3900*band(3400, 257), distance)
    return smooth(0, 0.68, coast) * relief * plateau


def climb(name, trace, prefixes):
    # Earth-fixed E is +X here. Track is measured toward up cross east (-Z).
    # Take Z=65 on the straight segment. After tick 780 interpolate the track
    # between stops of the same historical input, using their measured X.
    start, end = (1031, 1108) if name == 'fast-neutral' else (970, 1119)
    points = {}
    x, z, tangent = -225, 65, 0
    for p in prefixes:
        if not p['case'].startswith(name + '-'):
            continue
        t = int(p['ticks'])
        assert abs(float(trace[t]['agl_m']) - float(p['end_agl_m'])) < 0.000501
        east = float(p['end_x_m'])
        slope = -tan(radians(float(p['end_track_deg'])))
        z += (east - x) * (slope + tangent) / 2
        x, tangent = east, slope
        points[t] = x, z

    def integral(key, t):
        return sum(float(trace[i][key]) + float(trace[i + 1][key])
                   for i in range(t, end)) / 120

    for t in (start, end - 5, end - 1):
        x0, z0 = points[t]
        x1, z1 = points[end]
        h0 = float(trace[t]['agl_m'])
        h1 = float(trace[end]['agl_m'])
        along = integral('horizontal_m_s', t)
        up = integral('vertical_m_s', t)
        rise = [island(x1, z1 + dz) - island(x0, z0 + dz) for dz in (-10, 0, 10)]
        assert min(rise) > up > 0 and h0 > h1
        yield dict(case=name, start=t, end=end, x0=x0, z0=z0, x1=x1, z1=z1,
                   track_m=along, climb_m=up, clearance0_m=h0, clearance1_m=h1,
                   pitch0_deg=float(trace[t]['pitch_deg']), pitch1_deg=float(trace[end]['pitch_deg']),
                   rise_minus10_m=rise[0], rise_m=rise[1], rise_plus10_m=rise[2],
                   grade=rise[1]/along, clearance_change_m_s=(h1-h0)*60/(end-t))

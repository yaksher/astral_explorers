"""T01 split epoch scene v2, with an Earth orbiter and a moving Moon."""

from decimal import Decimal as D, localcontext
from math import sqrt

from reference import checked_state, sin_cos, tau

MU = 398_600_435_507_000


def lune(time, digits):
    with localcontext() as ctx:
        ctx.prec = digits
        radius = D(384_400_000)
        rate = (MU / radius**3).sqrt()
        s, c = sin_cos((D(3.37) + rate * time) % tau())
        return tuple(map(float, (radius * s, radius * c, radius * rate * c, -radius * rate * s)))


if __name__ == "__main__":
    print("seconds,nanos,x,y,vx,vy,lune_x,lune_y,lune_vx,lune_vy")
    radius = 6371.0084 * 1000 + 100_000
    speed = sqrt(MU / radius)  # Both operations round to binary64 at launch.
    seconds = 10**12
    for nanos in (0, 1000):
        time = D(seconds) + D(nanos).scaleb(-9)
        # Swap both axes to start on +Y and travel towards +X.
        y, x, vy, vx = checked_state(D(MU), D(radius), D(speed), time)
        moon = lune(time, 128)
        assert moon == lune(time, 96)
        print(seconds, nanos, x, y, vx, vy, *moon, sep=",")

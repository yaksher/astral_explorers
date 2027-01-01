"""Compare two sets of 1024 x 640 native replays. Requires ImageMagick 7."""

from pathlib import Path
import subprocess
import sys

WIDTH, HEIGHT = 1024, 640
CONTROLS = ("ice", "night", "far", "earth", "moon", "mercury")
CLOSE = ("overhead", "low", "dusk", "slope", "approach", "cut", "seam-a", "seam-b", "frost")


def rgb(folder, name):
    data = subprocess.check_output(
        ["magick", folder / f"{name}.png", "-alpha", "off", "-depth", "8", "rgb:-"]
    )
    assert len(data) == WIDTH * HEIGHT * 3
    return data


def window(data, x, y, w, h):
    return b"".join(
        data[3 * (row * WIDTH + x) : 3 * (row * WIDTH + x + w)]
        for row in range(y, y + h)
    )


def mae(a, b):
    return sum(abs(x - y) for x, y in zip(a, b, strict=True)) / len(a)


def compare(stock, candidate):
    for name in CONTROLS + CLOSE:
        a, b = rgb(stock, name), rgb(candidate, name)
        error = mae(a, b)
        print(f"{name:10}  mean absolute RGB change {error:.4f}")
        if name in CONTROLS:
            assert a == b, f"changed {name} control"
        else:
            assert error > (0.1 if name == "frost" else 1), f"no visible change in {name}"
        if name == "cut":
            # Inside the 2.5 m lip, excluding the feathered ejecta.
            assert window(a, 432, 240, 160, 160) == window(b, 432, 240, 160, 160)

    # Look for a texture jump when the eye crosses X = 256 m. The camera
    # moves one pixel at the tangent plane. Real relief changes that by
    # a small amount, so compare against both adjacent integer shifts.
    for folder in [stock, candidate]:
        a, b = rgb(folder, "seam-a"), rgb(folder, "seam-b")
        reference = window(b, 0, 0, WIDTH - 2, HEIGHT)
        errors = [mae(window(a, i, 0, WIDTH - 2, HEIGHT), reference) for i in range(3)]
        print(folder.name, "shift 0 / 1 / 2 px", *(f"{e:.4f}" for e in errors))
        assert errors[1] < min(0.5, errors[0], errors[2])


if __name__ == "__main__":
    compare(*map(Path, sys.argv[1:]))

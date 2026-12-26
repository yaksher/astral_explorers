"""Replay a side-on ablation wake against opaque plates on Metal or Vulkan.

Usage: python3 tools/test_ablation_depth.py ASTRAL_EXPLORERS
"""
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zlib

WIDTH, HEIGHT = 640, 360
FOCAL = 400


def fixture(plate_y, vapor):
    # Camera at (0,10,0), looking down -Y. The plate always has the
    # same normal and material, and the sun lies on the horizon.
    scene = [0.] * 92
    scene[:7] = [WIDTH, HEIGHT, 1, 0, 0, WIDTH, HEIGHT]
    scene[9:13] = [1737400, 1, 1, 10]
    scene[20:35] = [0, 10, 0, 0, -1, 0, 1, 0, 0, 0, 0, -1,
                    WIDTH / 2, HEIGHT / 2, FOCAL]
    scene[39:42] = [1, 0, 0]
    scene[43:52] = scene[59:68] = [1, 0, 0, 0, 1, 0, 0, 0, 1]
    scene[53] = scene[55] = 1
    scene[57] = scene[72] = -10
    vertices = b''.join(struct.pack('<6f4I', x, plate_y, z, 0, 1, 0,
                                   0x4c4c4cff, 0, 0, 0)
                        for x, z in [(-12, -8), (12, -8), (12, 8), (-12, 8)])
    indices = struct.pack('<6I', 0, 1, 2, 0, 2, 3)
    # center, age, vapor/normal, radius, downstream span, air, kind, seed
    effect = struct.pack('<12fII', 0, -10, 0, .35, vapor, 0, 0, 1,
                         16, 0, 0, 1 - vapor, 10, 0xb0a61400) if vapor is not None else b''

    def batch(count, data=b''):
        return struct.pack('<I', count) + data

    header = b'KFR\x19' + struct.pack('<IIffQII92f', WIDTH, HEIGHT, WIDTH, HEIGHT,
                                      1, 6, 0, *scene)
    record = (header + batch(0) * 2 + batch(4, vertices) + batch(6, indices)
              + batch(0) * 5 + batch(int(vapor is not None), effect) + batch(0) * 5)
    return record + struct.pack('<I', zlib.crc32(record))


def replay(binary, directory, plate_y, vapor):
    path = directory / 'depth.kfr'
    path.write_bytes(fixture(plate_y, vapor))
    env = dict(os.environ, ASTRAL_EXPLORERS_FIRST_FRAME='bgra',
               ASTRAL_EXPLORERS_VERIFY_REPLAY='2')
    raw = subprocess.check_output([binary, '--replay-frame', path,
                                   path.with_suffix('.png')], env=env)
    if len(raw) != WIDTH * HEIGHT * 4:
        raise AssertionError('missing BGRA readback')
    return raw


def check(binary, directory):
    def patch(raw):
        # Sample the trailing half of the projected rock, well inside its limb.
        span = int(.35 * FOCAL / 10)
        for y in range(HEIGHT // 2 - span, HEIGHT // 2 + span):
            for x in range(WIDTH // 2, WIDTH // 2 + 2 * span):
                i = 4 * (y * WIDTH + x)
                yield raw[i:i + 3]

    def difference(y, vapor=1):
        off = patch(replay(binary, directory, y, None))
        on = patch(replay(binary, directory, y, vapor))
        changes = sorted(sum(abs(a - b) for a, b in zip(p, q)) / 3
                         for p, q in zip(on, off))
        # Trim the brightest ten percent to exclude isolated sparks.
        changes = changes[:int(len(changes) * .9)]
        return sum(changes) / len(changes)

    # Moving the plate away reveals the near side, center and far side
    # in turn. A shock without mass loss has no foreground vapor.
    layers = [difference(y) for y in (3, .8, -.4, -2)]
    gas = difference(.8, vapor=0)
    if gas > 1 or layers[0] > 1 or any(b < a + 2 for a, b in zip(layers, layers[1:])):
        raise AssertionError(f'ablation depth regression, layers {layers}, gas only {gas}')
    print(f'Ablation depth passed, layers {[round(d, 2) for d in layers]}, gas only {gas:.2f}')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as temp:
        check(Path(sys.argv[1]).resolve(), Path(temp))

"""Run from repo root. Use distinct empty directories for every save."""
from pathlib import Path
import hashlib
import struct
import subprocess
import sys
import zlib

exe, parity, old, dest = map(Path, sys.argv[1:])
dest.mkdir()
home = dest / 'home'
home.mkdir()
tmp = dest / 'tmp'
tmp.mkdir()


def capture(name, *args, local=False, reject=None):
    png, kfr = dest / (name + '.png'), dest / (name + '.kfr')
    env = dict(PATH='/usr/bin:/bin', HOME=str(home), TMPDIR=str(tmp), ASTRAL_PHYSICS_THREADS='4',
               ASTRAL_EXPLORERS_RECORD_FRAME=str(kfr))
    if local:
        env['ASTRAL_KSP_PARTS'] = str(old / 'catalogue/parts.toml')
    result = subprocess.run([exe, '--capture', png, *map(str, args)], env=env, timeout=150,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    if reject:
        assert result.returncode and reject in result.stdout and not png.exists(), (name, result.stdout)
        print('rejected', name, result.stdout.decode().strip())
        return
    assert not result.returncode and png.stat().st_size and kfr.stat().st_size, (name, result.stdout)
    print(name, hashlib.sha256(png.read_bytes()).hexdigest(), hashlib.sha256(kfr.read_bytes()).hexdigest(),
          flush=True)


def match(a, b):
    for ext in ('.png', '.kfr'):
        assert (dest / (a + ext)).read_bytes() == (dest / (b + ext)).read_bytes(), (a, b, ext)


def crc(buf):
    return struct.pack('<I', zlib.crc32(buf[:-4]))


def validate(slot, generation, model=453):
    raw = slot.read_bytes()
    assert raw[:4] == b'KMS\x01' and raw[-4:] == crc(raw)
    assert struct.unpack_from('<Q', raw, 4)[0] == generation and raw[12:16] == b'KFS\x2c'
    assert raw[20:24] == b'KSS\x33' and struct.unpack_from('<I', raw, 24)[0] == model
    return raw


assert not sys.flags.optimize
for approach, case, origin in [('vertical', 'ground-normal', 15), ('angled', 'ground-oblique', 16)]:
    tape = parity / '1' / (case + '.kmr')
    data = tape.read_bytes()
    assert data[:4] == b'KMR\x12' and crc(data) == data[-4:]
    assert struct.unpack_from('<II', data, 16) == (60, 453)
    at = 32
    for _ in range(2):
        at += struct.unpack_from('<I', data, at)[0] + 4
    assert data[at] == origin
    slot = dest / 'scenarios' / ('lunar-' + approach)
    previous = {}
    for generation, t in enumerate((1, 4), start=1):
        name = f'{approach}-{t}'
        capture(name, 'recording', tape, '--tick', t, '--save-flight', slot)
        slots = set(slot.glob('*.kms'))
        assert len(slots) == generation
        new, = slots.difference(previous)
        previous[new] = validate(new, generation)
        assert all(path.read_bytes() == raw for path, raw in previous.items())
        capture(name + '-loaded', 'saved-flight', slot)
        match(name, name + '-loaded')
    # A private damaged copy must select the last intact generation.
    torn = dest / ('torn-' + approach)
    torn.mkdir()
    for path, raw in previous.items():
        (torn / path.name).write_bytes(raw[:-1] if path == new else raw)
    capture(approach + '-fallback', 'saved-flight', torn)
    match(approach + '-1', approach + '-fallback')
    stale = dest / ('stale-' + approach)
    stale.mkdir()
    raw = bytearray(previous[new])
    struct.pack_into('<I', raw, 24, 451)
    raw[-4:] = crc(raw)
    (stale / new.name).write_bytes(raw)
    capture(approach + '-old-save', 'saved-flight', stale, reject=b'Damaged or incompatible flight save')
    for field, value in [('origin', 17), ('model', 451)]:
        raw = bytearray(data)
        if field == 'model':
            struct.pack_into('<I', raw, 20, value)
        else:
            raw[at] = value
        raw[-4:] = crc(raw)
        bad = dest / (approach + '-' + field + '.kmr')
        bad.write_bytes(raw)
        capture(bad.stem, 'recording', bad, reject=b'Invalid flight recording')
    capture(approach + '-unpaused', 'lunar-impact', approach, '--hide-flashes', reject=b'after --paused')

for case, tick in [('strike-500', 181), ('strike-250', 181), ('coast', 480), ('steer', 480),
                   ('warp', 1), ('limited', 1), ('local', 10), ('landing', 123469)]:
    local = case == 'local'
    tape = Path('benchmarks/mission/lune.kmr').resolve() if case == 'landing' else old / 'controls' / (case + '.kmr')
    name = f'{case}-{tick}'
    slot = dest / name
    capture(name, 'recording', tape, '--tick', tick, '--save-flight', slot, local=local)
    current, = slot.glob('*.kms')
    reference = old / 'package' / name / current.name
    assert validate(current, 1, 454 if local else 453) == reference.read_bytes(), name
    capture(name + '-loaded', 'saved-flight', slot, local=local)
    match(name, name + '-loaded')
    for ext in ('.png', '.kfr'):
        old_frame = old / 'package' / (name + ext)
        assert old_frame.read_bytes() == (dest / (name + ext)).read_bytes(), old_frame

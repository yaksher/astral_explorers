"""Bounded single-member zlib transport. Only finished files, never a live recorder."""
import hashlib
import io
import json
import os
from pathlib import Path
import stat
import zlib

MIB = 1 << 20
RAW = 40*MIB
PACKED = 41*MIB
HISTORY = Path('/private/tmp/astral-23-probe-ledger-745014cf-267/target/combined/run')
PINS = Path(__file__).resolve().parents[1]/'ledger/combined/inputs.json'
MANIFEST = '200211e4d98d27881f9f3c4056d7c1109e2636c1bb7229b688fbbec0aed5c842'


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def bounded(path, limit):
    require(path.resolve(strict=True) == path, 'indirect file')
    info = path.stat()
    require(stat.S_ISREG(info.st_mode) and 0 < info.st_size <= limit, 'invalid input size')
    with path.open('rb') as stream:
        require(os.path.samestat(info, os.fstat(stream.fileno())), 'input changed')
        data = stream.read(info.st_size + 1)
        require(len(data) == info.st_size, 'incomplete file')
        return data


def encode(data):
    require(0 < len(data) <= RAW, 'raw size')
    packed = zlib.compress(data, 6)
    require(0 < len(packed) <= PACKED, 'packed size')
    return packed, dict(raw=len(data), raw_sha256=sha(data), packed=len(packed),
                        packed_sha256=sha(packed))


def decode(packed, meta):
    require(0 < len(packed) <= PACKED and len(packed) == meta['packed']
            and sha(packed) == meta['packed_sha256'], 'packed mismatch')
    n = meta['raw']
    require(type(n) is int and 0 < n <= RAW, 'bad declared size')
    obj = zlib.decompressobj()
    try:
        raw = obj.decompress(packed, n+1)
    except zlib.error as error:
        raise ValueError('corrupt zlib data') from error
    require(obj.eof and not obj.unused_data and not obj.unconsumed_tail
            and len(raw) == n and sha(raw) == meta['raw_sha256'], 'bad stream or raw mismatch')
    return raw


def verify(raw, digest):
    require(sha(raw) == digest, 'unexpected source')
    packed, meta = encode(raw)
    require(decode(packed, meta) == raw and encode(raw) == (packed, meta), 'round trip')
    return meta


def expansion(raw):
    # Old J prefix: code,tick,trial,batch,slot,tag,pass,worker,claim.
    v = h = q = 0
    for line in io.BytesIO(raw):
        code = line[:2]
        if code == b'J,':
            fields = line.split(b',', 9)
            if int(fields[8]):
                require(int(fields[6]) == 0 and int(fields[7]) > 0, 'not a Newest worker')
                v += 1
        elif code == b'H,':
            h += 1
        elif code == b'Q,':
            q += 1
    # Decimal u64 uses at most 20 digits + separator. K has four fields.
    projected = len(raw) + v*191 + h*21 + q*(21+86) + 86
    return dict(V=v, H=h, K=q, Q=q, projected_raw=projected)


def histories():
    manifest = bounded(PINS, MIB)
    require(sha(manifest) == MANIFEST, 'ledger pin')
    info = json.loads(manifest)
    require(json.loads(bounded(HISTORY/'inputs.json', MIB)) == info and
            set(info['runs']) == {f'{arm}-{case}.raw' for arm in ('trace1','trace2','work')
                                  for case in ('500','250','fly')}, 'wrong input set')
    controls = verify(bounded(HISTORY/'controls.csv', MIB), info['controls'])
    rows = {}
    for name, digest in sorted(info['runs'].items()):
        raw = bounded(HISTORY/name, RAW)
        rows[name] = dict(**verify(raw, digest), **expansion(raw))
    return dict(codec='zlib-6', runtime=zlib.ZLIB_RUNTIME_VERSION, controls=controls, files=rows,
                total={s:sum(r[s] for r in rows.values()) for s in ('raw','packed','projected_raw','V','H','Q','K')},
                largest_projected=max(r['projected_raw'] for r in rows.values()))


if __name__ == '__main__':
    print(json.dumps(histories(), indent=2, sort_keys=True))

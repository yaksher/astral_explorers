#!/usr/bin/env python3
"""Recreate corrected full-view fixtures from the original diagnostic blob.

Only the six neutral chart clip rectangles change; geometry, Scene identity,
packet order and every other byte are left alone. No game/physics code.
"""
import hashlib
import pathlib
import struct
import sys

if len(sys.argv) != 3:
    raise SystemExit('usage: correct_packet_clip.py ORIGINAL OUTPUT')
original = pathlib.Path(sys.argv[1]); output = pathlib.Path(sys.argv[2])
if original.resolve() == output.resolve():
    raise SystemExit('use a separate output file')
source = original.read_bytes()
if hashlib.sha256(source).hexdigest() != '7850d7b5b9a241de6d3c7723eee5787bb27f253b48c3bb951083f77aa79283ee':
    raise SystemExit('unexpected original fixture')
result = bytearray(source)
count = struct.unpack_from('<I', source)[0]
if count != 6:
    raise SystemExit('unexpected fixture count')
pos = 4
for _ in range(count):
    _, _, patches = struct.unpack_from('<3I', source, pos)
    start = pos + 12
    if struct.unpack_from('<7f', source, start) != (1440., 900., 2., 0., 0., 0., 0.):
        raise SystemExit('unexpected original clip rectangle')
    struct.pack_into('<4f', result, start + 3*4, 0., 0., 1440., 900.)
    pos = start + 92*4 + patches*81*32
if pos != len(source):
    raise SystemExit('unexpected fixture framing')
expected = '691822ab3befc569d5839172227f62e37dcbafd641c37a0ecbc83642e3f1f251'
if hashlib.sha256(result).hexdigest() != expected:
    raise SystemExit('corrected fixture digest mismatch')
output.write_bytes(result)
print('corrected full-view SHA-256', expected)

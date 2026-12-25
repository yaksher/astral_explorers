"""Summarize main-thread Linux x86-64 PC samples by exclusive release symbol."""
import argparse
import bisect
from collections import Counter
from pathlib import Path
import struct
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("binary", type=Path)
parser.add_argument("samples", type=Path)
parser.add_argument("--case", action="append", help="sample filename prefix (repeatable)")
args = parser.parse_args()

symbols = {}
for line in subprocess.check_output(["nm", "-nSC", args.binary], text=True).splitlines():
    fields = line.split(maxsplit=3)
    if len(fields) == 4 and fields[2] in ("t", "T", "w", "W"):
        symbols[int(fields[0], 16)] = int(fields[1], 16), fields[3]
starts = sorted(symbols)

for case in args.case or ("ascent", "map", "rover", "bay"):
    counts = Counter()
    for path in sorted(args.samples.glob(case + "*.pc")):
        if not path.stem[len(case):].isdigit():
            continue
        for ip, in struct.iter_unpack("<Q", path.read_bytes()):
            j = bisect.bisect_right(starts, ip) - 1
            name = "<external or no symbol>"
            if j >= 0:
                size, symbol = symbols[starts[j]]
                if ip < starts[j] + size:
                    name = symbol
            counts[name] += 1
    if counts:
        print(case, sum(counts.values()))
        for name, count in counts.most_common(12):
            print(count, name)

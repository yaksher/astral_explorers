"""macOS arm64 timing preflight. Compare sources, rebuild logs, binary and text ranges."""
from pathlib import Path
from hashlib import sha256
import csv
import subprocess
import sys


def bodies(binary):
    text = subprocess.check_output(['otool','-l',binary],text=True)
    section = text.split('sectname __text\n',1)[1].split('align',1)[0]
    base = int(section.split('addr ')[1].split()[0],16)
    offset = int(section.split('offset ')[1].split()[0])
    data = binary.read_bytes()
    symbols = [line.split() for line in subprocess.check_output(['nm','-n',binary],text=True).splitlines()
               if len(line.split())==3 and line.split()[1] in ('t','T')]
    result = {}
    for (start, _, name), (end,_,_) in zip(symbols,symbols[1:]):
        if '__RINvM' not in name or 'Structure11respond_row' not in name:
            continue
        for key in ['Frame7advance','Flight14advance_forces']:
            if key in name:
                a,b = [int(x,16)-base+offset for x in [start,end]]
                assert 0 < a < b < len(data) and key not in result
                result[key] = [b-a,sha256(data[a:b]).hexdigest()]
    assert len(result)==2
    return [sha256(data).hexdigest(), *result['Frame7advance'],*result['Flight14advance_forces']]


def main(stock, split):
    w = csv.writer(sys.stdout,lineterminator='\n')
    w.writerow('suite arm binary_sha256 debris_bytes debris_sha256 flight_bytes flight_sha256'.split())
    for executable in ['saturn','pair']:
        a,b = [bodies(root / executable) for root in [stock,split]]
        for name,row in [('stock',a),('split',b)]:
            w.writerow([executable,name,*row])
        assert all(u!=v for u,v in zip(a,b)), 'expected distinct code and lengths'


if __name__=='__main__':
    main(*map(Path,sys.argv[1:]))

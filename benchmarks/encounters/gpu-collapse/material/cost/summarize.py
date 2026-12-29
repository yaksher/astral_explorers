"""Validate every pair before reporting microseconds per command buffer."""
from collections import defaultdict
import csv
import math
from statistics import median
import sys

from cases import matrix, label


def samples(path):
    with open(path) as stream:
        rows = list(csv.DictReader(stream))
    config = list(matrix())
    expected = len(config)*30
    if len(rows) != expected:
        raise ValueError(f"expected {expected} commands, got {len(rows)}")
    groups = defaultdict(list)
    previous = 0
    for i, row in enumerate(rows):
        pair, round_no, slot = (int(row[k]) for k in ("pair", "round", "order"))
        if round_no != i//40 or slot != i%2 or pair != ((i//2)%20+7*(round_no+6))%20:
            raise ValueError(f"missing or misordered pair at {i}")
        arm = slot ^ ((pair+round_no)%2)
        name, method, n, width, _ = config[2*pair+arm]
        if row["arm"] != label(name,method,n) or int(row["width"]) != width:
            raise ValueError(f"command mismatch at {i}")
        a,b,gpu,host = (float(row[k]) for k in ("gpu_start_s","gpu_end_s","gpu_us","host_us"))
        if (not all(map(math.isfinite, (a, b, gpu, host))) or not previous <= a < b
                or not math.isclose((b-a)*1e6, gpu, abs_tol=1e-6) or not 0 < gpu <= host):
            raise ValueError(f"bad clocks at {i}")
        previous = b
        if slot == 0:
            groups[pair].append([None,None])
        groups[pair][-1][arm] = (gpu,host,slot)
    return groups


def describe(pair, values, clock):
    name,method,n,width,_ = list(matrix())[2*pair]
    control = name == "below"
    arm0, arm1 = ("below", "above") if control else ("BE","split")
    trial = "threshold-"+method if control else name
    a,b = [[row[i][clock] for row in values] for i in (0,1)]
    delta = [y-x for x,y in zip(a,b)]
    order = [[d for d,v in zip(delta,values) if v[0][2]==j] for j in (0,1)]
    if len(order[0]) != 15 or len(order[1]) != 15:
        raise ValueError("unbalanced order")
    return dict(trial=trial, n=n, lanes=width, clock=("GPU","host")[clock],
                arm_a=arm0, arm_b=arm1, a_med=median(a), a_p95=sorted(a)[28],
                b_med=median(b), b_p95=sorted(b)[28], paired_med=median(delta),
                delta10=sorted(delta)[9], delta21=sorted(delta)[20],
                a_first=median(order[0]), b_first=median(order[1]),
                b_slower=sum(x>0 for x in delta))


def summarize(path):
    groups = samples(path)
    for pair in sorted(groups):
        for clock in (0,1):
            row = describe(pair,groups[pair],clock)
            yield {k:f"{v:.4f}" if isinstance(v,float) else v for k,v in row.items()}


if __name__ == "__main__":
    rows = list(summarize(sys.argv[1]))
    out = csv.DictWriter(sys.stdout, fieldnames=rows[0], lineterminator="\n")
    out.writeheader()
    out.writerows(rows)

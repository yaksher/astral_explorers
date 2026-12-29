"""Summarize per-attempt and late-worker diagnostic output from loads/profile.sh."""
from pathlib import Path
from csv import DictReader, DictWriter
from statistics import median
import sys

root = Path(sys.argv[1])
scopes = {(r["case"], int(r["tick"]), r["outcome"], int(r["run"])): r
          for r in DictReader((root/"scopes.csv").open()) if r["tick"]!="all"}
pieces = {(r["case"],int(r["tick"]),r["outcome"],r["lane"],int(r["run"])): r
          for r in DictReader((root/"pieces.csv").open()) if r["tick"]!="all" and r["shape"]=="all"}

writer = None
for case, tick in [("500",32),("500",33),("250",45),("250",101),("250",102),("fly",760)]:
    def value(name, outcome="all", lane=None):
        prefix = (case,tick,outcome)
        table = scopes if lane is None else pieces
        if lane is not None:
            prefix += (lane,)
        values = [int(table.get(prefix+(n,), {}).get(name,0)) for n in (1,2,3)]
        return median(values)
    record = dict(case=case, tick=tick, attempts=value("attempts"), floor=value("attempts","floor"),
                  parallel_scopes=value("batches"), last_calls=value("pieces",lane="last"),
                  serial_calls=value("pieces",lane="serial"))
    for key in ("snapshot", "trial", "parallel", "last_work", "pilot", "sweep", "solve"):
        record[key+"_ms"] = value(key)/1e6
    for key in ("sum_ns","motion","terrain","torque","contact","thermal","structure"):
        record["last_"+key.removesuffix("_ns")+"_ms"] = value(key,lane="last")/1e6
    record["floor_last_ms"] = value("sum_ns","floor","last")/1e6
    if writer is None:
        writer = DictWriter(sys.stdout,record.keys(),lineterminator="\n")
        writer.writeheader()
    writer.writerow(record)

"""Collect or independently re-audit untimed GPU traces."""
import argparse
import csv
import hashlib
import subprocess
import sys
from pathlib import Path

from audit import audit
from controls import CASES, SCENES


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(solver, folder, backend, case, steps):
    args = [solver, "--scene", SCENES/(case.name+".scene"), "--mode", case.mode,
            "--ticks", str(case.ticks), "--substeps", str(steps), "--out", folder, "--trace"]
    if backend == "cpu":
        args.append("--cpu")
    result = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            text=True, timeout=60)
    folder.mkdir(exist_ok=True)
    (folder/"output.txt").write_text(result.stdout)
    if result.returncode:
        raise RuntimeError(f"process status {result.returncode}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory",type=Path)
    parser.add_argument("--solver", type=Path, help="Omit for offline replay")
    parser.add_argument("--backend", choices=("metal","cpu"), default="metal")
    parser.add_argument("--only", nargs="+", choices=sorted({case.name for case in CASES}))
    parser.add_argument("--report",type=Path)
    args = parser.parse_args()
    base = args.directory.resolve()
    if args.solver:
        base.mkdir(parents=True)
        (base/"solver.sha256").write_text(sha(args.solver)+"\n")
    results = []
    for case in CASES:
        if args.only and case.name not in args.only:
            continue
        for steps in case.steps:
            folder = base / f"{case.name}-{case.mode}-{steps}"
            row = dict(scene=case.name, mode=case.mode, steps=steps, ticks=case.ticks,
                       backend=args.backend, scene_sha256=sha(SCENES/(case.name+".scene")))
            try:
                if args.solver:
                    run(args.solver.resolve(),folder,args.backend,case,steps)
                row.update(audit(folder,case,steps,args.backend))
            except (RuntimeError, ValueError, OSError, subprocess.TimeoutExpired, KeyError) as error:
                row.update(status="fail",reason=str(error))
            results.append(row)
            if row["status"] != "pass":
                print(folder.name, row["reason"], flush=True)
    report = args.report or base/"summary.csv"
    with report.open("w",newline="") as f:
        writer = csv.DictWriter(f,fieldnames=list(dict.fromkeys(k for r in results for k in r)),
                                lineterminator="\n")
        writer.writeheader()
        writer.writerows(results)
    failures = sum(r["status"] != "pass" for r in results)
    print(f"{len(results)} runs, {failures} failures")
    return int(bool(failures))


if __name__ == "__main__":
    sys.exit(main())

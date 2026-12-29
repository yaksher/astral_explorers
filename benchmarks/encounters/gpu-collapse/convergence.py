"""Material convergence and the adverse elastic-column balance on the frozen solver."""
import argparse
from pathlib import Path

from run import HERE, reduce_case, rows, simulate, table


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--scenes", type=Path, default=HERE/"checks/scenes")
    args = parser.parse_args()
    args.out.mkdir(parents=True)
    summary = []
    for name, mode in (("column", "elastic"), ("column", "crush"),
                       ("compress", "crush"), ("tension", "crush")):
        scene = (HERE/"examples" if name == "column" else args.scenes) / (name + ".scene")
        for h in (16, 32, 64, 128, 256, 512):
            dest = args.out / f"{name}-{mode}-{h}"
            proc, _ = simulate(dest, scene, mode, 4, h, expect=False)
            row = reduce_case(scene, dest, mode, h, 4, proc)
            records = rows(dest, "stats")
            edges = rows(dest, "bonds")[-row["links"]:]
            events = rows(dest, "events")
            initial = float(records[0]["kinetic_j"])
            summary.append(dict(scene=name, mode=mode, steps=h, completed=row["completed"],
                                initial_j=initial, first_residual_j=records[1]["residual_j"] if len(records)>1 else "",
                                final_residual_j=row["residual_j"], final_dashpot_j=row["dashpot_j"],
                                final_integration_j=row["integration_j"],
                                worst_residual_j=min(float(r["residual_j"]) for r in records),
                                final_plastic_j=row["plastic_j"], plateau_j=row["plateau_j"],
                                fracture_j=row["fracture_j"], overshoot_j=row["overshoot_j"],
                                shortening_m=sum(float(r["rest0"])-float(r["rest"]) for r in edges),
                                breaks=row["breaks"], first_break_s=next((r["time"] for r in events
                                                                        if r["kind"]=="break"), ""),
                                peak_dp=row["peak_dp"], peak_dl=row["peak_dl"],
                                failure=row["failure"]))
            table(args.out / "convergence.csv", summary)


if __name__ == "__main__":
    main()

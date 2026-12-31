"""Collect the two tagged streams in a single-threaded Rust test log."""
import argparse
import csv
from pathlib import Path

ARMS = ("stock", "mirror", "candidate")
EXTRA = ("1140", "300", "true")
FLIGHTS = {("0", "300", "true"), EXTRA}
for start in ("960", "1200", "1320"):
    for duration, cut in [("300", "true"), ("300", "false"), ("120", "true")]:
        FLIGHTS.add((start, duration, cut))


def rows(path, tag, first):
    header = None
    values = {}
    width = 3 if tag == "flight" else 5
    for line in path.read_text().splitlines():
        # libtest prints its test name in front of the first row.
        text = line.partition(" ... ")[2] if line.startswith("test ") else line
        if not text.startswith(tag + ","):
            continue
        row = text.split(",")[1:]
        if row[0] == first:
            header = row
            continue
        key = tuple(row[:width])
        if header is None or len(row) != len(header) or key in values:
            raise ValueError(f"bad {tag} row in {path}: {row}")
        values[key] = row
    if "test result: ok." not in path.read_text():
        raise ValueError(f"test did not finish in {path}")
    return header, values


def table(out, tag, first, paths):
    data = [rows(path, tag, first) for path in paths]
    columns, keys = data[-1]
    if tag == "flight":
        if keys.keys() != FLIGHTS:
            raise ValueError("incomplete flown controls")
    elif len(keys) != 132:
        raise ValueError("incomplete injection matrix")
    with out.open("x", newline="") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(["arm", *columns])
        for arm, (header, records) in zip(ARMS, data):
            # The 1,140-tick control was added after the mirror-only
            # survey. Leave it out of that arm if it was not observed.
            skipped = {EXTRA} if tag == "flight" and arm == "mirror" else set()
            if header != columns or not records.keys() >= keys.keys() - skipped:
                raise ValueError(f"different cases or fields on {arm}")
            for key in keys:
                if key in records:
                    w.writerow([arm, *records[key]])


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for arm in ARMS:
        p.add_argument("--" + arm, type=Path, required=True)
    p.add_argument("--stock-flights", type=Path, help="optional separate stock flight log")
    p.add_argument("--history", type=Path, help="optional separate candidate pulse_trace log")
    p.add_argument("--out", type=Path, required=True)
    args = p.parse_args()
    args.out.mkdir(exist_ok=True, parents=True)
    common = [args.mirror, args.candidate]
    table(args.out / "matrix.csv", "air", "craft", [args.stock, *common])
    table(args.out / "flown.csv", "flight", "start_tick", [args.stock_flights or args.stock, *common])

    if args.history:
        text = args.history.read_text()
        lines = ["history," + x.split("history,", 1)[1] for x in text.splitlines() if "history," in x]
        if "test result: ok." not in text or len(lines) != 90:
            raise ValueError("expected 15 samples for each of six cases")
        with (args.out / "history.csv").open("x") as f:
            f.write("kind,sink_m_s,forward_m_s,tick,time_s,status,lost,control,strain,blacked_out,cabin_g,hud_g,pending_j,debris_pending_j,vertical_m_s,clearance_m,mass_kg\n")
            f.writelines(line + "\n" for line in lines)


if __name__ == "__main__":
    main()

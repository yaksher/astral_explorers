"""Rebuild compact stock rows from the archived parity and a clock-free marker capture."""
import argparse
import csv
import gzip
import io
from pathlib import Path

from records import CASES, COUNTS, GROUND, HERE, PAIRS, SATURN, load, read, require, sha, stats

MANIFEST = "4bc7652c37309ad3efee8755a59ac602fa3e62e9524a694d19eec268544d5caa"
PAIR = HERE.parent / "high-speed/checks"
BED = HERE.parent / "strike/audit/refit"


def checked_archive(verification):
    """Check every file consumed from the release against its original manifest."""
    manifest = verification / "evidence.sha256"
    require(sha(manifest) == MANIFEST, "wrong a867a39d release manifest")
    pins = {line[66:]: line[:64] for line in manifest.read_text().splitlines()}
    parity = verification / "parity"
    for name in ("saturn-1", "saturn-4", "one", "four"):
        folder = parity / name
        files = []
        if name.startswith("saturn"):
            files += [folder / f"{c}-{k}.csv" for c in SATURN for k in ("trace", "work")]
        else:
            files += [folder / c / "steps.csv" for c in PAIRS]
            for c, length in GROUND.items():
                files.append(folder / c / "ticks.csv")
                files += [folder / c / f"tick-{i+1}.bin" for i in range(length)]
        for path in files:
            key = path.relative_to(verification.parent).as_posix()
            require(sha(path) == pins[key], key)
    return parity


def geometry(parity, records):
    """Join prior studies by exact publication hashes, without promoting their coverage."""
    for r in read(PAIR / "deadline/links.csv"):
        require(sha(parity / r["case"] / "steps.csv") == r["steps_sha256"], r["case"])
    require({r["case"] for r in read(PAIR / "deadline/links.csv")} == PAIRS.keys(), "pair pins")
    pins = {(r["case"], r["file"]): r["sha256"] for r in read(BED / "inputs.csv")}
    for case, n in GROUND.items():
        for name in ["ticks.csv"] + [f"tick-{i+1}.bin" for i in range(n)]:
            require(sha(parity / case / name) == pins[case, name], (case, name))

    summaries = read(PAIR / "split-v2/summary.csv") + read(BED / "summary.csv")
    bounds = {r["case"]: r for r in read(PAIR / "deadline/bounds.csv")}
    times = {(r["case"], int(r["half_ticks"])): r for r in read(PAIR / "split-v2/targets.csv")
             if r["origin"] == "free_hi"}
    recovery = read(BED / "recovery.csv")
    require({r["case"] for r in summaries} == PAIRS.keys() | GROUND.keys(), "contact summaries")
    for r in summaries:
        case = r["case"]
        rows = records[case]
        require(len(rows) == int(r["ticks"]) and float(r["reached_s"]) == float(rows[-1]["end_s"]),
                f"{case}: wrong publication path")
        entry = {k: r.get(k, "") for k in ("case", "free_lo_s", "free_hi_s", "response_s",
                                          "logged_closing", "peak_hi_m", "publication_peak_hi_m",
                                          "selected_m", "patch_m", "released_hi_m", "precut_hi_m")}
        if r["first_check"] == "clear":
            require(case.endswith("-clear"), case)
            yield entry
            continue
        require(r["first_check"] == "within" and not case.endswith("-clear"), case)
        for k in (1, 2):
            deadline = float(r["free_hi_s"]) + k/60
            # The first publication at/after the deadline is often much later.
            pub = next(a for a in rows if float(a["end_s"]) >= deadline)
            entry[f"deadline_{k}_s"] = deadline
            entry[f"publication_{k}_s"] = pub["end_s"]
            if case in PAIRS:
                sample = times[case, 2*k]
                require(abs(float(sample["requested_s"]) - deadline) <= 1e-14, case)
                entry[f"sample_{k}"] = sample["status"]
                entry[f"next_upper_{k}_m"] = sample["after_upper_m"]
                if k == 2:
                    bound = bounds[case]
                    require(sha(parity / case / "steps.csv") == bound["steps_sha256"] and
                            abs(float(bound["deadline_s"]) - deadline) <= 1e-14 and
                            bound["status"] == "conditional", case)
                    entry["conditional_gap_2_m"] = bound["min_gap_m"]
            else:
                samples = [x for x in recovery if x["case"] == case and int(x["tick"]) == k]
                require(samples and all(abs(float(x["deadline_s"]) - deadline) <= 1e-14
                                        for x in samples), case)
                if all(x["status"] == "conditional" for x in samples):
                    entry[f"conditional_gap_{k}_m"] = min(float(x["lower_m"]) for x in samples)
                else:
                    require(case in ("ground-slow", "ground-landing"), case)
                    entry[f"sample_{k}"] = "open"
        yield entry


def write(path, rows):
    rows = list(rows)
    columns = list(dict.fromkeys(key for r in rows for key in r))
    buf = io.StringIO()
    writer = csv.DictWriter(buf, columns, lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    with path.open("xb") as out:
        if path.suffix == ".gz":
            with gzip.GzipFile(filename="", fileobj=out, mode="wb", mtime=0) as gz:
                gz.write(buf.getvalue().encode())
        else:
            out.write(buf.getvalue().encode())


def freeze(verification, markers, out):
    archive = checked_archive(verification)
    records = {}
    for case in CASES:
        for workers, label in ((1, "one"), (4, "four")):
            if case in SATURN:
                name = f"saturn-{workers}"
                for suffix in ("trace", "work"):
                    path = f"{case}-{suffix}.csv"
                    require(sha(archive / name / path) == sha(markers / name / path), f"{name}/{path}")
                rows = load(markers / name, case)
            else:
                rows = load(archive / label, case)
            require(records.setdefault(case, rows) == rows, f"{case}: worker mismatch")
    totals = (dict(case=c, counter=k, **stats(rows, k)) for c, rows in records.items()
              for k in COUNTS if k in rows[0])
    contacts = list(geometry(archive / "four", records))
    out.mkdir()
    write(out / "stock.csv.gz", (dict(case=case, **{k: v for k, v in row.items() if k != "case"})
                                for case, rows in records.items() for row in rows))
    write(out / "work.csv", totals)
    write(out / "contacts.csv", contacts)
    print(len(records), "cases,", sum(map(len, records.values())), "calls per worker count")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("verification", type=Path)
    cli.add_argument("markers", type=Path)
    cli.add_argument("out", type=Path)
    args = cli.parse_args()
    freeze(args.verification, args.markers, args.out)

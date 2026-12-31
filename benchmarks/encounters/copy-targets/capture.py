"""Optional raw import. Read existing worker captures only, never execute a pin."""
import csv
import gzip
from hashlib import sha256
import lzma
from pathlib import Path
import sys
from targets import ARMS, EDIT, HERE, QUERY, SCENARIOS, STATE, VARIABLE, WORKERS, ranked, save, state_hash

COPY = HERE.parent / "skid-copy"
REPORTS = {
    "checks.csv": "cd547b96f29a08435040caf0b417060ee43d2add489a3a828b6cb61ee2895921",
    "calls.csv.gz": "0794d8c1cb323717a167a5855d7847d9fac2df06285e31807d3ac8de017d3ca2",
    "controls.csv": "8db0ed08697eaad7b3949c1b79348f8a41e4a0b282536967ff8c07b0e32a115f",
}
QUERY_PIN = "0ac6b1cd89b4b23012e311aa4f4464ce3456acb4627c0bf6c07ff79178f65de0"


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def read(path):
    with path.open(newline="") as f:
        return list(csv.DictReader(f, strict=True))


def verify_pins(copy, query, reports):
    for name, expected in REPORTS.items():
        assert digest(reports / name) == expected
    assert (query / "inputs").read_text().splitlines()[0] == "525f8ccf0a14e21313cb15b7510b9045006962ab"
    assert digest(query / "tests") == QUERY_PIN
    for expected, name in (line.split() for line in (COPY / "pins.sha256").read_text().splitlines()):
        assert digest(copy / name) == expected
        assert (copy / name).with_suffix(".sha256").read_text().split()[0] == expected
        assert (copy / name).with_name("revision").read_text().strip() == "bb81ccd98e6cd637c430cdbc058e34acc4a8a8c6"


def lanes(source, ref, workers):
    values = {}
    for lane in ("serial", "workers", "last"):
        r = next(source)
        assert (r["tick"], r["call"], r["lane"]) == (ref["tick"], ref["call"], lane)
        values[lane] = {k: int(v) for k, v in r.items() if k not in ("tick", "call", "lane")}
    s, w, last = values.values()
    assert all(0 <= last[k] <= w[k] for k in w)
    if workers == "1":
        assert not any(w.values()) and s["scopes"] == 0
    return {k: s[k] + w[k] for k in s}


def matched(a, b, w):
    assert all(a[k] == b[k] == w[k] for k in STATE)
    assert a["ter"] == b["ter"] == w["bytes"] and w["limited"] == "false"
    assert all(a[k] == b[k] for k in ("journal", "prior", "substrate", "sub_prior", "pushes", "extensions"))


def stream(copy, query, workers, case, refs, four, totals, equality):
    folder = query / workers / case
    tags = refs[workers, case]
    for name in ("queries.csv", "windows.csv", "first.ter", "last.ter", "starts.txt"):
        assert digest(folder / name) == tags[name]
    streams, checks = [], {}
    for arm, name in zip(ARMS, ("base1", "paged1")):
        path = copy / name / workers / (case + ".csv")
        assert digest(path.with_suffix(".ter")) == tags["last.ter"] == equality[case]["ter_sha256"]
        checks[arm + "_sha256"] = digest(path)
        streams.append(read(path))
        for limit, expected in totals[name, workers, case]:
            part = [r for r in streams[-1] if int(r["tick"]) < limit]
            assert len(part) == int(expected["calls"])
            for k in EDIT + VARIABLE:
                assert sum(int(r[k]) for r in part) == int(expected[k])
    assert checks["stock_sha256"] == tags["owner_sha256"]
    counts = iter(read(folder / "queries.csv"))
    rows = []
    claims = 0
    for a, b, w in zip(*streams, read(folder / "windows.csv"), strict=True):
        matched(a, b, w)
        work = lanes(counts, w, workers)
        claims += work["claims"]
        assert all(work[k] == int(a[k]) for k in ("pushes", "extensions"))
        if workers == "4":
            published = four[case, w["tick"], w["call"]]
            assert all(published[k] == w[k] for k in STATE)
            assert all(int(published[k]) == work[k] for k in QUERY)
        r = dict(workers=workers, scenario=case, **{k: a[k] for k in STATE + ["ter"]})
        r.update({k: work[k] for k in QUERY})
        for arm, original in zip(ARMS, (a, b)):
            r.update({arm + "_" + k: original[k] for k in EDIT + VARIABLE})
        rows.append(r)
    assert next(counts, None) is None and len(rows) == int(tags["calls"])
    assert workers == "1" or case.endswith("-fly") or claims > 0
    identity = state_hash(rows)
    assert identity == equality[case]["state_and_work_sha256"]
    return rows, dict(workers=workers, scenario=case, calls=len(rows), state_work_time_sha256=identity,
                      final_ter_sha256=tags["last.ter"], **checks, queries_sha256=tags["queries.csv"],
                      windows_sha256=tags["windows.csv"])


def control(n, case, rows, visits, checksum):
    # No edit allocator probe was present. Leave the corresponding fields blank.
    values = {int(r.get("tick", r.get("step"))): {k: int(r[k]) for k in ("trials", "casts")}
              for r in rows}
    assert len(rows) == len(values)
    result = dict(workers=n, case=case, calls=len(rows), query_visits=visits,
                  edit_requested="", state_work_time_sha256=checksum)
    for k in ("trials", "casts"):
        top, ties, cutoff = ranked(values, values, k)
        result[k + "_targets"] = " ".join(map(str, top))
        result[k + "_cutoff"] = cutoff
        result[k + "_tied"] = len(ties)
    return result


def controls(copy, query, reports):
    control_hashes = {name: h for h, name in (line.split() for line in
                                              (COPY / "controls.sha256").read_text().splitlines())}
    saved = {(r["workers"], r["case"]): r for r in read(reports / "controls.csv")}
    release = next(r for r in read(COPY / "release.csv") if r["case"] == "natural-slow")
    results = []
    for n in WORKERS:
        for arm in ("stock-release", "paged-release"):
            folder = copy / arm / "check" / n / "natural-slow"
            data = read(folder / "calls.csv")
            assert state_hash(data) == release["state_and_work_sha256"]
            assert len(data) == 480 and all(r["edits"] == r["step_ns"] == r["publish_ns"] == "0" for r in data)
            assert digest(folder / "reads.csv") == release["snapshot_file_sha256"]
        results.append(control(n, "natural-slow", data, "", state_hash(data)))
        for name in ("pair-slow", "tank-slow", "ground-slow", "ground-landing"):
            folder = query / n / name
            for file, expected in control_hashes.items():
                if file.startswith(name + "/"):
                    for root in (query, copy / "stock-tests", copy / "paged1-tests"):
                        assert digest(root / n / file) == expected
            table = folder / ("ticks.csv" if name.startswith("ground") else "steps.csv")
            data = read(table)
            source = iter(read(folder / "queries.csv"))
            for r in data:
                work = lanes(source, dict(tick=r.get("tick", r.get("step")), call="0"), n)
                assert work["visits"] == work["pushes"] == work["extensions"] == 0
            assert next(source, None) is None and len(data) == int(saved[n, name]["calls"])
            results.append(control(n, name, data, 0, digest(table)))
    return results


def capture(copy, query, reports, out):
    verify_pins(copy, query, reports)
    refs = {(r["workers"], r["grid"]+"-"+r["case"]): r for r in read(reports / "checks.csv")}
    with gzip.open(reports / "calls.csv.gz", "rt") as f:
        four = {(r["grid"]+"-"+r["case"], r["tick"], r["call"]): r for r in csv.DictReader(f)}
    assert len(four) == 10804
    totals = {}
    for r in read(COPY / "totals.csv"):
        key = r["arm"], r["workers"], r["schedule"]+"-"+r["case"]
        totals.setdefault(key, []).append((int(r["targets"]), r))
    equality = {r["schedule"]+"-"+r["case"]: r for r in read(COPY / "equality.csv")}
    out.mkdir()
    save(out / "controls.csv", controls(copy, query, reports))
    sources = []
    with lzma.open(out / "calls.csv.xz", "xt", newline="", preset=4) as f:
        for n in WORKERS:
            for case in SCENARIOS:
                rows, info = stream(copy, query, n, case, refs, four, totals, equality)
                if not sources:
                    writer = csv.DictWriter(f, fieldnames=list(rows[0]), lineterminator="\n")
                    writer.writeheader()
                writer.writerows(rows)
                sources.append(info)
    save(out / "streams.csv", sources)


if __name__ == "__main__":
    if not __debug__:
        sys.exit("Run without -O so input checks remain enabled")
    capture(*map(Path, sys.argv[1:]))

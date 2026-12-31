"""Compare ef21a49a with the preceding 281eab45 Kite export."""

import hashlib
from pathlib import Path
import sys
import zlib

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from reduce import compare_ladder, read, summarize, write


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def checkpoint(path):
    data = path.read_bytes()
    assert data[:4] == b"KMS\1" and data[12:16] == b"KFS,"
    assert int.from_bytes(data[-4:], "little") == zlib.crc32(data[:-4])
    end = 20 + int.from_bytes(data[16:20], "little")
    assert data[20:24] == b"KSS6"
    return data[20:end]


def compare(old, run, out):
    out.mkdir()
    # Same commands, deadlines and encodings can produce different flight paths.
    for group in ("original", "revised-ladder", "full-ladder"):
        assert (old / group / "cases.txt").read_bytes() == (run / group / "cases.txt").read_bytes()
        for f in (old / group).glob("*.kmr"):
            assert f.read_bytes() == (run / group / f.name).read_bytes()
    for name in ("original/results.csv", "measured/ticks.csv", "measured/contacts.csv", "measured.log"):
        assert (old / name).read_bytes() == (run / name).read_bytes()
    for name in ("gentle", "hard", "early"):
        assert (run / "original" / f"{name}.kmr").read_bytes() == (run / "measured" / f"{name}.kmr").read_bytes()
    groups = ("revised-ladder", "full-ladder", "stop-ladder", "flare-ladder", "flare3-ladder")
    write(out / "horizons.csv", [read(run / group / "results.csv")[0] for group in groups])

    before = read(old / "revised/ticks.csv")
    after = read(run / "revised/ticks.csv")
    tick = next(i for i, (a, b) in enumerate(zip(before, after)) if a != b)
    assert tick == 2461
    changed = [dict(tick=tick, field=k, previous=v, current=after[tick][k])
               for k, v in before[tick].items() if v != after[tick][k]]
    write(out / "first.csv", changed)

    results, contacts = [], []
    for folder, plan, ladder, name, stop in (
        ("revised", HERE.parent / "revised.txt", "revised-ladder", "revised", 3466),
        ("flare", HERE / "flare.txt", "flare-ladder", "flare2458", 3466),
        ("flare3", HERE / "flare3.txt", "flare3-ladder", "flare2457", 3462),
    ):
        path = run / folder
        rows = read(path / "ticks.csv")
        marks = read(path / "contacts.csv")
        compare_ladder(path, run / ladder, rows, plan, f"{name}-ladder.kmr")
        if name == "revised":
            compare_ladder(path, run / "stop-ladder", rows, run / "stop.txt", "revised.kmr")
        result = summarize(rows, marks, {})
        assert result["stop"] == len(rows) - 1 == stop
        for field in ("stop_461", "wheel_461"):
            del result[field]
        assert result["damage"] == (2960 if name == "revised" else None)
        assert all(r["pilot"] == "Some(1)" and r["blackout"] == "false" for r in rows)
        assert all(result[k] is None for k in ("airframe", "engine", "loss", "jam"))
        assert all(e["code"] == "807" for e in marks)
        results.append(result)
        contacts.append(next(e for e in marks if e["kind"] == "impact"))
        if name == "revised":
            contacts.append(next(e for e in marks if e["tick"] == "2959" and e["kind"] == "impact"))
    write(out / "landings.csv", results)
    write(out / "contacts.csv", contacts)
    nearby = read(run / "nearby-ladder/results.csv")
    assert [r["case"] for r in nearby if float(r["max_damage"]) == 0] == ["flare2458", "flare2457"]
    assert all(r["status"] == "Landed" and r["lost"] == r["max_impact_pct"] == "0" for r in nearby)
    write(out / "nearby.csv", nearby)

    pairs = []
    for f in sorted((run / "historical").glob("at-*/1.kms")):
        t = int(f.parent.name.split("-")[1])
        a = checkpoint(f)
        b = run / ("crash" if t == 1502 else "landing") / f"{t}.kss"
        assert checkpoint(run / "cross" / f.parent.name / "1.kms") == b.read_bytes()
        pairs.append(dict(tick=t, previous=hashlib.sha256(a).hexdigest(),
                          current=digest(b), equal=a == b.read_bytes()))
    assert [p["tick"] for p in pairs if p["equal"]] == [1200, 1502, 1750, 2360, 2460]
    assert [p["tick"] for p in pairs if not p["equal"]] == [2461, 3464]
    write(out / "snapshots.csv", pairs)


if __name__ == "__main__":
    compare(*map(Path, sys.argv[1:]))

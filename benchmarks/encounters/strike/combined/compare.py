"""Run the uninstrumented three-way strike checks. Reserve a quiet window before clock."""
from collections import Counter
from datetime import datetime, timezone
from hashlib import sha256
from itertools import permutations
import json
from pathlib import Path
from random import Random
import sys

HERE = Path(__file__).resolve().parent
original_path = sys.path.copy()
sys.path.insert(0, str(HERE.parent / "spin"))
from run import CASES, OLD, SMALL, binary, digest, launch, nonclock, read, require, write
sys.path[:] = original_path  # run.py also adds the historical paired helper directory.

ARMS = ("base", "wall", "final")
WORK = (*CASES, "small")
SEED = 230453
N = 60


def identities(root):
    hashes = set()
    for small in (False, True):
        manifests = {}
        for arm in ARMS:
            src, exe = binary(root, arm, small)
            messages = map(json.loads, (src / f"{exe.name}.jsonl").read_text().splitlines())
            build, = (m for m in messages if m.get("executable") == str(exe.resolve()))
            require(not build["fresh"] and not build["features"] and build["profile"]["opt_level"] == "3", exe)
            deps = exe.with_suffix(".d").read_text()
            for name, enabled in [("ground/spin.rs", arm == "final"), ("contact/rim.rs", arm != "base")]:
                path = src / "src" / name
                require((str(path) in deps) == enabled == path.is_file(), path)
            paths = [p for d in ("examples", "src", "content", "native", "tests", "benchmarks")
                     for p in (src / d).rglob("*") if p.is_file()]
            paths += [src / f for f in ("Cargo.toml", "Cargo.lock", "build.rs")]
            manifest = {p.relative_to(src).as_posix(): digest(p) for p in sorted(paths)}
            manifests[arm] = manifest
            sha = digest(exe)
            require(sha not in hashes, exe)
            hashes.add(sha)
            yield dict(name=exe.name, arm=arm, executable_sha256=sha,
                       files=len(paths), source_sha256=sha256(json.dumps(manifest, sort_keys=True).encode()).hexdigest(),
                       driver_sha256=manifest[f"examples/{exe.name}.rs"])
        wall, final = manifests["wall"], manifests["final"]
        changes = {p for p in wall.keys() | final.keys() if wall.get(p) != final.get(p)}
        require(changes == {"src/ground.rs", "src/ground/spin.rs", "src/contact.rs", "src/debris.rs"}, changes)


def verify(refs):
    for case in CASES:
        expected = [{k: v for k, v in r.items() if k != "case"}
                    for r in read(OLD / "ticks.csv") if r["case"] == case]
        for arm in ARMS:
            require(refs[arm, case] == expected, (arm, case))
    for arm in ARMS:
        rows = refs[arm, "small"]
        require(len(rows) == 71 and all(r["limited"] == "false" for r in rows), arm)
        require(list(dict.fromkeys(r["case"] for r in rows)) == SMALL, arm)
    require(refs["wall", "small"] == refs["final", "small"], "spin changed history")
    for a,b in zip(refs["base", "small"], refs["final", "small"], strict=True):
        if a != b:
            require(a["case"] == "ground-normal" and a["tick"] != "0", (a, b))
            for k in ("case", "tick", "time_s", "limited", "debris", "status"):
                require(a[k] == b[k], (k, a, b))


def parity(root):
    target = root / "check"
    target.mkdir()
    write(root / "identity.csv", list(identities(root)))
    ref = {}
    for n in (1, 4, 2, 5):
        for case in WORK:
            for arm in ARMS:
                tag = f"{arm}-{case}-{n}"
                rows = launch(root, arm, case, n, True)
                work = nonclock(launch(root, arm, case, n, False))
                if case == "small":
                    require(nonclock(rows) == work, tag)
                else:
                    rows = [dict(**w, state=t["state"]) for w, t in zip(work, rows, strict=True)
                            if w["tick"] == t["tick"]]
                    require(len(rows) == len(work), tag)
                write(target / f"{tag}.csv", rows)
                print(tag, len(rows), flush=True)
                require(ref.setdefault((arm, case), rows) == rows, tag)
        verify(ref)


def schedule():
    rng, cases = Random(SEED), list(WORK)
    order = {}
    for c in cases:
        order[c] = list(permutations(ARMS)) * (N // 6)
        rng.shuffle(order[c])
        require(set(Counter(order[c]).values()) == {10}, c)
        for arm in ARMS:
            yield -1, c, arm
    for block in range(N):
        rng.shuffle(cases)
        for c in cases:
            for arm in order[c][block]:
                yield block, c, arm


def clock(root):
    ref = {(a, c): read(root / f"check/{a}-{c}-1.csv") for a in ARMS for c in WORK}
    verify(ref)
    dest = root / "clocks"
    dest.mkdir()
    with (dest / "order.log").open("x") as log:
        for b, case, arm in schedule():
            tag = f"{b:02}-{case}-{arm}"
            print(datetime.now(timezone.utc).isoformat(), tag, file=log, flush=True)
            rows = launch(root, arm, case, 4, False)
            write(dest / f"{tag}.csv", rows)
            require(nonclock(rows) == nonclock(ref[arm, case]), tag)


if __name__ == "__main__":
    action, name = sys.argv[1:]
    root = Path(name).resolve()
    if action == "identity":
        require([{k: str(v) for k, v in row.items()} for row in identities(root)] == read(root / "identity.csv"), "identity")
    elif action == "check":
        parity(root)
    elif action == "clock":
        clock(root)
    else:
        raise SystemExit("check, identity or clock required")

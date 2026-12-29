"""Run from the repository root. Use clock only in a reserved quiet interval."""
import csv
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import random
import subprocess
import sys

HERE = Path(__file__).resolve().parent
OLD = HERE.parents[1] / "high-speed/work"
sys.path.insert(0, str(OLD))
from paired import CASES

SMALL = ("pair-head pair-glance pair-opposed pair-clear pair-slow tank-head tank-slow tank-clear "
         "ground-normal ground-oblique ground-ridge ground-clear ground-slow ground-earth "
         "ground-earth-intact ground-landing").split()
ARMS = ("base", "trial")
SEED = 230451


def read(p):
    with p.open() as src:
        return list(csv.DictReader(src))


def digest(p):
    with p.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def require(value, why):
    if not value:
        raise ValueError(why)


def binary(root, arm, small):
    kind, name = ("small", "fast_work") if small else ("saturn", "saturn_crash")
    path = root / f"{arm}-{kind}"
    return path, path / "target/release/examples" / name


def identities(root):
    for small in (False, True):
        hashes = []
        for arm in ARMS:
            src, exe = binary(root, arm, small)
            messages = list(map(json.loads, (src / f"{exe.name}.jsonl").read_text().splitlines()))
            # The untimed orbit follow-up points to the original reference exports.
            builds = [m for m in messages if m.get("executable") == str(exe.resolve())]
            require(len(builds) == 1, exe)
            m = builds[0]
            require(not m["fresh"] and not m["features"] and m["profile"]["opt_level"] == "3", exe)
            require((src / "src/ground/spin.rs").is_file() == (arm == "trial"), src)
            deps = exe.with_suffix(".d").read_text()
            require(("src/ground/spin.rs" in deps) == (arm == "trial"), exe)
            hashes.append(digest(exe))
            print(exe.name, arm, hashes[-1], digest(src / f"examples/{exe.name}.rs"), sep=",")
        require(hashes[0] != hashes[1], hashes)


def launch(root, arm, case, n, trace):
    src, exe = binary(root, arm, case == "small")
    env = dict(os.environ, ASTRAL_PHYSICS_THREADS=str(n), ASTRAL_KSP_PARTS="",
               ASTRAL_STOCK_PARTS=str(src / "content/parts.toml"))
    if case == "small":
        args = ["trace" if trace else "time", "1", *SMALL]
    else:
        args = (["--trace"] if trace else []) + CASES[case]
    proc = subprocess.run([exe, *args], check=True, stdout=subprocess.PIPE,
                          timeout=35, stderr=subprocess.DEVNULL, env=env)
    return list(csv.DictReader(proc.stdout.decode().splitlines()))


def write(path, rows):
    with path.open("x") as dst:
        w = csv.DictWriter(dst, fieldnames=list(rows[0]), lineterminator="\n")
        w.writeheader()
        w.writerows(rows)


def nonclock(rows):
    return [{k: v for k, v in r.items() if k not in ("state", "step_ms", "step_ns")} for r in rows]


def refs(root):
    ticks = read(OLD / "ticks.csv")
    result = {c: [{k: v for k, v in r.items() if k != "case"} for r in ticks if r["case"] == c]
              for c in CASES}
    result["small"] = read(root / "base-small/control-1.csv")
    require(len(result["small"]) == 71 and all(r["limited"] == "false" for r in result["small"]),
            "missing or limited controls")
    return result


def parity(root, out, workers):
    out.mkdir()
    for n in workers:
        for case, expected in refs(root).items():
            for arm in ARMS:
                tag = f"{arm}-{case}-{n}"
                trace = launch(root, arm, case, n, True)
                if case == "small":
                    require(trace == expected, tag)
                    write(out / f"{tag}.csv", trace)
                else:
                    require(trace == [dict(tick=r["tick"], state=r["state"]) for r in expected], tag)
                    # Trace mode omits work and motion columns. Discard the
                    # clock immediately on the separate untimed check.
                    work = nonclock(launch(root, arm, case, n, False))
                    require(work == nonclock(expected), tag)
                    write(out / f"{tag}.csv", [dict(**w, state=t["state"])
                                               for w, t in zip(work, trace, strict=True)])
                print(tag, len(trace), flush=True)


def schedule(blocks):
    require(blocks > 0 and blocks % 2 == 0, "even block count required")
    rand = random.Random(SEED + blocks)
    cases = [*CASES, "small"]
    first = {}
    for case in cases:
        first[case] = [ARMS, ARMS[::-1]] * (blocks // 2)
        rand.shuffle(first[case])
    # One complete warmup per executable and input, retained but unscored.
    for case in cases:
        for arm in ARMS:
            yield -1, case, arm
    for block in range(blocks):
        rand.shuffle(cases)
        for case in cases:
            for arm in first[case][block]:
                yield block, case, arm


def clock(root, out, blocks):
    out.mkdir()
    reference = refs(root)
    for block, case, arm in schedule(blocks):
        tag = f"{block:02}-{case}-{arm}"
        print(datetime.now(timezone.utc).isoformat(), tag, flush=True)
        rows = launch(root, arm, case, 4, False)
        require(nonclock(rows) == nonclock(reference[case]), tag)
        write(out / f"{tag}.csv", rows)


if __name__ == "__main__":
    mode, path, *args = sys.argv[1:]
    root = Path(path).resolve()
    if mode == "identity":
        identities(root)
    elif mode == "check":
        parity(root, Path(args[0]), list(map(int, args[1:])))
    elif mode == "clock":
        clock(root, Path(args[0]), int(args[1]))
    else:
        raise SystemExit("identity, check or clock")

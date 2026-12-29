"""Verify the separate stock profile, guarded releases and follow-up exports."""
from pathlib import Path
import sys

from run import ARMS, digest, read, refs, require


def verify(profile, guarded, followup):
    reference = refs(guarded)
    for case, name in (("500", "500"), ("250", "250"), ("fly", "120")):
        require(read(profile / f"{name}.csv") ==
                [dict(tick=r["tick"], state=r["state"]) for r in reference[case]], case)
    ground = [r for r in reference["small"] if r["case"].startswith("ground-")]
    require(len(ground) == 31 and read(profile / "ground.csv") == ground, profile)
    print("arm,terrain,workers,small_rows,restore_rows,poses,walls,safe,empty_ok,reuse,fresh,pose_sha256,control_sha256")
    for arm, x in (("guarded", guarded), ("range", followup)):
        for n in (1, 2, 4, 5):
            checks = x / ("check-1-4" if n in (1, 4) else "check-2-5")
            for case, rows in reference.items():
                for build in ARMS:
                    p = checks / f"{build}-{case}-{n}.csv"
                    require(read(p) == rows, p)
            for mode in ("", "bed"):
                base, trial = guarded / mode, x / mode
                small = base / "base-small/control-1.csv"
                require(len(read(small)) == 71, small)
                restored = base / "resume-base/1"
                names = {f.name for f in restored.glob("*.bin")}
                require(len(names) == 147, restored)
                for root, build in ((base, "base"), (trial, "trial")):
                    snapshots = root / f"resume-{build}/{n}"
                    require(names == {f.name for f in snapshots.glob("*.bin")}, snapshots)
                    for name in names:
                        path = snapshots / name
                        require(path.read_bytes() == (restored / name).read_bytes(), path)
                # Original standalone shadow was run at 1 and 4 workers.
                if arm == "guarded" and not mode and n not in (1, 4):
                    continue
                shadow = trial / "shadow"
                totals = {}
                for ext in ["poses"] + (["walls"] if mode else []):
                    p = shadow / f"shadow-{n}.{ext}"
                    require(digest(p) == digest(shadow / f"stock-{n}.{ext}"), p)
                    require(digest(p) == digest(base / "shadow" / f"stock-{1 if n == 1 else 4}.{ext}"), p)
                    with p.open() as src:
                        totals[ext] = sum(1 for _ in src)
                for build in ("stock", "shadow"):
                    path = shadow / f"{build}-{n}.csv"
                    require(digest(path) == digest(small), path)
                counts = read(shadow / f"shadow-{n}.counts")
                stats = [sum(int(r[k]) for r in counts) for k in ("safe", "empty_ok", "reuse", "fresh")]
                print(arm, mode or "stock", n, 71, len(names), totals["poses"], totals.get("walls", 0), *stats,
                      digest(shadow / f"shadow-{n}.poses"), digest(small), sep=",")


if __name__ == "__main__":
    verify(*map(Path, sys.argv[1:]))

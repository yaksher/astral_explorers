"""Run or recheck the older dry fixtures and the private damage-copy test."""
import argparse
from hashlib import sha256
from pathlib import Path
import runpy
import subprocess

from analyze import rows, save, WORKERS
from run import environment, verify

SKID = Path(__file__).resolve().parent.parent / "skid-copy"
PAIRS = runpy.run_path(str(SKID / "run.py"))["PAIRS"]
GROUND = "flight::ground::fast_ground::fast_ground"
PAIR = "flight::intercraft::fast_pair::export_fast_pair"
VARIANTS = ("stock", "reuse")


def run(arm, out):
    pin = verify(arm)
    out.mkdir()
    for variant in VARIANTS:
        for w in WORKERS:
            root = out / variant / w
            root.mkdir(parents=True)
            env = environment(root,w)
            if variant == "stock":
                env["OPENING_CONTROL"] = "1"

            def launch(name, *args, **kwargs):
                with (root / (name+".log")).open("xb") as log:
                    subprocess.run([pin,*args,"--test-threads=1"],cwd=root,env=env | kwargs,
                                   stdout=log, stderr=subprocess.STDOUT,check=True,timeout=300)

            if variant == "reuse":
                launch("reset","fragment_snapshot_reuses_only_exact_capacity",
                       "t04_inert_copy_invalidates_", "t02_short_free_trials_", "t02_short_trials_keep_")
            launch("ground", GROUND, "--exact", GROUND_OUT=str(root))
            for case in PAIRS:
                (root/case).mkdir()
                launch(case,PAIR,"--exact","--ignored",FAST_PAIR=case,FAST_OUT=str(root/case))


def check(out, result):
    manifest = (SKID / "controls.sha256").read_bytes()
    assert sha256(manifest).hexdigest() == "ddd6f6b3328c5c2b8c3fd08ab9841e6f8e127cd88a3a444c9af6757337850b26"
    old = {k:s for s,k in (line.split() for line in manifest.decode().splitlines())}
    assert len(old) == 169
    cases = []
    for variant in VARIANTS:
        for w in WORKERS:
            root = out / variant / w
            for name in [*PAIRS,"ground"]:
                assert "ok. 1 passed; 0 failed;" in (root / (name+".log")).read_text()
            if variant == "reuse":
                log = (root/"reset.log").read_text()
                assert "fragment_snapshot_reuses_only_exact_capacity ... ok" in log
                assert "ok. 5 passed; 0 failed;" in log
            assert all(sha256((root / key).read_bytes()).hexdigest()==digest for key,digest in old.items())
            current = []
            for extra in sorted(root.glob("*/extra.bin")):
                pair = extra.parent.name in PAIRS
                table = extra.parent / ("steps.csv" if pair else "ticks.csv")
                data = list(rows(table))
                assert data and all(r["limited"] == "false" and float(r["end_s"])>float(r["start_s"])
                                    and r.get("wall_ns","")=="" for r in data)
                assert extra.stat().st_size > 0
                current.append(dict(case=extra.parent.name,steps=len(data),
                                    file=table.name,table=sha256(table.read_bytes()).hexdigest(),
                                    state_and_terrain=sha256(extra.read_bytes()).hexdigest()))
            assert len(current)==22
            assert sum(r["steps"] for r in current if r["file"]=="steps.csv")==620
            assert sum(r["steps"] for r in current if r["file"]=="ticks.csv")==147
            if cases:
                assert current==cases
            cases=current
    save(result,cases)
    print("Both workers and both arms matched 169 prior files and 22 extra streams.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out",type=Path)
    parser.add_argument("result",type=Path)
    parser.add_argument("--run",type=Path)
    args = parser.parse_args()
    if args.run:
        run(args.run.resolve(),args.out.resolve())
    check(args.out,args.result)

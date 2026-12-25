"""Collect real native CLI PNG and pass-encoding attribution.

The native output is compared to the original complete PNG, not just decoded
pixels. Timings are host thread CPU of intercepted API calls, not FPS or GPU
execution. The repeated replay's PNG is saved once after verified readbacks.
"""
import argparse
import csv
import os
from pathlib import Path
import subprocess


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("binary", type=Path)
    p.add_argument("original", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("png_profiler", type=Path)
    p.add_argument("render_profiler", type=Path)
    p.add_argument("--case", action="append", required=True)
    p.add_argument("--frames", type=int, default=6)
    a = p.parse_args()
    if a.frames < 4:
        p.error("at least two warmed frames")
    a.out.mkdir(parents=True, exist_ok=False)
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith("ASTRAL_EXPLORERS_") and k != "LD_PRELOAD"
    }
    env.update(
        LP_NUM_THREADS="1",
        ASTRAL_EXPLORERS_VULKAN_MSAA="1",
        ASTRAL_EXPLORERS_VERIFY_REPLAY=str(a.frames),
        LD_PRELOAD=f"{a.png_profiler.resolve()}:{a.render_profiler.resolve()}",
    )
    rows = {"png_encode": [], "render_pass": []}
    for case in a.case:
        dest = a.out / f"{case}.png"
        r = subprocess.run(
            [a.binary.resolve(), "--replay-frame", a.original / f"{case}.kfr", dest],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        )
        (a.out / f"{case}.log").write_text(r.stderr)
        if (
            f"{a.frames} identical Vulkan replay frames" not in r.stderr
            or "Vulkan MSAA: 1" not in r.stderr
            or "SDL GPU driver: vulkan" not in r.stderr
            or dest.read_bytes() != (a.original / f"{case}.png").read_bytes()
        ):
            raise ValueError(f"incomplete or changed native replay: {case}")
        parsed = list(csv.reader(r.stderr.splitlines()))
        for tag, count in (
            ("png_encode", (1, 2)),
            ("render_pass", (a.frames,)),
        ):
            values = [x[1:] for x in parsed if x[:1] == [tag]]
            if len(values) not in count:
                raise ValueError(f"missing {tag} samples in {case}")
            rows[tag].extend((case, *x) for x in values)
        print("exact replay", case, flush=True)
    for tag, fields in (
        ("png_encode", "case,mode,width,height,ok,png_bytes,thread_cpu_ns"),
        (
            "render_pass",
            "case,frame,render_passes,copy_passes,compute_passes,draws,pipelines,"
            "uniforms,uniform_bytes,duplicate_uniforms,duplicate_bytes,"
            "render_cpu_ns,copy_cpu_ns,compute_cpu_ns,submit_cpu_ns,total_cpu_ns",
        ),
    ):
        with (a.out / f"{tag}.csv").open("w") as f:
            f.write(fields + "\n")
            csv.writer(f, lineterminator="\n").writerows(rows[tag])


if __name__ == "__main__":
    main()

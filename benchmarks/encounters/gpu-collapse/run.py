"""Short offline controls. Only the explicit 'time' job collects clocks."""
import argparse
import csv
import hashlib
import math
import os
from pathlib import Path
import random
import re
import statistics
import subprocess
import time

HERE = Path(__file__).resolve().parent
BIN = HERE.parents[2] / "target/gpu-collapse/solver"


def rows(root, name):
    with (root / f"{name}.csv").open() as stream:
        return list(csv.DictReader(stream))


def digest(name):
    return hashlib.sha256(name.read_bytes()).hexdigest()


def simulate(root, scene, mode, ticks, steps, *, cpu=False, timing=False, batch=1,
             trace=True, extra=(), expect=True):
    args = [BIN, "--scene", scene, "--mode", mode, "--ticks", str(ticks),
            "--substeps", str(steps), "--out", root, "--batch", str(batch), *extra]
    if trace:
        args.append("--trace")
    if cpu:
        args.append("--cpu")
    if timing:
        args.append("--timing")
        start = time.perf_counter()
    deadline = os.getenv("METAL_STOP_AT")
    timeout = float(deadline) - time.time() if deadline else None
    if timeout is not None and timeout < 2:
        raise RuntimeError("insufficient reserved time to start another process")
    proc = subprocess.run(args, capture_output=True, text=True, timeout=timeout)
    end = (time.perf_counter() - start) * 1000 if timing else None
    if expect and proc.returncode:
        raise RuntimeError(f"{root}: {proc.stderr}")
    root.parent.mkdir(exist_ok=True, parents=True)
    root.with_suffix(".log").write_text(proc.stdout + proc.stderr)
    return proc, end


def table(path, data):
    with path.open("w", newline="") as out:
        writer = csv.DictWriter(out, list(data[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(data)


def controls(root):
    t02 = HERE / "examples/t02.scene"
    for cpu in (False, True):
        dest = root / ("cpu" if cpu else "metal")
        simulate(dest, t02, "elastic", 1, 16, cpu=cpu)
        hit, = rows(dest, "events")
        assert hit["kind"] == "contact" and float(hit["impulse"]) == 10000
        assert abs(float(hit["time"]) - .00095) * 20000 < .001
        assert abs(float(hit["gap"])) < .001
        assert float(rows(dest, "stats")[-1]["kinetic_j"]) == 0
    column = HERE / "examples/column.scene"
    for mode in ("elastic", "brittle", "crush", "crush-repeat"):
        dest = root / mode
        simulate(dest, column, mode.split("-")[0], 4, 32)
        links = rows(dest, "bonds")
        assert len(links) == 12 * 5 and len(rows(dest, "nodes")) == 8 * 5
        assert any(int(r["broken"]) for r in links) == (mode != "elastic")
        assert any(float(r["rest"]) < float(r["rest0"]) for r in links) == mode.startswith("crush")
        for link in range(12):
            hist = links[link::12]
            for a, b in zip(hist, hist[1:]):
                assert int(a["broken"]) <= int(b["broken"])
                assert float(a["rest"]) >= float(b["rest"])
        assert all(float(r["impulse"]) >= 0 for r in rows(dest, "events"))
    for name in ("events", "stats", "nodes", "bonds"):
        assert digest(root / "crush" / f"{name}.csv") == digest(root / "crush-repeat" / f"{name}.csv")
    dest = root / "tiny"
    proc, _ = simulate(dest, column, "crush", 1, 32, extra=("--capacity", "1"), expect=False)
    assert proc.returncode and "fault mask 1," in proc.stderr
    assert len(rows(dest, "stats")) == 1
    print("T02, collapse modes, replay and one-record overflow passed")


def pilot(root, fixtures):
    # Same initial packet and nominal durations, independent command queues.
    # Reversed order within paired blocks, no trace or diagnostic rebuilds.
    rng = random.Random(64312)
    workloads = [(name, batch) for name in ("saturn-coarse-head-500",
                 "saturn-fine-offset-250", "ring") for batch in (1, 8)]
    order = {k: [False, True] * 3 for k in workloads}
    for v in order.values():
        rng.shuffle(v)
    processes, samples = [], []
    for block in range(6):
        rng.shuffle(workloads)
        for name, batch in workloads:
            first = order[name, batch][block]
            for cpu in (first, not first):
                ticks = 10 if name == "ring" else 2
                backend = "cpu" if cpu else "metal"
                dest = root / f"{block}-{name}-{batch}-{backend}"
                proc, elapsed = simulate(dest, fixtures / f"{name}.scene", "crush", ticks, 32,
                                        cpu=cpu, batch=batch, trace=False, timing=True, expect=False)
                detail = dict(repetition=block, scene=name, copies=batch, first=int(cpu == first),
                              backend=backend, seq=len(processes))
                data = dict(re.findall(r"(\w+_ms)=(\S+)", proc.stdout))
                processes.append(dict(detail, exit=proc.returncode, process_ms=elapsed,
                                      **{k: data.get(k, "") for k in ("input_ms", "setup_ms", "allocation_ms",
                                                                    "upload_ms", "elapsed_including_csv_ms")},
                                      failure=proc.stderr.strip()))
                if not proc.returncode:
                    states = rows(dest, "stats")
                    times = rows(dest, "wall")
                    assert len(times) == ticks and len(states) == ticks + 1
                    for state, sample in zip(states[1:], times):
                        count = {k: state[k] for k in ("epochs", "contacts", "floor", "yields", "breaks",
                                                       "checks", "narrow", "path_depth", "end_depth")}
                        samples.append({**detail, **sample, **count})
                table(root / "process.csv", processes)
                if samples:
                    table(root / "samples.csv", samples)
    summarize(root)


def summarize(root):
    samples = rows(root, "samples")
    processes = rows(root, "process")
    groups = []
    for key in sorted(set((x["scene"], x["copies"], x["backend"]) for x in processes)):
        def select(data):
            return [x for x in data if tuple(x[k] for k in ("scene", "copies", "backend")) == key]
        all_runs = select(processes)
        ok = [x for x in all_runs if x["exit"] == "0"]
        for part in ("first", "later"):
            work = [r for r in select(samples) if (r["tick"] == "1") == (part == "first")]
            def center(data, k):
                return round(statistics.median(float(r[k]) for r in data), 6) if data else ""
            groups.append(dict(scene=key[0], batch=key[1], backend=key[2], tick=part,
                          processes=len(ok), failed=len(all_runs)-len(ok), n=len(work),
                          **{k: center(ok, k) for k in ("input_ms", "setup_ms", "allocation_ms", "upload_ms",
                                                       "process_ms")},
                          **{k: center(work, k) for k in ("bytes", "gpu_ms", "compute_wait_ms", "read_ms",
                                                         "total_ms", "csv_ms", "epochs", "contacts")},
                          outside_gpu_ms=statistics.median(float(r["total_ms"])-float(r["gpu_ms"])
                                                           for r in work) if work else "",
                          worst_ms=max((float(r["total_ms"]) for r in work), default="")))
    table(root / "cost.csv", groups)


def balance(nodes):
    p = [0.] * 3
    l = [0.] * 3
    for node in nodes:
        x = [float(node[k]) for k in "xyz"]
        v = [float(node["v" + k]) * float(node["mass"]) for k in "xyz"]
        for i in range(3):
            p[i] += v[i]
            l[i] += x[i-2] * v[i-1] - x[i-1] * v[i-2]
    return p, l


def reduce_case(scene, dest, mode, steps, ticks, proc):
    states = rows(dest, "stats")
    history = rows(dest, "nodes")
    edges = rows(dest, "bonds")
    events = rows(dest, "events")
    assert len(states) == ticks + 1 if not proc.returncode else len(states) <= ticks
    assert len(history) % len(states) == len(edges) % len(states) == 0
    n, m = len(history) // len(states), len(edges) // len(states)
    p, l = balance(history[:n])
    dp = dl = 0
    for t, r in enumerate(states):
        part = history[t*n:(t+1)*n]
        assert all(u["id"] == v["id"] and u["mass"] == v["mass"] for u, v in zip(history, part))
        p[1] += float(r["external_y"])
        l[0] += float(r["angular_x"])
        l[2] += float(r["angular_z"])
        a, b = balance(part)
        dp, dl = max(dp, math.dist(a, p)), max(dl, math.dist(b, l))
    end = states[-1]
    parent = list(range(n))

    def root(i):
        while parent[i] != i:
            i = parent[i]
        return i

    for bond in edges[len(edges)-m:]:
        if bond["broken"] == "0":
            parent[root(int(bond["a"]))] = root(int(bond["b"]))
    hits = [r for r in events if r["kind"] == "contact"]
    first = next((r for r in hits if history[int(r["a"])]["craft"] != history[int(r["b"])]["craft"]), None)
    assert all(float(r["impulse"]) > 0 for r in hits)
    assert all(float(r["time"]) <= float(q["time"]) for r, q in zip(events, events[1:]))
    if proc.returncode and "device fault mask" not in proc.stderr:
        raise RuntimeError(proc.stderr)
    return dict(scene=scene.stem, mode=mode, steps=steps, requested=ticks, completed=len(states)-1,
                nodes=n, links=m, groups=len(set(map(root, parent))),
                set_links=sum(float(b["rest"]) < float(b["rest0"]) for b in edges[len(edges)-m:]),
                first_s=first["time"] if first else "",
                first_pair=(first["a"]+"/"+first["b"]) if first else "",
                peak_dp=dp, peak_dl=dl,
                **{k: sum(int(s[k]) for s in states) for k in ("contacts", "floor", "yields", "breaks",
                                                                  "epochs", "checks", "bounds")},
                **{k: max(float(s[k]) for s in states) for k in ("path_depth", "max_depth", "max_closing")},
                last_depth=end["end_depth"], max_rounded_gap=max([float(r["gap"]) for r in hits]+[0]),
                **{k: end[k] for k in end if k.endswith("_j")},
                input_sha=digest(scene), nodes_sha=digest(dest/"nodes.csv"),
                bonds_sha=digest(dest/"bonds.csv"), events_sha=digest(dest/"events.csv"),
                failure=proc.stderr.strip())


def study(root, fixtures):
    cases = [(s, mode, 32, 4) for s in ("saturn-coarse-head-500", "saturn-fine-offset-250",
              "saturn-coarse-head-250", "saturn-fine-offset-500")
             for mode in ("elastic", "brittle", "crush")]
    cases += [(s, "crush", 32, 4) for s in ("saturn-coarse-probe", "saturn-fine-probe", "ring")]
    cases += [(s, "crush", 64, 4) for s in ("saturn-coarse-head-500", "saturn-fine-offset-250")]
    cases += [("release-return", "brittle", 32, 2)]
    cases += [(s, "crush", h, 4) for s in ("bar", "bar-crush", "bar-snap")
              for h in (16, 32, 64, 128, 256)]
    records = []
    for name, mode, steps, ticks in cases:
        scene = fixtures / (name + ".scene")
        dest = root / f"{name}-{mode}-{steps}"
        proc, _ = simulate(dest, scene, mode, ticks, steps, expect=False)
        records.append(reduce_case(scene, dest, mode, steps, ticks, proc))
        table(root / "study.csv", records)
        print(dest.name, records[-1]["completed"], "/", ticks, proc.stderr.strip(), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("job", choices=["controls", "study", "time"])
    parser.add_argument("out", type=Path)
    parser.add_argument("--fixtures", type=Path, default=HERE / "fixtures/generated")
    args = parser.parse_args()
    args.out.mkdir(parents=True)
    if args.job == "controls":
        controls(args.out)
    elif args.job == "study":
        study(args.out, args.fixtures)
    else:
        pilot(args.out, args.fixtures)


if __name__ == "__main__":
    main()

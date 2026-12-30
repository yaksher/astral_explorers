"""Metal eligibility checks and reserved one-shot pilot for 51-terrain-cost."""
import csv
import hashlib
from datetime import datetime
from pathlib import Path
import shutil
import subprocess
import sys
import time

from audit import sources

if not __debug__:
    raise RuntimeError("Assertions required")

here = Path(__file__).resolve().parent
repo = here.parents[2]
root = Path(sys.argv[1]).resolve()
checks = root / "checks"
order = here.parent / "shore-time/order.csv"
tapes = {speed: root / "fixtures" / f"strike-{speed}.kmr" for speed in ("500", "250")}
tapes["lune"] = repo / "benchmarks/mission/lune.kmr"
prefixes = {"500": (32, 37, 38, 39), "250": (98,), "lune": ()}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def rows(path):
    return list(csv.DictReader(path.read_text().splitlines()))


def executable(arm):
    return root / arm / "astral-explorers"


def launch(path, arm, case=None, n=181, replay=True, timeout=90):
    path.mkdir(parents=True)
    for child in ("home", "tmp"):
        (path / child).mkdir()
    env = dict(HOME=str(path / "home"), CFFIXED_USER_HOME=str(path / "home"),
               TMPDIR=str(path / "tmp") + "/", ASTRAL_PHYSICS_THREADS="4",
               ASTRAL_KSP_PARTS="", ASTRAL_STOCK_PARTS=str(repo / "content/parts.toml"),
               ASTRAL_EXPLORERS_PANEL="1")

    def command(name, args, **extra):
        with (path / name).open("xb") as output, (path / (name + ".err")).open("xb") as err:
            subprocess.run([executable(arm), *args], cwd=path, env={**env, **extra},
                           stdout=output, stderr=err, check=True, timeout=timeout)

    if case is None:
        command("mission.txt", ["--mission"])
        return
    command("frames.csv", ["--capture", "frame.png", "timeline", tapes[case], "0", "steps.csv"],
            ASTRAL_EXPLORERS_PROFILE=str(n), ASTRAL_EXPLORERS_PROFILE_CPU="1",
            ASTRAL_EXPLORERS_RECORD_FRAME=str(path / "frame.kfr"))
    host = (path / "frames.csv.err").read_text()
    assert "Apple M3 Max offscreen output 3456x2234, scene 3456x2234, depth 3456x2234, 4x MSAA" in host
    if not replay:
        assert "thermal state 0, low power 0" in host
    steps, frames = rows(path / "steps.csv"), rows(path / "frames.csv")
    assert len(steps) == n + 30 and len(frames) == n
    assert all(int(s["frame"]) == i and int(s["tick"]) == max(i + 1, 0)
               for i, s in enumerate(steps, -30))
    assert all(int(f["frame"]) == i and f["in_flight"] == "1" for i, f in enumerate(frames))
    if replay:
        command("replay.log", ["--replay-frame", "frame.kfr", "replay.png"])
        assert (path / "frame.png").read_bytes() == (path / "replay.png").read_bytes()
    if arm.startswith("observe-"):
        events = [s for s in host.splitlines() if s.startswith(("sim ", "stream ", "packet "))]
        assert [s.split()[0] for s in events] == ["sim", "stream", "packet"] * (n + 30)
        assert events[-1].split()[1] == digest(path / "frame.kfr")
        (path / "packets.txt").write_text("\n".join(events) + "\n")
    with (path / "hashes.txt").open("x") as out:
        for file in ("frame.kfr", "frame.png", "frames.csv", "frames.csv.err", "steps.csv"):
            print(digest(path / file), file, file=out)


def matches(path, case, endpoint=None, arm="ordinary"):
    ref = checks / arm / case
    for name in ("steps.csv", "frames.csv"):
        observed = rows(path / name)
        expected = rows(ref / name)[:len(observed)]
        if name == "steps.csv":
            fields = set(expected[0]) - {"step_ns", "step_cpu_ns"}
        else:
            # Offscreen hitch is a timing field (end_to_end_ms > 33.33).
            # Validate it per run, allowing the six-decimal CSV rounding tie.
            for row in observed:
                wall = float(row["end_to_end_ms"])
                assert wall == 33.33 or int(row["hitch"]) == (wall > 33.33)
            fields = {"frame", "patches", "in_flight", "target_ms", "visible", "presented_ms",
                      "interval_ms"}
        for left, right in zip(observed, expected, strict=True):
            assert all(left[k] == right[k] for k in fields), (path, name, left, right)
    if endpoint is not None:
        for name in ("frame.kfr", "frame.png"):
            assert (path / name).read_bytes() == (endpoint / name).read_bytes(), (path, name)


def control(arm, cases):
    folder = checks / ("ordinary" if arm == "base" else arm)
    if not arm.startswith("observe-") and "lune" in cases:
        launch(folder / "mission", arm)
        assert (folder / "mission/mission.txt").read_bytes() == (checks / "ordinary/mission/mission.txt").read_bytes()
    for case in cases:
        path = folder / case
        print(arm, case, flush=True)
        launch(path, arm, case)
        matches(path, case, checks / "ordinary" / case)
        if arm.startswith("observe-"):
            streams = (path / "packets.txt").read_text().splitlines()[1::3]
            deferred = [i for i, s in enumerate(streams, -30) if i >= 0 and int(s.split()[5])]
            print(case, "deferred", deferred, flush=True)
            if arm == "observe-trial":
                assert (path / "packets.txt").read_bytes() == (checks / "observe-base" / case / "packets.txt").read_bytes()
            continue
        for index in prefixes[case]:
            name = f"{case}-{index}"
            prefix = folder / name
            print(arm, name, flush=True)
            launch(prefix, arm, case, index + 1)
            matches(prefix, case, checks / "ordinary" / name)
    print("verified", arm, flush=True)


def identity():
    sources(root)
    assert (checks / "ordinary/mission/mission.txt").read_bytes() == (checks / "trial/mission/mission.txt").read_bytes()
    assert "Landed" in (checks / "trial/mission/mission.txt").read_text()
    tests = (root / "test.log").read_text()
    for name in ("grouped_cones_match_ordered_search_at_edges_and_distant_clusters",
                 "mesh_apron_and_ordered_edit_tiles_match_direct_sampling"):
        assert name + " ... ok" in tests
    assert tests.count("test result: ok.") == 2
    assert digest(order) == "15b5c819fe033b31b7d9ffc339a6b9530445add55174d2651cbd9b0ccaaeb3ba"
    for arm in ("base", "trial", "observe-base", "observe-trial"):
        for file in (executable(arm), root / arm / "source.patch"):
            yield f"{digest(file)} {file.relative_to(root)}"
    for case, tape in tapes.items():
        yield f"{digest(tape)} {case}.kmr"
        for arm in ("ordinary", "trial", "observe-base", "observe-trial"):
            path = checks / arm / case
            matches(path, case, checks / "ordinary" / case)
            yield f"{digest(path / 'hashes.txt')} {arm}/{case}/hashes.txt"
        left = checks / "observe-base" / case / "packets.txt"
        assert left.read_bytes() == (checks / "observe-trial" / case / "packets.txt").read_bytes()
        yield f"{digest(left)} {case}/packets.txt"
        packets = left.read_text().splitlines()[2::3]
        for index in prefixes[case]:
            name = f"{case}-{index}"
            path = checks / "ordinary" / name
            matches(checks / "trial" / name, case, path)
            assert digest(path / "frame.kfr") == packets[index + 30].split()[1]
            yield f"{digest(path / 'frame.kfr')} {name}.kfr"
            yield f"{digest(path / 'frame.png')} {name}.png"
    for file in (repo / "content/parts.toml", order, order.with_name("reduce.py"), here / "PLAN.md",
                 here / "run.py", here / "audit.py", here / "results.py", here / "controls.py",
                 here / "candidate.patch", here / "observer.patch", here / "fixtures.py", here / "build.sh"):
        yield f"{digest(file)} {file.relative_to(repo)}"


def verify():
    assert "\n".join(identity()) + "\n" == (here / "identity.txt").read_text()
    assert shutil.disk_usage(root).free > 2 * 1024**3
    print("verified identities", flush=True)


def reserved(start):
    series = root / "series"
    assert (series / "preflight.log").stat().st_size
    verify()
    deadline = start + 350
    delay = start - time.time()
    assert 0 <= delay <= 120
    time.sleep(delay)
    runs = series / "runs"
    runs.mkdir()
    for row in rows(order):
        assert time.time() < deadline - 8 and shutil.disk_usage(root).free > 2 * 1024**3
        path = runs / row["launch"]
        arm, case = row["arm"], row["case"]
        print("launch", path.name, arm, case, time.time(), flush=True)
        launch(path, arm, case, replay=False, timeout=deadline - time.time() - 2)
        matches(path, case, checks / "ordinary" / case)
        for file in ("frame.kfr", "frame.png"):
            (path / file).unlink()
        print("ok", path.name, time.time(), flush=True)
    verify()
    assert time.time() < deadline
    print("complete", time.time(), flush=True)


if __name__ == "__main__":
    mode = sys.argv[2]
    if mode == "reserved":
        reserved(datetime.fromisoformat(sys.argv[3]).timestamp())
    elif mode == "pin":
        print(*identity(), sep="\n")
    elif mode == "verify":
        verify()
    else:
        assert mode in ("base", "trial", "observe-base", "observe-trial")
        control(mode, sys.argv[3:] or tapes)

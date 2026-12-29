"""Replay ordinary tick publications and the independent small-craft controls."""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from prepare import HERE, ROOT

PAIR = "79a9288a52c85532029a6a8c36bc2e8e90d97c85"
TESTS = """
fast_ground::fast_ground high_speed_graze_between_clear_endpoints
lunar_relief_between_clear_endpoints t07_clear_prefix_inside_response_tolerance_still_needs_a_sweep
tilted_lunar_strike_stops_at_the_same_footprint_as_the_map
tank_slam_and_slide_leave_distinct_edits_but_soft_landing_is_clean flight::tests::guided_landing
t07_overhanging_arm_rotates_past_a_wall_edge tower_keeps_wall_first_pairs_when_a_stack_spans_multiple_decks
t07_grazing_a_nearby_edit_finishes_in_one_search t07_first_contact_when_only_one_normal_sample_crosses_an_edit
t07_forecast_keeps_the_first_rim_across_search_retries t07_terrain_rolling_hull_and_debris_slow_to_rest
t07_rocking_ring_settles_on_both_edges t07_saturn_v_rests_on_the_deck_until_throttle_up
t07_excavation_wakes_only_affected_supports_after_reload
""".split()


def build(root, source):
    env = dict(os.environ, CARGO_BUILD_JOBS="1", CARGO_INCREMENTAL="0", RUSTC_WRAPPER="",
               CARGO_PROFILE_TEST_OPT_LEVEL="0", CARGO_PROFILE_TEST_DEBUG="0",
               CARGO_TARGET_DIR=str(root / "build"))
    cmd = ["cargo", "test", "--frozen", "--offline", "--no-default-features", "--lib",
           "--no-run", "--message-format=json-render-diagnostics"]
    report = subprocess.check_output(cmd, cwd=source, env=env, timeout=240)
    exe, = [r["executable"] for r in map(json.loads, report.splitlines())
            if r.get("executable") and r["profile"]["test"]]
    return exe


def check(exe, source, names, expected, **settings):
    run = subprocess.check_output([exe, "--test-threads=1", *names], cwd=source, timeout=125,
                                  env=dict(os.environ, ASTRAL_PHYSICS_THREADS="1", **settings))
    print(run.decode())
    assert f"test result: ok. {expected} passed;" in run.decode()


def ground(root, plain):
    source = root / "trial/source"
    replay = root / "replay"
    replay.mkdir()
    check(build(root, source), source, TESTS, len(TESTS), GROUND_OUT=str(replay))
    files = {p.relative_to(replay) for p in replay.glob("*/*")}
    assert files == {p.relative_to(plain) for p in plain.glob("*/*") if p.name != "test.log"}
    assert len(files) == 147 + 8
    for path in files:
        assert (plain / path).read_bytes() == (replay / path).read_bytes(), path
    print("147 matching ground publications, 8 matching work logs")


def pair(root):
    directory = root / "pair"
    source = directory / "source"
    subprocess.run([sys.executable, "-B", HERE / "prepare.py", source, "--patch", HERE / "free.patch"],
                   check=True, cwd=ROOT)
    for file in ["src/intercraft.rs", "src/intercraft/fast_pair.rs", "run.py", "baseline/digests.csv"]:
        path = file if file.startswith("src/") else f"benchmarks/encounters/high-speed/pair/{file}"
        dest = source / file if file.startswith("src/") else directory / Path(file).name
        dest.write_bytes(subprocess.check_output(["git", "show", f"{PAIR}:{path}"], cwd=ROOT))
    binary = build(root, source)
    check(binary, source, ["t02_fast_pair"], 2)
    subprocess.run([sys.executable, "-B", directory / "run.py", binary, directory / "replay"],
                   check=True, cwd=source, timeout=180)
    count = 0
    with (directory / "digests.csv").open() as f:
        for row in csv.DictReader(f):
            if row["file"] == "steps.csv":
                data = (directory / "replay" / row["case"] / "steps.csv").read_bytes()
                assert hashlib.sha256(data).hexdigest() == row["sha256"], row["case"]
                count += len(data.splitlines()) - 1
    assert count == 620
    print("620 matching orbital requests")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("root", type=Path)
    parser.add_argument("plain", type=Path, help="plain/ from the 23-fast-ground driver")
    args = parser.parse_args()
    ground(args.root.resolve(), args.plain.resolve())
    pair(args.root.resolve())

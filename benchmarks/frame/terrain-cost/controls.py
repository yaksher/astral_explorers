"""Derive the portable untimed checks from the retained Metal controls."""
import csv
import sys

from run import checks, digest, matches, prefixes, rows


def check_capture(path, case, ref, frame):
    names = ["frame.kfr", "frame.png", "frames.csv", "frames.csv.err", "steps.csv"]
    assert (path / "hashes.txt").read_text().splitlines() == [
        f"{digest(path / name)} {name}" for name in names]
    assert (path / "frame.png").read_bytes() == (path / "replay.png").read_bytes()
    assert len(rows(path / "steps.csv")) == frame + 31
    assert len(rows(path / "frames.csv")) == frame + 1
    matches(path, case, ref)


def observer(case):
    both = []
    for arm in ("observe-base", "observe-trial"):
        path = checks / arm / case
        check_capture(path, case, checks / "ordinary" / case, 180)
        events = [s for s in (path / "frames.csv.err").read_text().splitlines()
                  if s.startswith(("sim ", "stream ", "packet "))]
        assert [s.split()[0] for s in events] == ["sim", "stream", "packet"] * 211
        assert events == (path / "packets.txt").read_text().splitlines()
        both.append(events)
    assert both[0] == both[1]
    return [s.split() for s in both[0][1::3]], [s.split()[1] for s in both[0][2::3]]


writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["case", "frame", "generated", "admitted", "leaves", "deferred",
                 "groves_invalidated", "evicted", "resident", "remaining", "display_revision",
                 "stream_sha256", "kfr_sha256", "png_sha256"])
for case, frames in prefixes.items():
    stream, packets = observer(case)
    deferred = [i for i, s in enumerate(stream[30:]) if int(s[5])]
    assert deferred == {"500": [37, 38, 39], "250": [98], "lune": []}[case]
    total = sum(int(s[2]) for s in stream)
    advancing = sum(int(s[2]) for s in stream[30:])
    print(case, "all grids", total, "advancing", advancing, "posts", 121 * total,
          file=sys.stderr)
    for frame in (*frames, 180):
        name = case if frame == 180 else f"{case}-{frame}"
        ref = checks / "ordinary" / name
        for arm in ("ordinary", "trial"):
            check_capture(checks / arm / name, case, ref, frame)
        assert packets[frame + 30] == digest(ref / "frame.kfr")
        event = stream[frame + 30]
        writer.writerow([case, frame, *event[2:11], event[1], packets[frame + 30],
                         digest(ref / "frame.png")])

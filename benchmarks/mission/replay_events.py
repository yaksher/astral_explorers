"""Check the guided lunar event ticks in a mission_replay --record-only log."""
import argparse
import math
from pathlib import Path
import re

from checkpoint_images import case_settings
from frames import WINDOWS

PHASE = re.compile(
    r"lune (\d+) (\w+) (\w+) t=(\S+) stages=(\d+) topology=(\d+) "
    r"thrust=(true|false) contacts=(\d+)"
)
EVENTS = ("stage1", "stage2", "stage3", "map", "descent", "end")
NAMES = ("first stage cut", "second stage cut", "third stage cut", "Moon entry", "descent ignition", "touchdown")


def observed_events(lines):
    # The guided Saturn starts on Earth with four stages and no
    # contacts. mission_replay emits a phase line whenever any of these
    # fields changes, and the stopping tick, but not necessarily tick zero.
    prev_tick, body, stages, contacts = 0, "Earth", 4, 0
    # The capture burn and later throttle pulses also start on Moon.
    # Look for the first rising edge inside the shared descent window.
    _, start, length = WINDOWS["descent"]
    thrust = False
    cuts, entry, descent, touchdown = [], None, None, None
    for line in lines:
        if not re.match(r"lune \d", line):
            continue  # group payloads, timing, and other flight names
        m = PHASE.fullmatch(line.rstrip())
        if m is None:
            raise ValueError(f"Malformed lunar phase line: {line.rstrip()}")
        tick, new_body, status, seconds, new_stages, _, new_thrust, new_contacts = m.groups()
        tick, new_stages, new_contacts = map(int, (tick, new_stages, new_contacts))
        if tick <= prev_tick or not math.isfinite(float(seconds)):
            raise ValueError(f"Invalid lunar phase tick/time: {tick} {seconds}")
        if not 1 <= new_stages <= stages or new_contacts < contacts:
            raise ValueError(f"Invalid lunar stage/contact counters at tick {tick}")
        cuts.extend([tick] * (stages - new_stages))
        if body == "Earth" and new_body == "Moon" and entry is None:
            entry = tick
        firing = new_thrust == "true"
        if (new_body == "Moon" and not thrust and firing and descent is None
                and start < tick <= start + length):
            descent = tick
        thrust = firing
        if status == "Landed" and new_body == "Moon" and touchdown is None:
            touchdown = tick
        prev_tick, body, stages, contacts = tick, new_body, new_stages, new_contacts
    return (*((cuts + [None, None, None])[:3]), entry, descent, touchdown)


def check(lines):
    got = observed_events(lines)
    expected = [case_settings("lune-" + event)[1] for event in EVENTS]
    for name, actual, wanted in zip(NAMES, got, expected, strict=True):
        if actual != wanted:
            raise ValueError(f"{name}: expected tick {wanted}, observed tick {actual if actual is not None else 'missing'}")
    return dict(zip(NAMES, got, strict=True))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    args = parser.parse_args()
    with args.log.open() as f:
        for event, tick in check(f).items():
            print(f"{event}: tick {tick} matches")

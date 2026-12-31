"""Hold the project lock for a single manually released writer series."""
from datetime import datetime, timedelta, timezone
from hashlib import sha256
import os
from pathlib import Path
import select
import signal
import subprocess
import sys
import traceback

from host import HERE, OUT, check, utc

FROZEN = HERE.parent / "writer-drift"
sys.path.insert(0, str(FROZEN))
from series import check_pin, collect
from verify import require, verify

SOURCE = "f84d44cf535471c7e205257dc3fd828d93f2856f"
CONTROL_SHA = "e69938063d2abf952be6cf29f67134b1d090ae2f873e15663967ac51cb83a8d6"
DRIFT = OUT.parent / "23-writer-drift"
PIN = DRIFT / "pin4"


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def identity():
    print("verify", utc())
    for path in sorted(FROZEN.glob("*.py")):
        original = subprocess.check_output(["git", "show", f"{SOURCE}:benchmarks/encounters/writer-drift/{path.name}"])
        require(path.read_bytes() == original, path)
        print(digest(path), path.name)
    manifest = HERE / "controls.sha256"
    require(digest(manifest) == CONTROL_SHA, "controls manifest changed")
    for line in manifest.read_text().splitlines():
        expected, name = line.split("  ")
        require(digest(DRIFT / name) == expected, name)
        print(expected, name)
    for case in ("500", "250", "fly"):
        for arm in ("4", "trace", "input", "1"):
            verify(DRIFT / "final" / f"{case}-{arm}", case)
    require((DRIFT / "order.csv").read_bytes() ==
            subprocess.check_output([sys.executable, "-B", FROZEN / "series.py"]), "changed order")
    check_pin(PIN)
    require(not (PIN / "content").exists(), "content would shadow controlled stock parts")
    subprocess.run(["/usr/bin/codesign", "--verify", "--strict", "--verbose=2", PIN / "writer"], check=True)
    print(digest(PIN / "writer"), "writer", utc())


def record_identity(log):
    log.flush()
    subprocess.run([sys.executable, "-Bu", __file__, "verify"], stdout=log,
                   stderr=subprocess.STDOUT, check=True, timeout=15)


def expired(*_):
    raise TimeoutError("360 s absolute cap reached")


def run():
    start = datetime.now(timezone.utc)
    target = OUT / ("window-" + start.strftime("%H%M%S"))
    target.mkdir()
    require(not (OUT / "raw").exists(), "series already started")
    until = start + timedelta(seconds=120)
    print("Acquired UTC", start.isoformat(), "GO deadline UTC", until.isoformat(), flush=True)
    with (target / "window.log").open("x") as log:
        def note(*args):
            print(utc(), *args, file=log, flush=True)
            print(utc(), *args, flush=True)

        note("Awaiting explicit GO until", until.isoformat())
        if not select.select([sys.stdin], [], [], 119)[0] or sys.stdin.readline().strip() != "GO":
            note("Cancelled or expired before GO")
            return
        require(datetime.now(timezone.utc) < until, "expired before GO")
        note("GO received")
        try:
            record_identity(log)
            check(target / "preflight.log")
            note("Preflight passed. Beginning 34 processes")
            os.environ["WRITER_WINDOW"] = "granted"
            signal.signal(signal.SIGALRM, expired)
            signal.setitimer(signal.ITIMER_REAL, 360)
            try:
                collect(PIN, OUT / "raw")
                note("Series complete")
            finally:
                signal.setitimer(signal.ITIMER_REAL, 0)
                os.environ.pop("WRITER_WINDOW", None)
                note("Clocks stopped")
                check(target / "postflight.log")
                record_identity(log)
                note("Postflight passed")
        except BaseException:
            traceback.print_exc(file=log)
            note("Invalid or incomplete screen")
            raise
        finally:
            note("Releasing lock")


if __name__ == "__main__":
    if sys.argv[1:] == ["verify"]:
        identity()
    elif sys.argv[1:] == ["reserve"]:
        run()
    else:
        raise ValueError("Use reserve.sh")

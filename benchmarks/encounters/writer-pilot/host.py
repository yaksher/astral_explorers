"""Read whole-host health. Record executable names, never command arguments."""
from datetime import datetime, timezone
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
OUT = HERE.parents[2] / "dist/23-writer-pilot"
COMPETITORS = {"rustc", "clang", "clang++", "ld", "ld64", "xcodebuild", "skid_time",
               "saturn_crash", "astral-explorers", "astral-explor", "writer", "metal"}
INDEX = {"mds", "mds_stores", "mdworker", "mdworker_shared", "mdsync", "corespotlightd"}


def utc():
    return datetime.now(timezone.utc).isoformat(timespec="milliseconds")


def output(*cmd):
    return subprocess.check_output(cmd, text=True, timeout=15)


def processes():
    rows = []
    for line in output("/bin/ps", "-A", "-o", "pcpu=,ucomm=").splitlines():
        fields = line.split(None, 1)
        if len(fields) == 2:
            cpu, name = fields
            rows.append((float(cpu), name.strip()))
    if not rows:
        raise RuntimeError("missing process sample")
    return sorted(rows, reverse=True)


def busy(rows):
    # ps measures % of one logical CPU. Ignore dormant Cargo lock waiters.
    issues = {name for cpu, name in rows if name in COMPETITORS or name == "cargo" and cpu >= 10}
    if sum(cpu for cpu, name in rows if name in INDEX) >= 10:
        issues.add("indexing")
    if any(cpu >= 85 for cpu, name in rows if name not in INDEX):
        issues.add("heavy process")
    return sorted(issues)


def screen(text, free, rows):
    issues = busy(rows)
    idle = [float(x) for x in re.findall(r"([\d.]+)% idle", text)][1:]
    if len(idle) != 4 or min(idle) < 85:
        issues.append("idle")
    modes = re.findall(r"(?m)^\s*(?:low)?powermode\s+(\d+)\s*$", text)
    if "AC Power" not in text or set(modes) != {"0"}:
        issues.append("power")
    if "No thermal warning" not in text or "No performance warning" not in text:
        issues.append("thermal")
    if free < 1152 * 1024**2:
        issues.append("space")
    return idle, issues


def check(path):
    with path.open("x") as log:
        print(utc(), file=log)
        text = output("/usr/sbin/sysctl", "hw.model", "hw.logicalcpu", "hw.activecpu")
        text += output("/usr/bin/pmset", "-g", "therm")
        text += output("/usr/bin/pmset", "-g", "batt").splitlines()[0] + "\n"
        text += "".join(line + "\n" for line in output("/usr/bin/pmset", "-g").splitlines()
                        if "powermode" in line)
        free = shutil.disk_usage(OUT).free
        print(text, "available_bytes", free, file=log, flush=True)
        top = output("/usr/bin/top", "-l", "5", "-s", "1", "-n", "0")
        samples = [line for line in top.splitlines() if "CPU usage" in line]
        print(*samples, sep="\n", file=log)
        rows = processes()
        for i, (cpu, name) in enumerate(rows):
            if i < 15 or name in COMPETITORS | INDEX | {"cargo"}:
                print(cpu, name, file=log)
        idle, issues = screen(text + top, free, rows)
        message = f"{utc()} idle_pct={idle} rejected={issues}"
        print(message, file=log)
        print(message, flush=True)
    if issues:
        raise RuntimeError(f"invalid host screen: {issues}")


def ready():
    # Read only. Never take or queue for the Cargo lock during this check.
    folder = OUT / ("availability-" + datetime.now(timezone.utc).strftime("%H%M%S"))
    folder.mkdir()
    lock = Path(os.environ["CARGO_TARGET_DIR"]) / "astral-flight-round.lock"
    clean = None
    deadline = time.monotonic() + 150
    with (folder / "queue.log").open("x") as log:
        while time.monotonic() < deadline:
            held = subprocess.run(["/usr/sbin/lsof", "-n", "-t", lock],
                                  text=True, capture_output=True, timeout=8)
            if held.returncode not in (0, 1) or held.returncode and held.stderr:
                raise RuntimeError(held.stderr)
            rows = processes()
            issues = busy(rows) + (["lock"] if held.stdout.strip() else [])
            now = time.monotonic()
            clean = None if issues else clean or now
            print(utc(), issues, "index_cpu", sum(c for c, n in rows if n in INDEX), file=log, flush=True)
            if clean is not None and now - clean >= 30:
                check(folder / "screen.log")
                return
            time.sleep(3)
    raise RuntimeError("no sustained quiet interval")


if __name__ == "__main__":
    ready()

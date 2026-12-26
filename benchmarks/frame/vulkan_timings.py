"""Parse serial verified Vulkan replay timings from native stderr."""
import re


def parse_timings(log: str, msaa: int, frames: int) -> list[tuple[int, int, int, int]]:
    if msaa not in (1, 4) or not 2 <= frames <= 36000:
        raise ValueError("expected MSAA 1 or 4 and 2 to 36000 frames")
    lines = [line.strip() for line in log.splitlines()]
    if any(marker in log.lower() for marker in
           ("validation error", "assertion failure", "assertion failed", "[mvk-error]")):
        raise ValueError("native Vulkan validation or assertion failure")
    drivers = [line for line in lines if line.startswith("SDL GPU driver:")]
    samples = [line for line in lines if line.startswith("Vulkan MSAA:")]
    repeats = [line for line in lines if "identical Vulkan" in line]
    if drivers != ["SDL GPU driver: vulkan"]:
        raise ValueError("expected one Vulkan driver marker")
    if samples != [f"Vulkan MSAA: {msaa}"]:
        raise ValueError("unexpected Vulkan MSAA")
    if repeats != [f"{frames} identical Vulkan replay frames"]:
        raise ValueError("unexpected verified replay count")
    rows = []
    for line in lines:
        if not line.startswith("replay_ns"):
            continue
        match = re.fullmatch(r"replay_ns,([0-9]+),([0-9]+),([0-9]+),([0-9]+)", line)
        if not match:
            raise ValueError("malformed replay timing")
        frame, submit, wait, total = map(int, match.groups())
        if frame != len(rows) or submit + wait > total:
            raise ValueError("invalid replay frame or timing")
        rows.append((frame, submit, wait, total))
    if len(rows) != frames:
        raise ValueError(f"expected {frames} replay timings, got {len(rows)}")
    return rows

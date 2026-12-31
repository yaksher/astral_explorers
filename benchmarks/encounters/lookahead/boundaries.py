"""Symbolic FIFO screen on dry desktop generations. Deliberately no work prices."""
from dataclasses import dataclass, replace
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "stop-wait"))
from controls import Call, load, require


@dataclass(frozen=True)
class Writer:
    world: int = 0
    seq: int = 0
    row: Call | None = None
    paused: bool = False
    suspended: bool = False
    changed: bool = False

    @property
    def step(self):
        return self.row.step if self.row else 0

    def propose(self, row):
        require(not (self.changed or self.paused or self.suspended), "outside recorded path")
        require(self.step + 1 == row.step, "hidden advancement")
        return self, replace(self, row=row)

    def finish(self, job, due):
        # A real implementation must serialize this comparison and publication.
        parent, successor = job
        if not due or parent is not self:
            return self, ()
        return successor, successor.row.new


def drain(writer, inputs):
    """After a join, handle queued edges in order. Retiring a world is out of band."""
    require(len(inputs) <= 128, "back pressure")
    log, replies = [], []
    for edge in inputs:
        w = replace(writer, seq=writer.seq + 1)
        log.append((w.seq, w.step, edge))
        if edge == "pause":
            w = replace(w, paused=not w.paused)
        elif edge == "suspend":
            # Suspend clears sticks. The old next marker is no longer justified.
            w = replace(w, suspended=True, changed=True)
        elif edge == "resume":
            w = replace(w, suspended=False)
        elif edge == "stage":
            w = replace(w, changed=True)
        elif edge == "save":
            replies.append(w if w.suspended else None)
        else:
            require(edge == "neutral", edge)
        writer = w
    return writer, log, replies


def audit(rows):
    current = Writer()
    feedback = []
    for row in rows:
        job = current.propose(row)
        require(current.finish(job, False) == (current, ()), "published before due")
        # Try to publish a completed stale result after every prefix. These paths
        # stop at the command boundary. Stage and suspension can change the state.
        for edges in (["neutral"], ["stage"], ["pause"], ["save"], ["pause", "pause"],
                      ["neutral", "suspend", "save", "resume", "stage", "save"]):
            w, log, replies = drain(current, edges)
            require(log == [(current.seq+i, current.step, e) for i, e in enumerate(edges, 1)], log)
            require(w.finish(job, True) == (w, ()), "cancelled writer published")
            if len(edges) == 6:
                save, denied = replies
                require(save.row == current.row and save.suspended and save.seq == current.seq+3,
                        "save observed candidate")
                require(denied is None and not w.suspended and w.changed, "invalid resume")
            elif edges == ["save"]:
                require(replies == [None], "unsuspended checkpoint")
            elif edges[0] == "pause":
                require(w.paused == (len(edges) == 1), "paused boundary")
        new_world = Writer(current.world + 1)
        require(new_world.finish(job, True) == (new_world, ()), "retired publication")
        # The f84d44cf synchronous inert probe before every step preserved the path.
        # A retry is from the new recording prefix, never promotion of the old job.
        current, _, _ = drain(current, ["neutral"])
        retry = current.propose(row)
        current, fresh = current.finish(retry, True)
        require(current.row == row and current.seq == row.step, "wrong committed state")
        require(current.finish(retry, True) == (current, ()), "duplicate promotion")
        feedback.extend(fresh)
        # A command that loses the cut sees the completed boundary.
        _, _, replies = drain(current, ["suspend", "save"])
        require(replies[0].row == row, "post-cut save")
    require(feedback == sorted(set(feedback)), "duplicate feedback")
    return current.step, len(feedback), current.row.state


if __name__ == "__main__":
    for case, rows in load().items():
        print(case, *audit(rows))

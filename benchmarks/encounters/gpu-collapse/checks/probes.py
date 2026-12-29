"""Check first-hit geometry of the parts owner's coarse/fine vehicle capture pair."""
import argparse
from math import dist, hypot
from pathlib import Path

from audit import by_tick, close, read_node, records, require
from reference import dot, first_contact, load_scene, minus
from run import sha


def expected(scene):
    body = scene.nodes[:-1]
    shot = scene.nodes[-1]
    require(all(not hypot(*n.vel) and n.craft != shot.craft for n in body), "nonstationary target")
    require(scene.gravity == 0 and not scene.floor, "not free flight")
    speed2 = dot(shot.vel,shot.vel)
    hits = []
    gaps = []
    duration = 2*abs(shot.pos[0]/shot.vel[0])
    for i,n in enumerate(body):
        near = min(duration,max(0.,dot(minus(n.pos,shot.pos),shot.vel)/speed2))
        gaps.append((dist(n.pos,shot.coast(near))-n.radius-shot.radius,i))
        hit = first_contact(shot,n,duration)
        if hit:
            hits.append((hit.time,i))
    return min(gaps), min(hits,default=None)


def check(path, folder):
    scene = load_scene(path)
    gap, hit = expected(scene)
    print(path.name,sha(path),"nodes",len(scene.nodes),"minimum unimpeded gap, index",gap,
          "expected first entry, index",hit)
    if not folder:
        return
    stats = list(records(folder,"stats"))
    ticks = len(stats)-1
    require(all(r["backend"] == "metal" and r["tick"] == i for i,r in enumerate(stats)), "backend or clock")
    shot = scene.nodes[-1]
    require(ticks/60 >= (hit[0] if hit else 2*abs(shot.pos[0]/shot.vel[0])), "short horizon")
    frames = by_tick(folder,"nodes",ticks,len(scene.nodes))
    for frame in frames:
        for row,n in zip(frame,scene.nodes):
            actual = read_node(row)
            require((actual.craft,actual.part) == (n.craft,n.part),"labels")
            close(actual.mass,n.mass,1e-6*n.mass,"mass")
            close(actual.radius,n.radius,1e-6*n.radius,"radius")
            if row["tick"] == 0:
                require(dist(actual.pos,n.pos) < .0001 and dist(actual.vel,n.vel) < .0001,"start")
    events = list(records(folder,"events"))
    contacts = [e for e in events if e["kind"] in ("contact","floor")]
    require(len(contacts) == sum(r["contacts"]+r["floor"] for r in stats),"counts")
    print("device",stats[0]["device"],"ticks",ticks,"first external",contacts[:1])
    if hit:
        e = contacts[0]
        require({e["a"],e["b"]} == {len(scene.nodes)-1,hit[1]}, "wrong bead")
        close(e["time"],hit[0],1e-6,"first arrival")
        require(abs(e["gap"]) <= .001 and e["impulse"] > 0,"invalid impact")
    else:
        require(not contacts,"false hit")
        for t,frame in enumerate(frames):
            actual = read_node(frame[-1])
            require(dist(actual.pos,shot.coast(t/60)) <= .001,"lost progress")
            require(dist(actual.vel,shot.vel) <= .001,"hidden response")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scene",type=Path)
    parser.add_argument("capture",type=Path,nargs="?")
    args = parser.parse_args()
    check(args.scene,args.capture)

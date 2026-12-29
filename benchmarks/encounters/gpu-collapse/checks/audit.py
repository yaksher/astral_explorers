"""Audit a v1 solver capture against its input and independent analytic controls."""
from collections import Counter, defaultdict
from csv import DictReader
from math import dist, fsum, hypot, isfinite

from controls import SCENES
from reference import Node, compression_reference, cross, dynamics, first_contact
from reference import load_scene, minus, oscillator, plus, times, total

INTS = set("tick id craft part a b bond broken step contacts floor yields breaks".split())
TEXT = {"device", "backend", "kind"}
ORIGIN = (0., 0., 0.)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def records(folder, table):
    with (folder / (table + ".csv")).open(newline="") as f:
        for raw in DictReader(f):
            row = {}
            for k, v in raw.items():
                if k in TEXT:
                    row[k] = v
                elif k in INTS:
                    row[k] = int(v)
                else:
                    row[k] = float(v)
                    require(isfinite(row[k]), f"nonfinite {table}.{k}")
            yield row


def by_tick(folder, table, ticks, size):
    rows = list(records(folder, table))
    require(len(rows) == (ticks + 1)*size, f"incomplete {table}")
    for index, row in enumerate(rows):
        require((row["tick"], row.get("id", 0)) == divmod(index, size), f"{table} order")
    return [rows[i*size:(i+1)*size] for i in range(ticks+1)]


def vector(row, prefix):
    return tuple(row[prefix+c] for c in "xyz")


def read_node(row):
    return Node(row["craft"], row["part"], vector(row, ""), vector(row, "v"),
                row["mass"], row["radius"])


def close(value, expected, tolerance, label):
    require(abs(value-expected) <= tolerance, f"{label}: {value} vs {expected} ± {tolerance}")


def event_groups(scene, case, steps, events):
    grouped = defaultdict(list)
    last = -1
    broken = set()
    for e in events:
        tick, step, t = e["tick"], e["step"], e["time"]
        require(1 <= tick <= case.ticks and 0 <= step < steps, "event index")
        start = (tick-1 + step/steps)/60
        require(start-1e-7 <= t <= start+1/(60*steps)+1e-7, "event time outside substep")
        # Events at the same solver epoch can be emitted in pair order.
        epoch = tick*steps + step
        require(epoch >= last, "event order")
        last = epoch
        a, b, bond, kind = e["a"], e["b"], e["bond"], e["kind"]
        require(0 <= a < len(scene.nodes) and a != b, "invalid node")
        if kind == "floor":
            require(b == -1 and scene.floor, "invalid floor")
        else:
            require(0 <= b < len(scene.nodes), "invalid second node")
        if kind in ("floor", "contact"):
            require(bond == -1 and e["impulse"] > 0, "nonpositive normal impulse")
            require(e["vn"] <= .001, "impulse on separating pair")
            close(hypot(*vector(e, "n")), 1., .0001, "unit normal")
            if kind == "floor":
                require(dist(vector(e, "n"), (0, 1, 0)) < .0001, "floor normal")
            for i, edge in enumerate(scene.bonds):
                if {a, b} == {edge.a, edge.b}:
                    require(i in broken, "self contact across active bond")
        else:
            require(kind in ("yield", "break") and 0 <= bond < len(scene.bonds), "event kind")
            edge = scene.bonds[bond]
            require({a, b} == {edge.a, edge.b} and bond not in broken, "stale bond event")
            require(e["work"] >= 0 and e["impulse"] == 0, "invalid internal work")
            require(case.mode != "elastic", "changed elastic reference")
            if kind == "break":
                broken.add(bond)
            else:
                require(case.mode == "crush", "unexpected plastic flow")
        grouped[tick].append(e)
    return grouped


def balance(scene, case, steps, backend, frames, bonds, stats, events):
    """Reconstruct totals from every recorded point and bond in double precision."""
    initial = scene.nodes
    momentum, angular, initial_k, initial_u = dynamics(initial, scene.gravity)
    scale = max(initial_k + abs(initial_u), 1.)
    abs_p = max(1., fsum(n.mass*hypot(*n.vel) for n in initial))
    abs_l = max(1., fsum(n.mass*hypot(*n.vel)*hypot(*n.pos) for n in initial))
    initial_mass = fsum(n.mass for n in initial)
    max_p = max_l = gain = closure = 0.
    work = Counter()
    broken = set()
    floor_j = 0.
    floor_l = ORIGIN
    v2 = "kick_error_j" in stats[0]
    kick = previous_lost = 0.
    logged_contact = previous_contact = 0.
    grouped = event_groups(scene, case, steps, events)
    for tick, nodes in enumerate(frames):
        at = tick/60
        row = stats[tick]
        require(row["backend"] == backend and row["device"].strip(), "backend/device")
        close(row["time"], at, 1e-7, "clock")
        counts = Counter(e["kind"] for e in grouped[tick])
        for name, kind in zip(["contacts","floor","yields","breaks"], ["contact","floor","yield","break"]):
            require(row[name] == counts[kind], f"event counter {name} tick {tick}")
        for i, (node, original) in enumerate(zip(nodes, initial, strict=True)):
            require((node.craft,node.part) == (original.craft,original.part), "changed labels")
            close(node.mass, original.mass, 1e-6*original.mass, "mass")
            close(node.radius, original.radius, 1e-6*original.radius, "radius")
            if tick == 0:
                require(dist(node.pos,original.pos) < 1e-6 and dist(node.vel,original.vel) < 1e-6,
                        f"bad initial state {i}")
        for e in grouped[tick]:
            if e["kind"] in ("floor", "contact"):
                logged_contact += e["work"]
            if e["kind"] == "floor":
                # All floor controls have one point and no lateral forces.
                point = initial[e["a"]].coast(e["time"])
                floor_j += e["impulse"]
                floor_l = plus(floor_l, cross(point, (0., e["impulse"], 0.)))
            elif e["kind"] in ("break","yield"):
                work[e["bond"],e["kind"]] += e["work"]
                if e["kind"] == "break":
                    broken.add(e["bond"])
        spring = 0.
        for i, edge in enumerate(scene.bonds):
            r = bonds[tick][i]
            require((r["a"],r["b"]) == (edge.a,edge.b), "changed end points")
            require(r["broken"] == int(i in broken), "lost fracture or healed bond")
            l0 = dist(initial[edge.a].pos,initial[edge.b].pos)
            close(r["rest0"], l0, 1e-6*l0, "original length")
            last = bonds[tick-1][i]["rest"] if tick else l0
            require((1-edge.crush)*l0-1e-6 <= r["rest"] <= last+1e-6, "invalid permanent set")
            if not any(e["kind"] == "yield" and e["bond"] == i for e in grouped[tick]):
                close(r["rest"], last, 1e-6, "unlogged plastic flow")
            for field, kind in [("plastic_j","yield"),("fracture_j","break")]:
                close(r[field], work[i,kind], 2e-5*max(1.,work[i,kind]), field)
            if i not in broken:
                extension = dist(nodes[edge.a].pos,nodes[edge.b].pos)-r["rest"]
                spring += .5*edge.k*extension**2
        p, angular_now, k, u = dynamics(nodes, scene.gravity)
        gravity_impulse = (0., -scene.gravity*initial_mass*at, 0.)
        # Uniform gravity through the mass centre. Free-bond and floor controls
        # have constant horizontal drift, so the time midpoint is exact.
        centre = total(times(n.mass/initial_mass, n.coast(at/2)) for n in initial)
        torque = cross(centre, gravity_impulse)
        p0 = plus(plus(momentum, gravity_impulse), (0.,floor_j,0.))
        l0 = plus(plus(angular, torque), floor_l)
        max_p = max(max_p, dist(p, p0))
        max_l = max(max_l, dist(angular_now, l0))
        energy = k+spring+u
        for field, computed in [("kinetic_j",k),("potential_j",u),("elastic_j",spring),
                                ("plastic_j",fsum(b["plastic_j"] for b in bonds[tick])),
                                ("fracture_j",fsum(b["fracture_j"] for b in bonds[tick]))]:
            close(row[field], computed, 3e-5*scale, field)
        require(row["contact_j"] >= previous_contact-1e-6, "negative contact loss")
        if not counts["contact"] and not counts["floor"]:
            close(row["contact_j"], previous_contact, 1e-6, "unlogged contact work")
        close(row["contact_j"], logged_contact, 3e-5*max(1., logged_contact), "contact work sum")
        previous_contact = row["contact_j"]
        accounted = energy + row["contact_j"] + row["plastic_j"] + row["fracture_j"]
        residual = initial_k + initial_u - accounted
        if v2:
            if tick:
                # The total vertical momentum before each gravity kick follows
                # from the tick start, uniform acceleration and earlier floor rows.
                py = fsum(n.mass*n.vel[1] for n in frames[tick-1])
                dv = scene.gravity/60
                kick += .5*initial_mass*dv*dv - dv*py
                kick -= dv/steps * fsum(e["impulse"]*(steps-1-e["step"])
                                       for e in grouped[tick] if e["kind"]=="floor")
            expected_error = kick + u-initial_u
            close(row["kick_error_j"], expected_error, 1e-5*scale, "gravity work")
            residual += expected_error
            close(row["integration_j"]+row["dashpot_j"], residual, .0001*scale, "split residual")
            require(row["dashpot_j"] >= previous_lost - 1e-6, "dashpot reversal")
            previous_lost = row["dashpot_j"]
            if not any(edge.damping for edge in scene.bonds):
                close(previous_lost, 0., 1e-6, "unattached damper")
            # The end-frame overlap can be checked without any solver broad phase.
            depths = [0.]
            if scene.floor:
                depths.extend(n.radius-n.pos[1] for n in nodes)
            excluded = {tuple(sorted((edge.a,edge.b))) for i,edge in enumerate(scene.bonds)
                        if i not in broken}
            for i,a in enumerate(nodes):
                for j,b in enumerate(nodes[:i]):
                    if (j,i) not in excluded:
                        depths.append(a.radius+b.radius-dist(a.pos,b.pos))
            close(row["end_depth"], max(depths), 1e-5, "published depth")
        closure = max(closure, abs(row["residual_j"]-residual))
        gain = max(gain, -residual)
    extra = {}
    if v2:
        extra = {field:stats[-1][field] for field in ("kick_error_j","integration_j","dashpot_j")}
        extra.update(max_path=max(s["path_depth"] for s in stats), max_end=max(s["end_depth"] for s in stats))
    return dict(**extra,p_error=max_p, l_error=max_l, p_fraction=max_p/abs_p, l_fraction=max_l/abs_l,
                gain_j=gain, gain_fraction=gain/scale, closure_j=closure, closure_fraction=closure/scale,
                residual_j=stats[-1]["residual_j"], contact_j=previous_contact,
                plastic_j=stats[-1]["plastic_j"], fracture_j=stats[-1]["fracture_j"])


def ballistic(scene, frames, contacts, stats, metrics, panel):
    a = scene.nodes[0]
    b = None if scene.floor else scene.nodes[1]
    target = first_contact(a, b, (len(frames)-1)/60)
    relative = minus(a.vel, b.vel) if b else a.vel
    metrics["expected_s"] = target.time if target else ""
    require(bool(contacts) == bool(target), "missed hit or spurious contact")
    if target:
        first = contacts[0]
        require({first["a"],first["b"]} == {0, 1 if b else -1}, "first pair")
        error = abs(first["time"] - target.time)
        metrics.update(toi_error_s=error, travel_error_m=error*hypot(*relative),
                       impulse_error=abs(first["impulse"]-target.impulse))
        require(error <= 1e-6 and metrics["travel_error_m"] <= .001, "first contact time")
        require(abs(first["gap"]) <= .001, "first gap")
        expected_n = times(1 if first["a"] == 0 else -1, target.normal)
        require(dist(vector(first, "n"), expected_n) <= .001, "contact normal")
        close(first["vn"], target.vn, .001*abs(target.vn), "closing speed")
        if panel:
            # Only the first geometric hit is known for a coupled panel.
            return
        require(len(contacts) == 1, "repeated impact")
        close(first["impulse"], target.impulse, .001*target.impulse, "normal impulse")
        loss = -.5*target.impulse*target.vn
        close(stats[-1]["contact_j"], loss, .001*loss, "contact dissipation")
    if panel:
        for bead in scene.nodes[1:]:
            require(first_contact(a,bead,1/60) is None, "panel hole closed")
    max_pos = max_velocity = 0.
    for tick, frame in enumerate(frames):
        t = tick/60
        for i, (start, end) in enumerate(zip(scene.nodes, frame)):
            p, v = start.coast(t), start.vel
            if target and t >= target.time:
                delta = times((1 if i == 0 else -1)*target.impulse/start.mass, target.normal)
                v = plus(v, delta)
                p = plus(p, times(t-target.time, delta))
            max_pos = max(max_pos, dist(end.pos,p))
            max_velocity = max(max_velocity, dist(end.vel,v))
    metrics.update(position_error_m=max_pos, velocity_error_mps=max_velocity)
    require(max_pos <= .001, "post-flight position")
    require(max_velocity <= max(.001, .00001*hypot(*relative)), "post-flight velocity")


def specialized(scene, case, steps, frames, bonds, stats, events, metrics):
    h = 1/(60*steps)
    contacts = [e for e in events if e["kind"] in ("contact","floor")]
    yields = [e for e in events if e["kind"] == "yield"]
    breaks = [e for e in events if e["kind"] == "break"]
    metrics.update(contacts=len(contacts), yields=len(yields), breaks=len(breaks),
                   first_s=contacts[0]["time"] if contacts else "",
                   first_break_s=breaks[0]["time"] if breaks else "")
    name = case.name
    if name in ("rest","return","free-bond"):
        if name == "return":
            require(bool(contacts), "missing return")
            close(contacts[0]["time"], .2, h+1e-6, "return after separation")
            require(frames[6][0].pos[1] > .298, "missing ascent")
        if name == "free-bond":
            require(not contacts, "free flight impact")
        for tick, frame in enumerate(frames):
            t = tick/60
            for start, end in zip(scene.nodes,frame):
                expected_y = start.pos[1]+t*start.vel[1]-.5*scene.gravity*t*t
                if scene.floor and expected_y <= start.radius and (name=="rest" or t >= .2):
                    close(end.pos[1], start.radius, .0002, "floor drift")
                    close(end.vel[1], 0., .001, "rest velocity")
                else:
                    close(end.vel[1], start.vel[1]-scene.gravity*t, .001, "ballistic vertical speed")
                    close(end.pos[1], expected_y, .5*scene.gravity*h*t+.0001, "gravity quadrature")
        return
    if name.startswith("simultaneous"):
        require(not yields and not breaks and contacts, "missing simultaneous collision")
        totals = Counter()
        first_times = {}
        for event in contacts:
            pair = tuple(sorted((event["a"], event["b"])))
            totals[pair] += event["impulse"]
            first_times.setdefault(pair, event["time"])
        middle = next(i for i,n in enumerate(scene.nodes) if n.craft == 1)
        pairs = {tuple(sorted((i,middle))) for i in range(3) if i != middle}
        require(set(totals) == pairs, "missing symmetric pair")
        metrics.update(toi_error_s=max(abs(t-.01) for t in first_times.values()),
                       impulse_error=max(abs(j-100) for j in totals.values()),
                       position_error_m=max(abs(n.pos[0]-(n.craft-1)) for n in frames[-1]),
                       velocity_error_mps=max(hypot(*n.vel) for n in frames[-1]))
        require(metrics["toi_error_s"] <= 1e-6, "simultaneous time")
        require(metrics["impulse_error"] <= .1, "simultaneous impulse")
        require(metrics["position_error_m"] <= .001, "simultaneous penetration")
        require(metrics["velocity_error_mps"] <= .001, "simultaneous residual speed")
        return
    if not scene.bonds or name.startswith("panel-"):
        ballistic(scene, frames, contacts, stats, metrics, name.startswith("panel-"))
        return

    final = bonds[-1][0]
    metrics["shortening_m"] = final["rest0"] - final["rest"]
    if name != "recontact":
        require(not contacts, "unexpected self collision")
    if name == "oscillator":
        positions = []
        rates = []
        for tick, (a,b) in enumerate(frames):
            length, rate = oscillator(scene,tick/60,h)
            positions.append(abs(dist(a.pos,b.pos)-length))
            rates.append(abs(b.vel[0]-a.vel[0]-rate))
        metrics.update(position_error_m=max(positions),velocity_error_mps=max(rates))
        require(max(positions) < .0001 and max(rates) < .005, "axial mode")
    if name == "compress":
        exact = compression_reference(scene, case.mode, h, case.ticks*steps)
        for i, (length, rate, rest, work, damping, numerical) in enumerate(exact, 1):
            if i % steps:
                continue
            tick = i//steps
            a, b = frames[tick]
            close(dist(a.pos,b.pos), length, .0001, "damped length")
            close(b.vel[0]-a.vel[0], rate, .005, "damped rate")
            close(bonds[tick][0]["rest"], rest, .0001, "plastic shortening")
            close(stats[tick]["plastic_j"], work, .001*max(1.,work), "return work")
            close(stats[tick]["residual_j"], damping+numerical, .081, "unassigned loss")
            if "dashpot_j" in stats[tick]:
                close(stats[tick]["dashpot_j"], damping, .081, "viscous work")
                close(stats[tick]["integration_j"], numerical, .081, "numerical damping")
            metrics.update(viscous_j=damping, numerical_j=numerical, reference_plastic_j=work)
    if name == "compress" and case.mode == "crush":
        require(yields and not breaks and final["plastic_j"] > 0, "missing crush")
        require(.001 < metrics["shortening_m"] <= .35, "permanent set")
    if name in ("tension","recontact"):
        require(len(breaks) == 1 and not yields and final["fracture_j"] > 0, "fracture")
        edge = scene.bonds[0]
        for i in range(1,steps*case.ticks+1):
            length, rate = oscillator(scene,i*h,h)
            if abs(length-1) >= edge.failure:
                break
        close(breaks[0]["time"], i*h, 1e-6, "fracture time")
        release = .5*edge.k*(length-1)**2
        close(final["fracture_j"], release, .001*release, "released energy")
        if name == "recontact":
            require(len(contacts) == 1 and contacts[0]["time"] > breaks[0]["time"],
                    "missing separated contact after fracture")
            hit_time = i*h + (.25-length)/rate
            metrics["expected_s"] = hit_time
            metrics["toi_error_s"] = abs(contacts[0]["time"]-hit_time)
            close(contacts[0]["time"], hit_time, 1e-6, "post-fracture self contact")
            close(contacts[0]["impulse"], -rate/2, .001*abs(rate), "post-fracture impulse")


def audit(folder, case, steps, backend="metal"):
    scene = load_scene(SCENES / (case.name + ".scene"))
    frames = [[read_node(r) for r in group] for group in
              by_tick(folder,"nodes",case.ticks,len(scene.nodes))]
    bonds = by_tick(folder,"bonds",case.ticks,len(scene.bonds))
    stats = [g[0] for g in by_tick(folder,"stats",case.ticks,1)]
    events = list(records(folder,"events"))
    metrics = balance(scene,case,steps,backend,frames,bonds,stats,events)
    metrics.update(device=stats[0]["device"], status="pass")
    try:
        specialized(scene,case,steps,frames,bonds,stats,events,metrics)
        require(metrics["p_fraction"] <= .0001, "linear momentum")
        require(metrics["l_fraction"] <= .0001, "angular momentum")
        require(metrics["gain_fraction"] <= .001, "energy gain")
        require(metrics["closure_fraction"] <= .0001, "energy closure")
    except ValueError as error:
        metrics.update(status="fail", reason=str(error))
    return metrics

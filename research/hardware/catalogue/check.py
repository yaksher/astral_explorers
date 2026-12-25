"""Check the editable research records and render the compact implementation tables."""

import argparse
import math
from pathlib import Path
import re
import tomllib

HERE = Path(__file__).resolve().parent
G = 9.80665
DIMS = ("height_m", "width_m", "depth_m")
FILES = ("launch", "spacecraft", "tanks", "fittings", "payloads", "airframes", "jets", "reserve")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def close(actual, expected, label, tol=0.001):
    require(math.isclose(actual, expected, rel_tol=tol), f"{label}: {actual} vs {expected}")


def load():
    parts, packs = {}, {}
    for stem in FILES:
        path = HERE / f"{stem}.toml"
        data = tomllib.loads(path.read_text(encoding="utf8"))
        if stem == "tanks":
            fluids = data["fluids"]
        for group, rows in (("part", parts), ("pack", packs)):
            for record in data.get(group, []):
                key = record["id"]
                require(key not in parts and key not in packs, f"duplicate {key}")
                p, m = record.get("p", {}), record["m"]
                require(not p.keys() & m.keys(), f"{key} overlaps published and model data")
                values = p | m
                require(all(type(x) in (float, int) and math.isfinite(x) for x in values.values()), key)
                require(all(values[k] > 0 for k in (*DIMS, "dry_kg")), key)
                if group == "part" or p:
                    require(record["sources"] and all(re.search(r"https?://\S+", x)
                            for x in record["sources"]), f"{key} missing source")
                if group == "part":
                    require(record["boundary"] and record["name"], key)
                require(record["note"], key)
                rows[key] = record | {"v": values, "file": path.name}
    proposal = (HERE.parents[2] / "design/parts.md").read_text(encoding="utf8")
    numbers = re.findall(r"^\| (\d\d)(?: †)? \|", proposal, re.M)
    covered = {key.split("-")[0] for key in parts if not key.startswith("later-")}
    require(len(numbers) == 48 and set(numbers) == covered, "design/parts.md coverage")
    require(sum(k.startswith("later-") for k in parts) == 9, "reserve coverage")
    return parts, packs, fluids


def flow(v):
    return v["vacuum_n"] / (G * v["isp_s"])


def solid(r):
    curve, v = r["burn"], r["v"]
    require(curve[0] == [0, 0] and curve[-1] == [1, 0], r["id"])
    require(max(p for _, p in curve) == 1, r["id"])
    area = 0
    for (a, p), (b, q) in zip(curve, curve[1:]):
        require(b > a and min(p, q) >= 0 and p + q > 0, r["id"])
        area += (b-a) * (p+q) / 2
    impulse = area * v["peak_n"] * v["duration_s"]
    isp = impulse / (G * v["fuel_kg"])
    require(220 < isp < 280, f"{r['id']} review inferred ground Isp {isp}")
    return impulse, isp


def check_parts(parts, packs):
    for key, r in parts.items():
        v = r["v"]
        n = key[:2]
        if "01" <= n <= "08" or "11" <= n <= "17":
            require(flow(v) > 0 and v["gimbal_deg"] >= 0, key)
            require(0 < v.get("min_n", v.get("min_fraction", 0)*v["vacuum_n"])
                    <= v["vacuum_n"], key)
            if n <= "04":
                close(v["sea_n"] / (G*v["sea_isp_s"]), flow(v), key, 0.01)
        if n in ("09", "10"):
            solid(r)
        if n == "31":
            close(v["area_m2"], v["count"] * math.pi * v["diameter_m"]**2 / 4, key)
        if n in ("39", "43", "44", "45", "46", "47"):
            close(v["wing_area_m2"], (v["height_m"] + v["tip_chord_m"]) * v["depth_m"]/2, key)
            close(v["aspect_ratio"], 2*v["depth_m"]**2/v["wing_area_m2"], key)
        if n in ("41", "42"):
            require(v["takeoff_n"] > v["continuous_n"] > 0 and v["engine_dry_kg"] < v["dry_kg"], key)
            require(0 < v["idle_kg_s"] < v["approach_kg_s"] < v["climb_kg_s"] < v["takeoff_kg_s"], key)
        if n == "48":
            for state in ("dry", "wet"):
                close(v[f"brake_force_{state}_n"], v[f"{state}_brake_mu"] * v["static_load_n"], key, 0.003)
    for key, pack in packs.items():
        v, e, count = pack["v"], parts[pack["engine"]]["v"], pack["count"]
        require(v["dry_kg"] >= count*e["dry_kg"] and 0 <= v["steerable"] <= count, key)
        factor = {1: 1, 2: 2, 5: 3, 9: 1+1/math.sin(math.pi/8)}[count]
        require(e["width_m"]*factor <= v.get("nozzle_envelope_m", v["width_m"]), f"{key} bell spacing")
    ring = parts["22-lightband"]["v"]
    close(ring["upper_kg"]+ring["lower_kg"], ring["dry_kg"], "Lightband halves")
    require(ring["min_energy_j"] <= ring["separation_energy_j"] <= ring["max_energy_j"], "spring energy")
    leg = parts["38-eagle"]["v"]
    first = leg["first_crush_stroke_m"]
    close(leg["absorption_j"], first * leg["primary_first_crush_force_n"] +
          (leg["primary_stroke_m"]-first)*leg["primary_second_crush_force_n"], "LM leg", 0.003)
    for name, engine in [("electron", "05-rutherford-vac"), ("falcon", "07-merlin-vac"),
                         ("sic", "sii-five"), ("sii", "sivb-single")]:
        skirt = parts["22-"+name]["v"]
        if engine in packs:
            pack = packs[engine]
            e = parts[pack["engine"]]["v"]
            diameter = e["width_m"] * (3 if pack["count"] == 5 else 1)
        else:
            e = parts[engine]["v"]
            diameter = e["width_m"]
        require(diameter < skirt["nozzle_clearance_diameter_m"] and
                e["height_m"] <= skirt["separation_clearance_m"] <= skirt["height_m"], name)
    fairing, payload = (parts[k]["v"] for k in ("24-electron", "26-marco"))
    margin = fairing["minimum_clearance_m"]
    require(math.hypot(payload["width_m"], payload["depth_m"]) + 2*margin <
            fairing["payload_diameter_m"] and payload["height_m"] + ring["height_m"] + margin <
            fairing["payload_cylinder_top_m"], "MarCO stowed clearance")
    close(payload["dry_kg"] + payload["cold_gas_kg"], payload["launch_kg"], "MarCO mass")
    trim = parts["29-columbia"]["published_trim"]
    require(all(a[0] < b[0] for a, b in zip(trim, trim[1:])) and
            all(0 < alpha < 180 and cd > cl > 0 for _, alpha, cl, cd in trim), "CM trim")
    core, upper = (parts[k]["v"] for k in ("18-falcon", "18-falcon-upper"))
    close(core["fuel_kg"]+upper["fuel_kg"], core["combined_charge_kg"], "Falcon load", 1e-5)


def tank(r, parts, packs, fluids):
    key, v = r["id"], r["v"]
    pack = packs.get(r["engine"])
    engine = parts[pack["engine"] if pack else r["engine"]]
    e = engine["v"]
    require(engine["feed"] == r["feed"] and v.get("of") == e.get("of"), f"{key} feed")
    densities = fluids[r["feed"]]
    require(len(densities) == (2 if "of" in v else 1), key)
    ratio = v.get("of", 0)
    liquid = v["fuel_kg"]/(1+ratio) * (1/densities[0] + ratio/densities[-1])
    height = v["height_m"] - v.get("iu_height_m", 0)
    fill = liquid / (math.pi/4 * v["width_m"] * v["depth_m"] * height)
    require(0 < fill <= 1, f"{key} volume {fill}")
    if "vessel_volume_m3" in v:
        require(liquid <= v["vessel_count"] * v["vessel_volume_m3"], key)
    if "loaded_kg" in v:
        require(v["loaded_kg"] >= v["fuel_kg"] > 0, key)
    if key == "18-sic":
        close(v["dry_kg"] + parts["39-sic-fin"]["v"]["reference_fin_set_kg"],
              v["airframe_electronics_kg"], key)
    if pack and "stage_length_m" in v:
        close(height + pack["v"]["height_m"], v["stage_length_m"], key)
    if key == "19-centaur":
        close(v["dry_kg"] + pack["v"]["dry_kg"], v["jettison_kg"], key)
    count = pack["count"] if pack else {"13-surveyor": 3, "14-mle": 8}.get(engine["id"], 1)
    mount = pack["v"]["dry_kg"] if pack else count * e["dry_kg"]
    demand = count * flow(e)
    duration = v["fuel_kg"]/demand
    limit = min(e.get("life_s", math.inf), e.get("max_run_s", math.inf),
                e.get("throughput_kg", math.inf)*count/demand,
                e.get("total_impulse_ns", math.inf)/e["vacuum_n"])
    return liquid, fill, mount, duration, limit, count, engine["id"]


# Each equipment row must expose a role-specific quantity in the quick reference.
RATINGS = {
    "21": ("axial_limit_n", "N axial"), "21-strut": ("compression_limit_n", "N compression"),
    "22": ("separation_energy_j", "J release"), "23": ("optional_separation_energy_j", "J optional"),
    "24": ("payload_diameter_m", "m payload"), "25": ("mated_shear_n", "N shear"),
    "26": ("capacity_Wh", "Wh"), "27": ("demand_W", "W load"),
    "28": ("crew", "seat"), "29": ("crew", "seats"), "30": ("crew", "seats"),
    "31": ("area_m2", "m² nominal"), "32": ("capacity_Wh", "Wh usable"),
    "33": ("power_W", "W on Mars"), "34": ("power_W", "W per wing"),
    "35": ("power_W", "W at launch"), "36": ("torque_Nm", "N m per axis"),
    "37": ("absorption_j", "J per leg"), "38": ("absorption_j", "J per primary"),
    "40": ("seats", "seats"), "41": ("takeoff_n", "N installed"), "42": ("takeoff_n", "N installed"),
    "48": ("static_load_n", "N static"),
    "later-sojourner-wheel": ("torque_Nm", "N m"), "later-perseverance-wheel": ("torque_Nm", "N m"),
    "later-nstar": ("thrust_N", "N"), "later-columbus": ("internal_volume_m3", "m³"),
    "later-iss-oru": ("capacity_Wh", "Wh usable"), "later-mastcam-z": ("imaging_demand_W", "W pair"),
    "later-voyager-hga": ("x_band_gain_dBi", "dBi X band"),
    "later-canadarm2": ("deployed_reach_m", "m reach"), "later-pt6a-140": ("shaft_power_W", "W shaft"),
}


def marked(r, k):
    return ("≈" if k in r["m"] else "") + f"{r['v'][k]:,}"


def table(head):
    return ["", f"| {head} |", "|" + "---|" * (head.count("|")+1)]


def render(parts, packs, fluids):
    out = ["# Catalogue dimensions, mass and ratings", "",
           "Generated by [check.py](check.py). See [assumptions and units](README.md). "
           "Select an ID to open its data file and search for that ID for sources and the assembly boundary. "
           "**≈** marks modeled inputs. Unmarked source values can be rounded, maxima or family proxies. "
           "All calculated columns, including flow, fill, assembly totals and duration, are estimates.", "",
           "Dimensions are axial length × width × depth in metres, in the state described in each record. "
           "Dry mass excludes usable propellant, occupants and detachable parts."]
    for stem in FILES:
        rows = [r for r in parts.values() if r["file"] == stem+".toml"]
        title = {"launch": "Launch", "spacecraft": "Spacecraft propulsion", "tanks": "Tank presets",
                 "fittings": "Fittings and landing legs", "payloads": "Command, recovery and power",
                 "airframes": "Airframes and wheels", "jets": "Installed jets", "reserve": "Outside the picker"}[stem]
        out += ["", "## " + title]
        out += table("ID | Hardware | Envelope (m) | Dry (kg) | Selected rating")
        for r in rows:
            key, v = r["id"], r["v"]
            dims = " × ".join(marked(r, k) for k in DIMS)
            if "vacuum_n" in v:
                rate = f"{marked(r, 'vacuum_n')} N vac · {marked(r, 'isp_s')} s"
                if key == "12-sm-quad":
                    rate += " per jet"
            elif "peak_n" in v:
                rate = f"{marked(r, 'peak_n')} N peak · {marked(r, 'duration_s')} s"
            elif "wing_area_m2" in v:
                rate = f"{marked(r, 'wing_area_m2')} m² · CL max {marked(r, 'cl_max')}"
            elif v.get("fuel_kg"):
                rate = marked(r, "fuel_kg") + " kg usable"
            else:
                field, unit = RATINGS.get(key, RATINGS.get(key[:2]))
                rate = f"{marked(r, field)} {unit}"
            out.append(f"| [{key}]({r['file']}) | {r['name']} | {dims} | {marked(r, 'dry_kg')} | {rate} |")
        if stem == "launch":
            out += ["", "### Solid burn integrals", "",
                    "Ground peak is a model assumption. Apply the vacuum multiplier to thrust and Isp together."]
            out += table("Motor | Charge (kg) | Loaded (kg) | Ground impulse (MN s) | Mean ground (kN) | Isp ground / vacuum (s)")
            for r in rows:
                if "burn" in r:
                    impulse, isp = solid(r)
                    v = r["v"]
                    out.append(f"| {r['id']} | {v['fuel_kg']:,} | {v['dry_kg']+v['fuel_kg']:,} | "
                               f"{impulse/1e6:.2f} | {impulse/v['duration_s']/1000:.1f} | "
                               f"{isp:.1f} / {isp*v['vacuum_factor']:.1f} |")
            out += ["", "### Installed engine packs", "", "Each line replaces its engines. Carrier mass is included in dry."]
            out += table("Mount | Engines | Dry (kg) | Carrier (kg) | Sea / vacuum (kN) | Flow (kg/s)")
            for k, pack in packs.items():
                e, n, v = parts[pack["engine"]]["v"], pack["count"], pack["v"]
                sea = f"{e['sea_n']*n/1000:,.1f}" if "sea_n" in e else "—"
                out.append(f"| {k} | {n} × {pack['engine']} | {marked(pack, 'dry_kg')} | "
                           f"{v['dry_kg']-n*e['dry_kg']:,.1f} | {sea} / {e['vacuum_n']*n/1000:,.1f} | {flow(e)*n:,.2f} |")
        if stem == "spacecraft":
            out += ["", "### Liquid ratings per engine or firing jet", "",
                    "Vacuum flow at maximum rated thrust. A dash leaves atmospheric operation unmodeled. "
                    "The GR-1 pulses at the available feed pressure. The LM descent engine has two operating bands."]
            out += table("Engine | Feed | Sea N / Isp s | Vacuum kg/s | Minimum N | Gimbal °")
            for key, engine in parts.items():
                e = engine["v"]
                if "vacuum_n" in e:
                    sea = f"{marked(engine,'sea_n')} / {marked(engine,'sea_isp_s')}" if "sea_n" in e else "—"
                    minimum = e.get("min_n", e["vacuum_n"]*e.get("min_fraction", 1))
                    out.append(f"| {key} | {engine['feed']} | {sea} | {flow(e):,.5g} | "
                               f"{minimum:,.7g} | {marked(engine,'gimbal_deg')} |")
        if stem == "tanks":
            out += ["", "### Tank and propulsion checks", "",
                    "Loaded subtotal includes only tank, usable liquid and the named propulsion assembly. "
                    "RCS uses one quad firing one jet. Fill compares liquid with the outer cylinder or elliptical envelope, "
                    "excluding the instrument unit. Time is charge divided by full vacuum flow. **Bold** times exceed a "
                    "run, lifetime or throughput limit. See the notes before setting a cutoff."]
            out += table("Preset | Propulsion | Liquid (m³) | Fill | Loaded (kg) | Time (s)")
            for r in rows:
                liquid, fill, mount, duration, limit, count, engine = tank(r, parts, packs, fluids)
                loaded = r["v"]["dry_kg"] + r["v"]["fuel_kg"] + mount
                name = r["engine"] if count == 1 or r["engine"] in packs else f"{count} × {engine}"
                time = f"**{duration:.1f}** (limit {limit:.1f})" if duration > limit else f"{duration:.1f}"
                out.append(f"| {r['id']} | {name} | {liquid:,.4g} | {fill:.1%} | {loaded:,.1f} | {time} |")
            items = ("18-electron", "electron-nine", "22-electron", "18-electron-upper",
                     "05-rutherford-vac", "22-lightband", "26-marco", "24-electron")
            values = [(parts | packs)[key]["v"] for key in items]
            mass = sum(v["dry_kg"] + v.get("fuel_kg", 0) + v.get("cold_gas_kg", 0) for v in values)
            thrust = parts["01-rutherford"]["v"]["sea_n"] * packs["electron-nine"]["count"]
            out += ["", f"The eight-placement MarCO example weighs **{mass:,.1f} kg** loaded and starts "
                    f"at **{thrust/(G*mass):.2f}** times Earth weight. It omits a kick stage. "
                    "The stowed payload and ring fit below the first fairing taper station. "
                    "This checks a static envelope, before vibration or deployment."]
    return "\n".join(out) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="regenerate tables after editing the TOML")
    args = parser.parse_args()
    parts, packs, fluids = load()
    check_parts(parts, packs)
    result = render(parts, packs, fluids)
    path = HERE / "ratings.md"
    if args.write:
        path.write_text(result, encoding="utf8")
    require(path.read_text(encoding="utf8") == result, "stale ratings.md, rerun with --write")
    print(f"48 choices, {len(parts)-9} numbered records including strut, {len(packs)} engine packs, "
          "9 reserves. Coverage, source fields, geometry, performance and ratings.md OK.")


if __name__ == "__main__":
    main()
